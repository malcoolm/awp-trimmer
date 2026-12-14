//! Most na Tauri (`app.withGlobalTauri: true`): `window.__TAURI__.core.invoke`
//! a `window.__TAURI__.event.listen`.

use awp_core::view::SetupView;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn invoke(cmd: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn listen(event: &str, handler: &Closure<dyn Fn(JsValue)>) -> Result<JsValue, JsValue>;
}

fn chyba(e: &JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// Příkaz `aktualni_sestava`: aktuální sestava displejů, nebo text chyby.
pub async fn aktualni_sestava() -> Result<SetupView, String> {
    let hodnota = invoke("aktualni_sestava").await.map_err(|e| chyba(&e))?;
    serde_wasm_bindgen::from_value(hodnota).map_err(|e| e.to_string())
}

/// Zavolá `f` při každé události `sestava-zmenena`. Posluchač žije po celou dobu běhu
/// stránky (okno žije stejně dlouho), proto se closure záměrně `forget`uje.
pub fn on_setup_changed(f: impl Fn() + 'static) {
    let handler = Closure::<dyn Fn(JsValue)>::new(move |_| f());
    wasm_bindgen_futures::spawn_local(async move {
        match listen("sestava-zmenena", &handler).await {
            Ok(_) => handler.forget(),
            Err(e) => leptos::logging::error!("poslech sestava-zmenena selhal: {}", chyba(&e)),
        }
    });
}
