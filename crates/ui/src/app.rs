//! Kořenová komponenta: název sestavy a tabulka displejů.

use awp_core::display::Rotation;
use awp_core::view::{DisplayView, SetupView};
use leptos::prelude::*;

use crate::tauri;

#[component]
pub fn App() -> impl IntoView {
    let sestava = LocalResource::new(tauri::aktualni_sestava);
    tauri::on_setup_changed(move || sestava.refetch());

    view! {
        <Suspense fallback=|| view! { <p>"Načítám…"</p> }>
            {move || {
                sestava
                    .get()
                    .map(|vysledek| match vysledek {
                        Ok(sestava) => view! { <Sestava sestava /> }.into_any(),
                        Err(text) => view! { <p class="chyba">{text}</p> }.into_any(),
                    })
            }}
        </Suspense>
    }
}

#[component]
fn Sestava(sestava: SetupView) -> impl IntoView {
    view! {
        <h1>{sestava.name}</h1>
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

#[component]
fn Radek(displej: DisplayView) -> impl IntoView {
    let rozliseni = format!(
        "{} × {} px",
        displej.pixel_size.width, displej.pixel_size.height
    );
    let otoceni = format!("{}°", stupne(displej.rotation));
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

fn stupne(otoceni: Rotation) -> u16 {
    match otoceni {
        Rotation::R0 => 0,
        Rotation::R90 => 90,
        Rotation::R180 => 180,
        Rotation::R270 => 270,
    }
}
