//! Kořenová komponenta: název sestavy, tlačítko pro krájení obrázku s výsledkem,
//! u neznámé sestavy nápověda, stůl s displeji a pod „Podrobnostmi“ tabulka displejů.

use awp_core::view::{CutStatus, DisplayView, LayoutEdit, SetupView};
use leptos::prelude::*;

use crate::stul::{Nacteno, Stul};
use crate::tauri;

#[component]
pub fn App() -> impl IntoView {
    let sestava = LocalResource::new(tauri::aktualni_sestava);
    tauri::on_setup_changed(move || sestava.refetch());
    let krajeni = LocalResource::new(tauri::stav_krajeni);
    tauri::on_cut_changed(move || krajeni.refetch());
    // Chyba příkazu `vybrat_obrazek`; žije tady, aby ji nesmazalo nové načtení sestavy
    // (komponenty pod `Transition` se při něm vytvoří znovu).
    let selhani = RwSignal::new(None::<String>);
    // Neuložené úpravy rozmístění; ze stejného důvodu žijí tady.
    let uprava = RwSignal::new(None::<LayoutEdit>);
    // Adresa posledního náhledu, aby šla po načtení nového uvolnit.
    let posledni_url = StoredValue::new(None::<String>);
    let rozmisteni = LocalResource::new(move || async move {
        let view = tauri::rozmisteni_sestavy().await?;
        let nahled = match view.image {
            Some(_) => tauri::nahled_obrazku(&view.key).await.map(Some),
            None => Ok(None),
        };
        let nova = nahled.as_ref().ok().and_then(Option::clone);
        if let Some(stara) = std::mem::replace(&mut *posledni_url.write_value(), nova) {
            tauri::uvolnit_url(&stara);
        }
        uprava.update(|u| *u = Some(LayoutEdit::continue_from(u.take(), &view)));
        Ok::<_, String>(Nacteno { view, nahled })
    });
    tauri::on_setup_changed(move || rozmisteni.refetch());

    view! {
        <Transition fallback=|| view! { <p>"Načítám…"</p> }>
            {move || {
                sestava
                    .get()
                    .map(|vysledek| match vysledek {
                        Ok(sestava) => {
                            view! { <Sestava sestava krajeni selhani rozmisteni uprava /> }
                                .into_any()
                        }
                        Err(text) => view! { <p class="chyba">{text}</p> }.into_any(),
                    })
            }}
        </Transition>
    }
}

#[component]
fn Sestava(
    sestava: SetupView,
    krajeni: LocalResource<Result<CutStatus, String>>,
    selhani: RwSignal<Option<String>>,
    rozmisteni: LocalResource<Result<Nacteno, String>>,
    uprava: RwSignal<Option<LayoutEdit>>,
) -> impl IntoView {
    let klic = sestava.key.clone();
    let stul = move || {
        rozmisteni.get().map(|vysledek| match vysledek {
            Ok(nacteno) => view! { <Stul nacteno uprava krajeni selhani /> }.into_any(),
            Err(text) => {
                view! { <p class="chyba">{format!("Rozmístění nejde načíst: {text}")}</p> }
                    .into_any()
            }
        })
    };
    let problem = {
        let sestava = sestava.clone();
        move || {
            let stav = krajeni.get();
            let stav = stav.as_ref().and_then(|v| v.as_ref().ok());
            sestava.shown_problem(stav).map(|text| {
                view! { <p class="chyba">{format!("Pozadí nejde nastavit: {text}")}</p> }
            })
        }
    };
    view! {
        <h1>{sestava.name}</h1>
        {problem}
        {(!sestava.known)
            .then(|| {
                view! {
                    <p class="napoveda">
                        "Pro tuto sestavu zatím nejsou řezy. Vyberte obrázek."
                    </p>
                }
            })}
        <Krajeni krajeni selhani klic />
        {stul}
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
                </tr>
            </thead>
            <tbody>
                {sestava.displays.into_iter().map(|d| view! { <Radek displej=d /> }).collect_view()}
            </tbody>
            </table>
        </details>
    }
}

/// Tlačítko pro výběr obrázku a pod ním výsledek posledního krájení; `klic` je klíč
/// zobrazené (právě připojené) sestavy.
#[component]
fn Krajeni(
    krajeni: LocalResource<Result<CutStatus, String>>,
    selhani: RwSignal<Option<String>>,
    klic: String,
) -> impl IntoView {
    let stav = move || krajeni.get();
    let zaneprazdneno = move || matches!(stav(), Some(Ok(CutStatus::Busy)));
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
                    .notices(&klic)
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
