//! Okno doladění rozmístění testovacím obrazcem (story #30): jedno okno přes celý displej
//! `index`. Kreslí na `<canvas>` obrazec v mm na stole převedený na pixely okna, ukazuje
//! panel s nápovědou a posílá aplikaci kliknutí (výběr displeje) a klávesy.

use std::f64::consts::TAU;

use awp_core::layout::RectMm;
use awp_core::tuning::{STEP_MM, STEP_SHIFT_MM, Stroke, TuningView, offset_text, pattern};
use leptos::ev::{self, KeyboardEvent, PointerEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::tauri;

/// Pozadí okna.
const POZADI: &str = "#111";
/// Čáry mřížky (1 px).
const MRIZKA: &str = "#2f6a99";
const MRIZKA_PX: f64 = 1.0;
/// Úhlopříčky (3 px).
const UHLOPRICKA: &str = "#ffffff";
/// Kružnice (2 px).
const KRUZNICE: &str = "#f5b942";
/// Okraj vybraného displeje (8 px uvnitř hrany).
const VYBRANY: &str = "#4a9eff";
const VYBRANY_PX: f64 = 8.0;
/// Nádech překrývajícího se displeje.
const PREKRYV: &str = "rgba(255,0,0,0.25)";

/// Spustí příkaz na pozadí; chybu vypíše do konzole.
fn spustit(nazev: &'static str, prikaz: impl Future<Output = Result<(), String>> + 'static) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(text) = prikaz.await {
            leptos::logging::error!("{nazev} selhalo: {text}");
        }
    });
}

/// Převod mm na stole na pixely okna (CSS px) pro obdélník displeje `rect`.
struct Prevod {
    rect: RectMm,
    sx: f64,
    sy: f64,
}

impl Prevod {
    fn x(&self, mm: f64) -> f64 {
        (mm - self.rect.x) * self.sx
    }

    fn y(&self, mm: f64) -> f64 {
        (mm - self.rect.y) * self.sy
    }
}

/// Úsečka z `from` do `to` (px okna).
fn usecka(ctx: &CanvasRenderingContext2d, from: (f64, f64), to: (f64, f64)) {
    ctx.begin_path();
    ctx.move_to(from.0, from.1);
    ctx.line_to(to.0, to.1);
    ctx.stroke();
}

/// Souřadnice `px` (px okna) přichycená na mřížku pixelů zařízení, aby vodorovná či svislá
/// čára šířky `sirka` px byla ostrá: střed čáry s lichou šířkou v pixelech zařízení leží
/// v půlce pixelu, se sudou na jeho hraně.
fn prichytit(px: f64, sirka: f64, dpr: f64) -> f64 {
    let posun = if (sirka * dpr).round() as i64 % 2 == 1 {
        0.5
    } else {
        0.0
    };
    ((px * dpr).round() + posun) / dpr
}

/// Překreslí plátno podle stavu `stav` pro displej `index`; bez stavu plátno jen vyčistí.
fn kreslit(platno: &HtmlCanvasElement, stav: Option<&TuningView>, index: usize) {
    let Some(okno) = web_sys::window() else {
        return;
    };
    let rozmer = |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|v| v.as_f64());
    let (Some(sirka), Some(vyska)) = (rozmer(okno.inner_width()), rozmer(okno.inner_height()))
    else {
        return;
    };
    let dpr = okno.device_pixel_ratio();
    platno.set_width((sirka * dpr).round() as u32);
    platno.set_height((vyska * dpr).round() as u32);
    let Some(ctx) = platno
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        leptos::logging::error!("plátno doladění nemá kontext 2d");
        return;
    };
    // Změna velikosti plátna smaže obsah i transformaci; kreslí se v CSS px.
    if let Err(e) = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0) {
        leptos::logging::error!("transformace plátna selhala: {e:?}");
        return;
    }
    // Bez stavu aplikace okna právě zavírá: nic nekreslit.
    let Some(stav) = stav else { return };
    let Some(rect) = stav.layout.displays.get(index).map(|d| d.rect) else {
        return;
    };
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let p = Prevod {
        rect,
        sx: sirka / rect.width,
        sy: vyska / rect.height,
    };

    ctx.set_fill_style_str(POZADI);
    ctx.fill_rect(0.0, 0.0, sirka, vyska);
    for tah in pattern(stav.outline, rect) {
        match tah {
            Stroke::Grid { from, to } => {
                ctx.set_stroke_style_str(MRIZKA);
                ctx.set_line_width(MRIZKA_PX);
                let bod = |(x, y): (f64, f64)| {
                    (
                        prichytit(p.x(x), MRIZKA_PX, dpr),
                        prichytit(p.y(y), MRIZKA_PX, dpr),
                    )
                };
                usecka(&ctx, bod(from), bod(to));
            }
            Stroke::Diagonal { from, to } => {
                ctx.set_stroke_style_str(UHLOPRICKA);
                ctx.set_line_width(3.0);
                usecka(&ctx, (p.x(from.0), p.y(from.1)), (p.x(to.0), p.y(to.1)));
            }
            Stroke::Circle { center, radius } => {
                ctx.set_stroke_style_str(KRUZNICE);
                ctx.set_line_width(2.0);
                ctx.begin_path();
                if let Err(e) = ctx.ellipse(
                    p.x(center.0),
                    p.y(center.1),
                    radius * p.sx,
                    radius * p.sy,
                    0.0,
                    0.0,
                    TAU,
                ) {
                    leptos::logging::error!("kružnice nejde nakreslit: {e:?}");
                    continue;
                }
                ctx.stroke();
            }
        }
    }
    if stav.overlapping.contains(&index) {
        ctx.set_fill_style_str(PREKRYV);
        ctx.fill_rect(0.0, 0.0, sirka, vyska);
    }
    if stav.selected == Some(index) {
        ctx.set_stroke_style_str(VYBRANY);
        ctx.set_line_width(VYBRANY_PX);
        let pul = VYBRANY_PX / 2.0;
        ctx.stroke_rect(pul, pul, sirka - VYBRANY_PX, vyska - VYBRANY_PX);
    }
}

