//! Kořenová komponenta: název sestavy, tlačítko pro krájení obrázku s výsledkem,
//! u neznámé sestavy nápověda, a tabulka displejů.

use awp_core::view::{CutStatus, DisplayView, SetupView};
use leptos::prelude::*;

use crate::tauri;

#[component]
pub fn App() -> impl IntoView {
    let sestava = LocalResource::new(tauri::aktualni_sestava);
    tauri::on_setup_changed(move || sestava.refetch());
    let krajeni = LocalResource::new(tauri::stav_krajeni);
    tauri::on_cut_changed(move || krajeni.refetch());

    view! {
        <Transition fallback=|| view! { <p>"Načítám…"</p> }>
            {move || {
                sestava
                    .get()
                    .map(|vysledek| match vysledek {
                        Ok(sestava) => view! { <Sestava sestava krajeni /> }.into_any(),
                        Err(text) => view! { <p class="chyba">{text}</p> }.into_any(),
                    })
            }}
        </Transition>
    }
}

#[component]
fn Sestava(sestava: SetupView, krajeni: LocalResource<Result<CutStatus, String>>) -> impl IntoView {
    view! {
        <h1>{sestava.name}</h1>
        {sestava
            .problem
            .map(|text| {
                view! { <p class="chyba">{format!("Pozadí nejde nastavit: {text}")}</p> }
            })}
        {(!sestava.known)
            .then(|| {
                view! {
                    <p class="napoveda">
                        "Pro tuto sestavu zatím nejsou řezy. Vyberte obrázek."
                    </p>
                }
            })}
        <Krajeni krajeni />
        <table>
            <thead>
                <tr>
                    <th>"Displej"</th>
                    <th>"Rozlišení"</th>
                    <th>"Otočení"</th>
                    <th>"Velikost"</th>
                    <th>"Vestavěný"</th>
                </tr>
            </thead>
            <tbody>
                {sestava.displays.into_iter().map(|d| view! { <Radek displej=d /> }).collect_view()}
            </tbody>
        </table>
    }
}

/// Tlačítko pro výběr obrázku a pod ním výsledek posledního krájení.
#[component]
fn Krajeni(krajeni: LocalResource<Result<CutStatus, String>>) -> impl IntoView {
    let stav = move || krajeni.get();
    let zaneprazdneno = move || matches!(stav(), Some(Ok(CutStatus::Busy)));
    let selhani = RwSignal::new(None::<String>);
    // Nový stav krájení nahrazuje dřívější chybu příkazu.
    Effect::new(move |_| {
        krajeni.track();
        selhani.set(None);
    });
    let vybrat = move |_| {
        selhani.set(None);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(text) = tauri::vybrat_obrazek().await {
                selhani.set(Some(format!("Obrázek nejde nakrájet: {text}")));
            }
        });
    };
    view! {
        <p>
            <button on:click=vybrat disabled=zaneprazdneno>
                {move || if zaneprazdneno() { "Krájím…" } else { "Vybrat obrázek…" }}
            </button>
        </p>
        {move || selhani.get().map(|text| view! { <p class="chyba">{text}</p> })}
        {move || match stav() {
            Some(Ok(stav)) => {
                stav
                    .notices()
                    .into_iter()
                    .map(|n| {
                        let trida = if n.error { "chyba" } else { "napoveda" };
                        view! { <p class=trida>{n.text}</p> }
                    })
                    .collect_view()
                    .into_any()
            }
            Some(Err(text)) => view! { <p class="chyba">{text}</p> }.into_any(),
            None => ().into_any(),
        }}
    }
}

#[component]
fn Radek(displej: DisplayView) -> impl IntoView {
    let rozliseni = format!(
        "{} × {} px",
        displej.pixel_size.width, displej.pixel_size.height
    );
    let otoceni = format!("{}°", displej.rotation.degrees());
    let velikost = format!(
        "{} × {} mm",
        displej.size_mm.width.round(),
        displej.size_mm.height.round()
    );
    view! {
        <tr>
            <td>{displej.name}</td>
            <td>{rozliseni}</td>
            <td>{otoceni}</td>
            <td>{velikost}</td>
            <td>{if displej.builtin { "ano" } else { "" }}</td>
        </tr>
    }
}
