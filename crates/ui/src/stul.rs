//! Stůl s displeji (story #28): displeje ve skutečných proporcích s náhledem obrázku pod
//! nimi, tažení myší, šipky, přichytávání, překryv a použití rozmístění. Pod stolem
//! „Podrobnosti“ s tabulkou displejů, polohami a rámečky v mm (#29).

use awp_core::adjacency::Side;
use awp_core::arrange::{
    SNAP_MM, desk_view, desk_view_after_move, normalized, overlaps, parse_bezel, parse_position,
    position_from_reference, reference_index, set_position_from_reference, snap,
};
use awp_core::crop::preview_rect;
use awp_core::layout::{PhysicalLayout, RectMm};
use awp_core::view::{CutStatus, DisplayView, LayoutEdit, LayoutView};
use leptos::ev::{Event, KeyboardEvent, PointerEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::tauri;

/// Největší šířka stolu v pixelech okna.
const MAX_SIRKA_PX: f64 = 820.0;
/// Největší výška stolu v pixelech okna.
const MAX_VYSKA_PX: f64 = 340.0;
/// Posun šipkou v mm, se Shiftem `KROK_SHIFT_MM`.
const KROK_MM: f64 = 1.0;
const KROK_SHIFT_MM: f64 = 10.0;

/// Načtené rozmístění s náhledem obrázku (adresa `blob:`; `None` bez obrázku).
#[derive(Debug, Clone)]
pub struct Nacteno {
    pub view: LayoutView,
    pub nahled: Result<Option<String>, String>,
}

/// Převod mm na pixely stolu: výřez stolu v mm a měřítko, k tomu rozměr stolu v px.
#[derive(Debug, Clone, Copy)]
struct Meritko {
    vyrez: RectMm,
    px_na_mm: f64,
    sirka: f64,
    vyska: f64,
}

impl Meritko {
    /// Měřítko, při kterém se výřez `vyrez` vejde na stůl.
    fn pro(vyrez: Option<RectMm>) -> Self {
        let Some(vyrez) = vyrez.filter(|v| v.width > 0.0 && v.height > 0.0) else {
            return Meritko {
                vyrez: RectMm {
                    x: 0.0,
                    y: 0.0,
                    width: MAX_SIRKA_PX,
                    height: MAX_VYSKA_PX,
                },
                px_na_mm: 1.0,
                sirka: MAX_SIRKA_PX,
                vyska: MAX_VYSKA_PX,
            };
        };
        let px_na_mm = (MAX_SIRKA_PX / vyrez.width).min(MAX_VYSKA_PX / vyrez.height);
        Meritko {
            vyrez,
            px_na_mm,
            sirka: vyrez.width * px_na_mm,
            vyska: vyrez.height * px_na_mm,
        }
    }

    fn x(&self, mm: f64) -> f64 {
        (mm - self.vyrez.x) * self.px_na_mm
    }

    fn y(&self, mm: f64) -> f64 {
        (mm - self.vyrez.y) * self.px_na_mm
    }
}

/// Displeje a obrázek, které musí být na stole vidět.
fn obsah(layout: &PhysicalLayout, obrazek: Option<RectMm>) -> Vec<RectMm> {
    layout
        .displays
        .iter()
        .map(|d| d.rect)
        .chain(obrazek)
        .collect()
}

/// Probíhající tažení displeje: kde začalo (px okna) a obdélník displeje na začátku.
#[derive(Debug, Clone, Copy)]
struct Tazeni {
    index: usize,
    x: f64,
    y: f64,
    rect: RectMm,
}

/// Zaokrouhlení na desetinu mm (tažení myší jemnější není).
fn desetiny(mm: f64) -> f64 {
    (mm * 10.0).round() / 10.0
}

/// Číslo v mm pro políčko: jedno desetinné místo s čárkou, bez „-0,0“.
fn cislo(mm: f64) -> String {
    let mm = desetiny(mm);
    let mm = if mm == 0.0 { 0.0 } else { mm };
    format!("{mm:.1}").replace('.', ",")
}

/// Rámeček pro políčko; nezadaný prázdný.
fn ramecek(mm: Option<f64>) -> String {
    mm.map(cislo).unwrap_or_default()
}

/// Vrátí do políčka, ze kterého přišla událost, text `text` (po neplatném zadání).
fn vratit(ev: &Event, text: &str) {
    if let Some(policko) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        policko.set_value(text);
    }
}

