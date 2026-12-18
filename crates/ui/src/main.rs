//! Frontend AWP Trimmer (Leptos, překládá Trunk). Na nativních cílech je prázdný.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod doladeni;
#[cfg(target_arch = "wasm32")]
mod stul;
#[cfg(target_arch = "wasm32")]
mod tauri;

/// Index displeje okna doladění: z parametru `?doladeni=` v adrese, jinak z označení okna
/// `doladeni-{i}`; `None` v hlavním okně.
#[cfg(target_arch = "wasm32")]
fn index_doladeni() -> Option<usize> {
    let z_adresy = web_sys::window()
        .and_then(|okno| okno.location().search().ok())
        .and_then(|hledani| web_sys::UrlSearchParams::new_with_str(&hledani).ok())
        .and_then(|parametry| parametry.get("doladeni"));
    let text = match z_adresy {
        Some(text) => text,
        None => tauri::oznaceni_okna()?
            .strip_prefix("doladeni-")?
            .to_owned(),
    };
    text.parse().ok()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use leptos::prelude::*;

    match index_doladeni() {
        Some(index) => leptos::mount::mount_to_body(move || {
            view! { <doladeni::Doladeni index /> }
        }),
        None => leptos::mount::mount_to_body(app::App),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}