#[component]
pub fn Doladeni(index: usize) -> impl IntoView {
    let stav = LocalResource::new(tauri::stav_doladeni);
    tauri::on_tuning_changed(move || stav.refetch());
    // Stav, jak ho okno ukazuje: `None` bez načteného stavu, chyby nebo běžícího doladění.
    let aktualni = Memo::new(move |_| match stav.get() {
        Some(Ok(view)) => view,
        Some(Err(text)) => {
            leptos::logging::error!("stav doladění nejde načíst: {text}");
            None
        }
        None => None,
    });
    let platno = NodeRef::<leptos::html::Canvas>::new();
    // Změna velikosti okna (nebo `devicePixelRatio` při přesunu mezi displeji).
    let velikost = RwSignal::new(0_u32);

    Effect::new(move || {
        velikost.track();
        let Some(platno) = platno.get() else { return };
        aktualni.with(|stav| kreslit(&platno, stav.as_ref(), index));
    });

    let pri_zmene = window_event_listener(ev::resize, move |_| {
        velikost.update(|v| *v = v.wrapping_add(1));
    });
    let klavesy = window_event_listener(ev::keydown, move |ev: KeyboardEvent| {
        // Esc ruší vždy; šipky a Enter s modifikátorem (např. ⌘←) patří systému.
        let modifikator = ev.meta_key() || ev.ctrl_key() || ev.alt_key();
        let krok = if ev.shift_key() {
            STEP_SHIFT_MM
        } else {
            STEP_MM
        };
        let (dx, dy) = match ev.key().as_str() {
            "ArrowLeft" => (-krok, 0.0),
            "ArrowRight" => (krok, 0.0),
            "ArrowUp" => (0.0, -krok),
            "ArrowDown" => (0.0, krok),
            "Enter" if !modifikator => {
                ev.prevent_default();
                if !ev.repeat() {
                    spustit("potvrzení doladění", tauri::doladeni_potvrdit());
                }
                return;
            }
            "Escape" => {
                ev.prevent_default();
                if !ev.repeat() {
                    spustit("zrušení doladění", tauri::doladeni_zrusit());
                }
                return;
            }
            _ => return,
        };
        if modifikator {
            return;
        }
        ev.prevent_default();
        // Bez vybraného displeje šipka nic nedělá (ani nevolá aplikaci).
        if aktualni.with_untracked(|stav| stav.as_ref().and_then(|s| s.selected).is_none()) {
            return;
        }
        spustit("posun obrazce", tauri::doladeni_posun(dx, dy));
    });
    on_cleanup(move || {
        pri_zmene.remove();
        klavesy.remove();
    });

    let stisk = move |ev: PointerEvent| {
        ev.prevent_default();
        spustit("výběr displeje", tauri::doladeni_vybrat(index));
    };

    let panel = move || {
        let stav = aktualni.get()?;
        let jmeno = stav.names.get(index).cloned().unwrap_or_default();
        let vyber = match stav.selected {
            None => Some(String::from("Klikněte na displej, který chcete posunout")),
            Some(i) if i == index => {
                let (dx, dy) = stav.offsets.get(index).copied().unwrap_or_default();
                Some(offset_text(dx, dy))
            }
            Some(_) => None,
        };
        let prekryv = stav
            .overlapping
            .contains(&index)
            .then(|| view! { <p class="chyba">"Displeje se překrývají"</p> });
        let chyba = stav.error.map(|text| view! { <p class="chyba">{text}</p> });
        Some(view! {
            <div class="doladeni-panel">
                <strong>{jmeno}</strong>
                {vyber.map(|text| view! { <p>{text}</p> })}
                <p>"Šipky posunou obrazec (Shift po 10 mm) · Enter uloží · Esc zruší"</p>
                {prekryv}
                {chyba}
            </div>
        })
    };

    view! {
        <canvas class="doladeni" node_ref=platno on:pointerdown=stisk></canvas>
        {panel}
    }
}
