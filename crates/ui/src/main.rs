//! Frontend AWP Trimmer (Leptos, překládá Trunk). Na nativních cílech je prázdný.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod stul;
#[cfg(target_arch = "wasm32")]
mod tauri;

#[cfg(target_arch = "wasm32")]
fn main() {
    leptos::mount::mount_to_body(app::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}