/// Buňky tabulky s údaji o displeji ze systému.
fn udaje(displej: Option<&DisplayView>) -> impl IntoView + use<> {
    let (rozliseni, otoceni, velikost, vestaveny) = match displej {
        Some(d) => (
            format!("{} × {} px", d.pixel_size.width, d.pixel_size.height),
            format!("{}°", d.rotation.degrees()),
            format!(
                "{} × {} mm",
                d.size_mm.width.round(),
                d.size_mm.height.round()
            ),
            if d.builtin { "ano" } else { "" },
        ),
        None => Default::default(),
    };
    view! {
        <td>{rozliseni}</td>
        <td>{otoceni}</td>
        <td>{velikost}</td>
        <td>{vestaveny}</td>
    }
}

#[component]
pub fn Stul(
    nacteno: Nacteno,
    uprava: RwSignal<Option<LayoutEdit>>,
    krajeni: LocalResource<Result<CutStatus, String>>,
    /// Chyba použití rozmístění; žije v `App`, aby ji nesmazalo nové načtení.
    selhani: RwSignal<Option<String>>,
    /// Displeje sestavy ze systému v pořadí rozmístění (tabulka „Podrobnosti“).
    displeje: Vec<DisplayView>,
) -> impl IntoView {
    let Nacteno { view, nahled } = nacteno;
    let pocet = view.layout.displays.len();
    let obrazek = view.image;
    let url = nahled.clone().ok().flatten();
    let chyba_nahledu = nahled.err();
    // Signál: po uložení rámečku ho nahradí nové rozmístění z příkazu (bez nového načtení
    // a sestavení stolu, aby zůstal otevřený seznam i fokus v tabulce).
    let view = RwSignal::new(view);
    let url = StoredValue::new(url);

    // Úprava se použije jen pro tutéž sestavu se stejným počtem displejů: při změně sestavy
    // se sdílená úprava přepíše dřív, než se tato komponenta nahradí novou.
    let s_upravou = move |f: &mut dyn FnMut(Option<&LayoutEdit>)| {
        uprava.with(|u| view.with(|v| f(LayoutEdit::for_view(u.as_ref(), v))));
    };
    let layout = move || {
        let mut layout = None;
        s_upravou(&mut |e| layout = e.map(|e| e.layout.clone()));
        layout.unwrap_or_else(|| view.with(|v| v.layout.clone()))
    };
    let upravit = move |f: &mut dyn FnMut(&mut LayoutEdit)| {
        uprava.update(|u| {
            let Some(e) = u.as_mut() else { return };
            if view.with(|v| LayoutEdit::for_view(Some(e), v).is_some()) {
                f(e);
            }
        });
    };
    let rect_of = move |i: usize| layout().displays.get(i).map(|d| d.rect);
    let obrys_obrazku = move |l: &PhysicalLayout| obrazek.and_then(|img| preview_rect(l, img));
    let obsah_ted = move || {
        let l = layout();
        obsah(&l, obrys_obrazku(&l))
    };
    let mer = RwSignal::new(Meritko::pro(desk_view(obsah_ted())));
    // Po posunu zůstává výřez stolu stejný, dokud se do něj vše vejde: displeje, se kterými
    // uživatel nepohnul, tak zůstávají na místě.
    let prepocitat = move || {
        let vyrez = mer.get_untracked().vyrez;
        mer.set(Meritko::pro(desk_view_after_move(vyrez, obsah_ted())));
    };

    // Rozmístění se právě odesílá (ochrana proti dvojímu kliknutí, než přijde „Krájím…“).
    let odesila = RwSignal::new(false);
    let zaneprazdneno = move || matches!(krajeni.get(), Some(Ok(CutStatus::Busy)));
    let lze_upravit = move || obrazek.is_some() && !zaneprazdneno();
    let prekryv = move || overlaps(&layout());
    let zmena = move || view.with(|v| !v.saved || normalized(&layout()) != v.layout);
    let lze_pouzit = move || lze_upravit() && prekryv().is_empty() && zmena() && !odesila.get();

    let tazeni = StoredValue::new(None::<Tazeni>);
    let stul_ref = NodeRef::<leptos::html::Div>::new();

    let posunout = move |i: usize, rect: RectMm| {
        upravit(&mut |e| {
            if let Some(d) = e.layout.displays.get_mut(i) {
                d.rect = rect;
            }
        });
    };
    let vybrat = move |i: usize| upravit(&mut |e| e.selected = Some(i));
    let vybrany = move || {
        let mut vybrany = None;
        s_upravou(&mut |e| vybrany = e.and_then(|e| e.selected));
        vybrany
    };

    let klavesa = move |ev: KeyboardEvent| {
        if !lze_upravit() {
            return;
        }
        let Some(i) = vybrany() else { return };
        let krok = if ev.shift_key() {
            KROK_SHIFT_MM
        } else {
            KROK_MM
        };
        let (dx, dy) = match ev.key().as_str() {
            "ArrowLeft" => (-krok, 0.0),
            "ArrowRight" => (krok, 0.0),
            "ArrowUp" => (0.0, -krok),
            "ArrowDown" => (0.0, krok),
            _ => return,
        };
        ev.prevent_default();
        let Some(mut rect) = rect_of(i) else { return };
        rect.x += dx;
        rect.y += dy;
        posunout(i, rect);
        prepocitat();
    };

    let displej = move |i: usize| {
        let jmeno = view.with(|v| v.names.get(i).cloned().unwrap_or_default());
        let styl = move || {
            let l = layout();
            let Some(r) = l.displays.get(i).map(|d| d.rect) else {
                return String::from("display:none;");
            };
            let m = mer.get();
            let mut styl = format!(
                "left:{:.1}px;top:{:.1}px;width:{:.1}px;height:{:.1}px;",
                m.x(r.x),
                m.y(r.y),
                r.width * m.px_na_mm,
                r.height * m.px_na_mm
            );
            if let (Some(url), Some(o)) = (url.get_value(), obrys_obrazku(&l)) {
                styl.push_str(&format!(
                    "background-image:url('{url}');background-size:{:.1}px {:.1}px;\
                     background-position:{:.1}px {:.1}px;",
                    o.width * m.px_na_mm,
                    o.height * m.px_na_mm,
                    (o.x - r.x) * m.px_na_mm,
                    (o.y - r.y) * m.px_na_mm
                ));
            }
            styl
        };
        let trida = move || {
            let mut trida = String::from("displej");
            if obrazek.is_none() {
                trida.push_str(" bez-obrazku");
            }
            if vybrany() == Some(i) {
                trida.push_str(" vybrany");
            }
            let clen = layout().displays.get(i).map(|d| d.member.clone());
            if clen.is_some_and(|c| prekryv().contains(&c)) {
                trida.push_str(" prekryv");
            }
            trida
        };
        let stisk = move |ev: PointerEvent| {
            if !lze_upravit() {
                return;
            }
            let Some(rect) = rect_of(i) else { return };
            ev.prevent_default();
            vybrat(i);
            tazeni.set_value(Some(Tazeni {
                index: i,
                x: f64::from(ev.client_x()),
                y: f64::from(ev.client_y()),
                rect,
            }));
            if let Some(prvek) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            {
                let _ = prvek.set_pointer_capture(ev.pointer_id());
            }
            if let Some(stul) = stul_ref.get() {
                let _ = stul.focus();
            }
        };
        let pohyb = move |ev: PointerEvent| {
            let Some(t) = tazeni.get_value().filter(|t| t.index == i) else {
                return;
            };
            let m = mer.get_untracked();
            let navrh = RectMm {
                x: desetiny(t.rect.x + (f64::from(ev.client_x()) - t.x) / m.px_na_mm),
                y: desetiny(t.rect.y + (f64::from(ev.client_y()) - t.y) / m.px_na_mm),
                ..t.rect
            };
            let rect = if ev.alt_key() {
                navrh
            } else {
                snap(&layout(), i, navrh, SNAP_MM)
            };
            posunout(i, rect);
        };
        let pusteni = move |_: PointerEvent| {
            if tazeni.get_value().is_some_and(|t| t.index == i) {
                tazeni.set_value(None);
                prepocitat();
            }
        };
        view! {
            <div
                class=trida
                style=styl
                on:pointerdown=stisk
                on:pointermove=pohyb
                on:pointerup=pusteni
                on:pointercancel=pusteni
            >
                <span class="jmeno">{jmeno}</span>
            </div>
        }
    };

    let obrazek_pod = move || {
        let url = url.get_value()?;
        let o = obrys_obrazku(&layout())?;
        let m = mer.get();
        let styl = format!(
            "left:{:.1}px;top:{:.1}px;width:{:.1}px;height:{:.1}px;background-image:url('{url}');",
            m.x(o.x),
            m.y(o.y),
            o.width * m.px_na_mm,
            o.height * m.px_na_mm
        );
        Some(view! { <div class="obrazek" style=styl></div> })
    };

    let poloha = move || {
        let i = vybrany()?;
        let (x, y) = position_from_reference(&layout(), i)?;
        let jmeno = view.with(|v| v.names.get(i).cloned().unwrap_or_default());
        Some(format!("{jmeno}: x {} mm · y {} mm", cislo(x), cislo(y)))
    };

    // Chyba zadání v tabulce (neplatné číslo nebo neuložené rámečky).
    let chyba_cisel = RwSignal::new(None::<String>);
    let vztazny = move || reference_index(&layout());
    let poloha_os = move |i: usize, osa_x: bool| {
        position_from_reference(&layout(), i).map(|(x, y)| if osa_x { x } else { y })
    };
    let zadat_polohu = move |i: usize, osa_x: bool, ev: Event| {
        let puvodni = poloha_os(i, osa_x).map(cislo).unwrap_or_default();
        let hodnota = match parse_position(&event_target_value(&ev)) {
            Ok(hodnota) => hodnota,
            Err(e) => {
                chyba_cisel.set(Some(e.to_string()));
                vratit(&ev, &puvodni);
                return;
            }
        };
        let Some((x, y)) = position_from_reference(&layout(), i) else {
            return;
        };
        let (x, y) = if osa_x { (hodnota, y) } else { (x, hodnota) };
        chyba_cisel.set(None);
        upravit(&mut |e| {
            set_position_from_reference(&mut e.layout, i, x, y);
            e.selected = Some(i);
        });
        prepocitat();
    };
    let ramecky = move |i: usize| view.with(|v| v.bezels.get(i).copied().unwrap_or_default());
    let zadat_ramecek = move |i: usize, side: Side, ev: Event| {
        let puvodni = ramecek(ramecky(i).side(side));
        let hodnota = match parse_bezel(&event_target_value(&ev)) {
            Ok(hodnota) => hodnota,
            Err(e) => {
                chyba_cisel.set(Some(e.to_string()));
                vratit(&ev, &puvodni);
                return;
            }
        };
        let key = view.with(|v| v.key.clone());
        wasm_bindgen_futures::spawn_local(async move {
            match tauri::ulozit_ramecek(&key, i, side, hodnota).await {
                Ok(novy) => {
                    // Komponenta mohla mezitím zaniknout (nová sestava); pak už nic.
                    if novy.key != key || view.try_set(novy.clone()).is_some() {
                        return;
                    }
                    let _ = chyba_cisel.try_set(None);
                    // Odvozené rozmístění se s rámečky změní; úprava z něj pak neplatí.
                    uprava.update(|u| *u = Some(LayoutEdit::continue_from(u.take(), &novy)));
                    // Rozhodnutí uživatele (2026-12-18, varianta b): stůl hned ukáže
                    // rozmístění podle systému s novými rámečky jako neuloženou úpravu.
                    upravit(&mut |e| e.layout = novy.system.clone());
                    prepocitat();
                }
                Err(text) => {
                    let _ = chyba_cisel.try_set(Some(format!("Rámeček nejde uložit: {text}")));
                    vratit(&ev, &puvodni);
                }
            }
        });
    };
    let radek = move |i: usize| {
        let jmeno = view.with(|v| v.names.get(i).cloned().unwrap_or_default());
        let policko_polohy = move |osa_x: bool| {
            view! {
                <td>
                    <input
                        class="cislo"
                        type="text"
                        inputmode="decimal"
                        prop:value=move || poloha_os(i, osa_x).map(cislo).unwrap_or_default()
                        disabled=move || !lze_upravit() || vztazny() == Some(i)
                        on:change=move |ev| zadat_polohu(i, osa_x, ev)
                    />
                </td>
            }
        };
        let policko_ramecku = move |side: Side| {
            view! {
                <td>
                    <input
                        class="cislo"
                        type="text"
                        inputmode="decimal"
                        placeholder="7,5"
                        title="Nezadáno: počítá se 7,5 mm"
                        prop:value=move || ramecek(ramecky(i).side(side))
                        disabled=zaneprazdneno
                        on:change=move |ev| zadat_ramecek(i, side, ev)
                    />
                </td>
            }
        };
        view! {
            <tr>
                <td>{jmeno}</td>
                {udaje(displeje.get(i))}
                {policko_polohy(true)}
                {policko_polohy(false)}
                {policko_ramecku(Side::Left)}
                {policko_ramecku(Side::Right)}
                {policko_ramecku(Side::Top)}
                {policko_ramecku(Side::Bottom)}
            </tr>
        }
    };

    let podle_systemu = move |_| {
        let system = view.with(|v| v.system.clone());
        upravit(&mut |e| e.layout = system.clone());
        prepocitat();
    };
    // Doladění se právě spouští (ochrana proti dvojímu kliknutí).
    let spousti = RwSignal::new(false);
    let doladit = move |_| {
        if spousti.get_untracked() {
            return;
        }
        spousti.set(true);
        selhani.set(None);
        let key = view.with(|v| v.key.clone());
        let rozmisteni = normalized(&layout());
        wasm_bindgen_futures::spawn_local(async move {
            let vysledek = tauri::zahajit_doladeni(&key, &rozmisteni).await;
            // Komponenta mohla mezitím zaniknout (nové načtení); signál pak už neplatí.
            let _ = spousti.try_set(false);
            if let Err(text) = vysledek {
                selhani.set(Some(format!("Doladění nejde spustit: {text}")));
            }
        });
    };
    let pouzit = move |_| {
        if odesila.get_untracked() {
            return;
        }
        odesila.set(true);
        selhani.set(None);
        let key = view.with(|v| v.key.clone());
        let rozmisteni = normalized(&layout());
        wasm_bindgen_futures::spawn_local(async move {
            let vysledek = tauri::pouzit_rozmisteni(&key, &rozmisteni).await;
            // Komponenta mohla mezitím zaniknout (nové načtení); signál pak už neplatí.
            let _ = odesila.try_set(false);
            if let Err(text) = vysledek {
                selhani.set(Some(format!("Rozmístění nejde použít: {text}")));
            }
        });
    };

    let napoveda = move || {
        if obrazek.is_none() {
            Some(view! { <p class="napoveda">"Nejdřív vyberte obrázek"</p> }.into_any())
        } else if !prekryv().is_empty() {
            Some(view! { <p class="chyba">"Displeje se překrývají"</p> }.into_any())
        } else {
            None
        }
    };

    view! {
        <div
            class="stul"
            tabindex="0"
            node_ref=stul_ref
            on:keydown=klavesa
            style=move || {
                let m = mer.get();
                format!("width:{:.1}px;height:{:.1}px;", m.sirka, m.vyska)
            }
        >
            {obrazek_pod}
            {(0..pocet).map(displej).collect_view()}
        </div>
        <div class="ovladani">
            <span class="poloha">{poloha}</span>
            <button on:click=podle_systemu disabled=move || !lze_upravit()>
                "Podle systému"
            </button>
            <button on:click=doladit disabled=move || !lze_upravit() || spousti.get()>
                "Doladit obrazcem"
            </button>
            <button on:click=pouzit disabled=move || !lze_pouzit()>
                "Použít"
            </button>
        </div>
        {napoveda}
        {chyba_nahledu
            .map(|text| {
                view! { <p class="chyba">{format!("Náhled obrázku nejde načíst: {text}")}</p> }
            })}
        <details>
            <summary>"Podrobnosti"</summary>
            <table>
                <thead>
                    <tr>
                        <th>"Displej"</th>
                        <th>"Rozlišení"</th>
                        <th>"Otočení"</th>
                        <th>"Velikost"</th>
                        <th>"Vestavěný"</th>
                        <th>"x (mm)"</th>
                        <th>"y (mm)"</th>
                        <th>"Rámeček vlevo"</th>
                        <th>"vpravo"</th>
                        <th>"nahoře"</th>
                        <th>"dole"</th>
                    </tr>
                </thead>
                <tbody>{(0..pocet).map(radek).collect_view()}</tbody>
            </table>
            {move || chyba_cisel.get().map(|text| view! { <p class="chyba">{text}</p> })}
        </details>
    }
}
