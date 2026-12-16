//! Most na Tauri (`app.withGlobalTauri: true`): `window.__TAURI__.core.invoke`
//! a `window.__TAURI__.event.listen`.

use awp_core::view::{CutStatus, SetupView};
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

/// Příkaz `vybrat_obrazek`: otevře výběr obrázku a krájí na pozadí (výsledek hlásí událost
/// `krajeni-zmeneno`).
pub async fn vybrat_obrazek() -> Result<(), String> {
    invoke("vybrat_obrazek")
        .await
        .map(|_| ())
        .map_err(|e| chyba(&e))
}

/// Příkaz `stav_krajeni`: stav krájení obrázku, nebo text chyby.
pub async fn stav_krajeni() -> Result<CutStatus, String> {
    let hodnota = invoke("stav_krajeni").await.map_err(|e| chyba(&e))?;
    serde_wasm_bindgen::from_value(hodnota).map_err(|e| e.to_string())
}

/// Zavolá `f` při každé události `event` a jednou hned po úspěšné registraci posluchače
/// (událost mezi prvním načtením stavu a registrací by se jinak ztratila). Posluchač žije
/// po celou dobu běhu stránky (okno žije stejně dlouho), proto se closure záměrně `forget`uje.
fn listen_event(event: &'static str, f: impl Fn() + 'static) {
    let f = std::rc::Rc::new(f);
    let f_udalost = std::rc::Rc::clone(&f);
    let handler = Closure::<dyn Fn(JsValue)>::new(move |_| f_udalost());
    wasm_bindgen_futures::spawn_local(async move {
        match listen(event, &handler).await {
            Ok(_) => {
                handler.forget();
                f();
            }
            Err(e) => leptos::logging::error!("poslech {event} selhal: {}", chyba(&e)),
        }
    });
}

/// Zavolá `f` při každé události `sestava-zmenena`.
pub fn on_setup_changed(f: impl Fn() + 'static) {
    listen_event("sestava-zmenena", f);
}

/// Zavolá `f` při každé události `krajeni-zmeneno`.
pub fn on_cut_changed(f: impl Fn() + 'static) {
    listen_event("krajeni-zmeneno", f);
}
