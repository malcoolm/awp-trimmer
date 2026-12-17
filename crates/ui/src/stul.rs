//! Stůl s displeji (story #28): displeje ve skutečných proporcích s náhledem obrázku pod
//! nimi, tažení myší, šipky, přichytávání, překryv a použití rozmístění.

use awp_core::arrange::{SNAP_MM, normalized, overlaps, snap};
use awp_core::crop::preview_rect;
use awp_core::layout::{PhysicalLayout, RectMm};
use awp_core::view::{CutStatus, LayoutView};
use leptos::ev::{KeyboardEvent, PointerEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::tauri;

/// Největší šířka stolu v pixelech okna.
const MAX_SIRKA_PX: f64 = 820.0;
/// Největší výška stolu v pixelech okna.
const MAX_VYSKA_PX: f64 = 340.0;
/// Okraj stolu kolem displejů a obrázku jako podíl delší strany.
const OKRAJ: f64 = 0.06;
/// Posun šipkou v mm, se Shiftem `KROK_SHIFT_MM`.
const KROK_MM: f64 = 1.0;
const KROK_SHIFT_MM: f64 = 10.0;

/// Rozpracované rozmístění sestavy. Žije mimo komponenty, které se při novém načtení
/// vytvoří znovu, takže neuložené úpravy přežijí události okna.
#[derive(Debug, Clone, PartialEq)]
pub struct Uprava {
    /// Klíč sestavy, ke které úprava patří.
    key: String,
    /// Rozmístění, ze kterého úprava vyšla (uložené, jinak odvozené).
    vychozi: PhysicalLayout,
    /// Upravené rozmístění (v mm, během úprav nemusí začínat v 0).
    layout: PhysicalLayout,
    /// Index vybraného displeje.
    vybrany: Option<usize>,
}

impl Uprava {
    /// Úprava pro nově načtené rozmístění: dosavadní zůstane, jen když patří stejné sestavě
    /// a vychází ze stejného rozmístění; jinak se zahodí.
    pub fn navazat(stara: Option<Uprava>, view: &LayoutView) -> Uprava {
        match stara {
            Some(u) if u.key == view.key && u.vychozi == view.layout => u,
            _ => Uprava {
                key: view.key.clone(),
                vychozi: view.layout.clone(),
                layout: view.layout.clone(),
                vybrany: None,
            },
        }
    }
}

/// Načtené rozmístění s náhledem obrázku (adresa `blob:`; `None` bez obrázku).
#[derive(Debug, Clone)]
pub struct Nacteno {
    pub view: LayoutView,
    pub nahled: Result<Option<String>, String>,
}

/// Převod mm na pixely stolu: počátek (mm) a měřítko, k tomu rozměr stolu v px.
#[derive(Debug, Clone, Copy)]
struct Meritko {
    x0: f64,
    y0: f64,
    px_na_mm: f64,
    sirka: f64,
    vyska: f64,
}

impl Meritko {
    fn x(&self, mm: f64) -> f64 {
        (mm - self.x0) * self.px_na_mm
    }

    fn y(&self, mm: f64) -> f64 {
        (mm - self.y0) * self.px_na_mm
    }
}

/// Měřítko, při kterém se na stůl vejdou všechny displeje i obrázek s okrajem.
fn meritko(layout: &PhysicalLayout, obrazek: Option<RectMm>) -> Meritko {
    let rects = layout.displays.iter().map(|d| d.rect).chain(obrazek);
    let (mut x1, mut y1, mut x2, mut y2) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for r in rects {
        x1 = x1.min(r.x);
        y1 = y1.min(r.y);
        x2 = x2.max(r.x + r.width);
        y2 = y2.max(r.y + r.height);
    }
    if x1 > x2 || y1 > y2 {
        return Meritko {
            x0: 0.0,
            y0: 0.0,
            px_na_mm: 1.0,
            sirka: MAX_SIRKA_PX,
            vyska: MAX_VYSKA_PX,
        };
    }
    let okraj = OKRAJ * (x2 - x1).max(y2 - y1);
    let (x0, y0) = (x1 - okraj, y1 - okraj);
    let (sirka_mm, vyska_mm) = (x2 - x1 + 2.0 * okraj, y2 - y1 + 2.0 * okraj);
    let px_na_mm = (MAX_SIRKA_PX / sirka_mm).min(MAX_VYSKA_PX / vyska_mm);
    Meritko {
        x0,
        y0,
        px_na_mm,
        sirka: sirka_mm * px_na_mm,
        vyska: vyska_mm * px_na_mm,
    }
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

#[component]
pub fn Stul(
    nacteno: Nacteno,
    uprava: RwSignal<Option<Uprava>>,
    krajeni: LocalResource<Result<CutStatus, String>>,
) -> impl IntoView {
    let Nacteno { view, nahled } = nacteno;
    let pocet = view.layout.displays.len();
    let obrazek = view.image;
    let url = nahled.clone().ok().flatten();
    let chyba_nahledu = nahled.err();
    let view = StoredValue::new(view);
    let url = StoredValue::new(url);

    let layout = move || {
        uprava
            .with(|u| u.as_ref().map(|u| u.layout.clone()))
            .unwrap_or_else(|| view.with_value(|v| v.layout.clone()))
    };
    let obrys_obrazku = move |l: &PhysicalLayout| obrazek.and_then(|img| preview_rect(l, img));
    let meritko_ted = move || {
        let l = layout();
        meritko(&l, obrys_obrazku(&l))
    };
    let mer = RwSignal::new(meritko_ted());
    let prepocitat = move || mer.set(meritko_ted());

    let zaneprazdneno = move || matches!(krajeni.get(), Some(Ok(CutStatus::Busy)));
    let lze_upravit = move || obrazek.is_some() && !zaneprazdneno();
    let prekryv = move || overlaps(&layout());
    let zmena = move || view.with_value(|v| !v.saved || normalized(&layout()) != v.layout);
    let lze_pouzit = move || lze_upravit() && prekryv().is_empty() && zmena();

    let tazeni = StoredValue::new(None::<Tazeni>);
    let stul_ref = NodeRef::<leptos::html::Div>::new();
    let chyba_pouziti = RwSignal::new(None::<String>);

    let posunout = move |i: usize, rect: RectMm| {
        uprava.update(|u| {
            if let Some(u) = u {
                u.layout.displays[i].rect = rect;
            }
        });
    };
    let vybrat = move |i: usize| {
        uprava.update(|u| {
            if let Some(u) = u {
                u.vybrany = Some(i);
            }
        });
    };
    let vybrany = move || uprava.with(|u| u.as_ref().and_then(|u| u.vybrany));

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
        let mut rect = layout().displays[i].rect;
        rect.x += dx;
        rect.y += dy;
        posunout(i, rect);
        prepocitat();
    };

    let displej = move |i: usize| {
        let jmeno = view.with_value(|v| v.names.get(i).cloned().unwrap_or_default());
        let styl = move || {
            let l = layout();
            let r = l.displays[i].rect;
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
            let clen = layout().displays[i].member.clone();
            if prekryv().contains(&clen) {
                trida.push_str(" prekryv");
            }
            trida
        };
        let stisk = move |ev: PointerEvent| {
            if !lze_upravit() {
                return;
            }
            ev.prevent_default();
            vybrat(i);
            tazeni.set_value(Some(Tazeni {
                index: i,
                x: f64::from(ev.client_x()),
                y: f64::from(ev.client_y()),
                rect: layout().displays[i].rect,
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
        let l = normalized(&layout());
        let r = l.displays.get(i)?.rect;
        let jmeno = view.with_value(|v| v.names.get(i).cloned().unwrap_or_default());
        Some(format!(
            "{jmeno}: x {} mm · y {} mm",
            r.x.round(),
            r.y.round()
        ))
    };

    let podle_systemu = move |_| {
        let system = view.with_value(|v| v.system.clone());
        uprava.update(|u| {
            if let Some(u) = u {
                u.layout = system;
            }
        });
        prepocitat();
    };
    let pouzit = move |_| {
        chyba_pouziti.set(None);
        let key = view.with_value(|v| v.key.clone());
        let rozmisteni = normalized(&layout());
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(text) = tauri::pouzit_rozmisteni(&key, &rozmisteni).await {
                chyba_pouziti.set(Some(format!("Rozmístění nejde použít: {text}")));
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
            <button on:click=pouzit disabled=move || !lze_pouzit()>
                "Použít"
            </button>
        </div>
        {napoveda}
        {chyba_nahledu
            .map(|text| {
                view! { <p class="chyba">{format!("Náhled obrázku nejde načíst: {text}")}</p> }
            })}
        {move || chyba_pouziti.get().map(|text| view! { <p class="chyba">{text}</p> })}
    }
}
