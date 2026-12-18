//! Most na Tauri (`app.withGlobalTauri: true`): `window.__TAURI__.core.invoke`
//! a `window.__TAURI__.event.listen`.

use awp_core::adjacency::Side;
use awp_core::layout::PhysicalLayout;
use awp_core::tuning::TuningView;
use awp_core::view::{CutStatus, LayoutView, SetupView};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn invoke(cmd: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn invoke_with(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn listen(event: &str, handler: &Closure<dyn Fn(JsValue)>) -> Result<JsValue, JsValue>;

    /// Okno Tauri, ve kterém stránka běží.
    type OknoTauri;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "window"], js_name = getCurrentWindow, catch)]
    fn get_current_window() -> Result<OknoTauri, JsValue>;

    #[wasm_bindgen(method, getter)]
    fn label(this: &OknoTauri) -> String;
}

/// Označení (label) okna Tauri, ve kterém stránka běží; `None` mimo Tauri.
pub fn oznaceni_okna() -> Option<String> {
    match get_current_window() {
        Ok(okno) => Some(okno.label()),
        Err(e) => {
            leptos::logging::error!("okno Tauri nejde zjistit: {}", chyba(&e));
            None
        }
    }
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

/// Argumenty příkazu jako prostý objekt JavaScriptu.
fn args(value: &impl Serialize) -> Result<JsValue, String> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())
}

/// Příkaz `rozmisteni_sestavy`: rozmístění právě připojené sestavy, nebo text chyby.
pub async fn rozmisteni_sestavy() -> Result<LayoutView, String> {
    let hodnota = invoke("rozmisteni_sestavy").await.map_err(|e| chyba(&e))?;
    serde_wasm_bindgen::from_value(hodnota).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Klic<'a> {
    key: &'a str,
}

/// Příkaz `nahled_obrazku`: náhled obrázku sestavy `key` jako adresa `blob:` (uvolní ji
/// `uvolnit_url`), nebo text chyby.
pub async fn nahled_obrazku(key: &str) -> Result<String, String> {
    let hodnota = invoke_with("nahled_obrazku", args(&Klic { key })?)
        .await
        .map_err(|e| chyba(&e))?;
    let bajty = js_sys::Uint8Array::new(&hodnota);
    let casti = js_sys::Array::of1(&bajty);
    let typ = web_sys::BlobPropertyBag::new();
    typ.set_type("image/jpeg");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&casti, &typ)
        .map_err(|e| chyba(&e))?;
    web_sys::Url::create_object_url_with_blob(&blob).map_err(|e| chyba(&e))
}

/// Uvolní adresu `blob:` z `nahled_obrazku`.
pub fn uvolnit_url(url: &str) {
    if let Err(e) = web_sys::Url::revoke_object_url(url) {
        leptos::logging::error!("uvolnění náhledu selhalo: {}", chyba(&e));
    }
}

#[derive(Serialize)]
struct Pouziti<'a> {
    key: &'a str,
    layout: &'a PhysicalLayout,
}

/// Příkaz `pouzit_rozmisteni`: uloží rozmístění sestavy `key` a nakrájí podle něj obrázek
/// na pozadí (výsledek hlásí událost `krajeni-zmeneno`).
pub async fn pouzit_rozmisteni(key: &str, layout: &PhysicalLayout) -> Result<(), String> {
    invoke_with("pouzit_rozmisteni", args(&Pouziti { key, layout })?)
        .await
        .map(|_| ())
        .map_err(|e| chyba(&e))
}

#[derive(Serialize)]
struct Ramecek<'a> {
    key: &'a str,
    index: usize,
    side: Side,
    mm: Option<f64>,
}

/// Příkaz `ulozit_ramecek`: uloží rámeček displeje `index` sestavy `key` na straně `side`
/// (zobrazená orientace) a vrátí nové rozmístění sestavy.
pub async fn ulozit_ramecek(
    key: &str,
    index: usize,
    side: Side,
    mm: Option<f64>,
) -> Result<LayoutView, String> {
    let hodnota = invoke_with(
        "ulozit_ramecek",
        args(&Ramecek {
            key,
            index,
            side,
            mm,
        })?,
    )
    .await
    .map_err(|e| chyba(&e))?;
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

/// Zavolá `f` při každé události `doladeni-zmeneno`.
pub fn on_tuning_changed(f: impl Fn() + 'static) {
    listen_event("doladeni-zmeneno", f);
}

/// Příkaz `cmd` s argumenty `args` bez návratové hodnoty; chyba jako text.
async fn prikaz(cmd: &str, args: JsValue) -> Result<(), String> {
    invoke_with(cmd, args)
        .await
        .map(|_| ())
        .map_err(|e| chyba(&e))
}

/// Příkaz `cmd` bez argumentů a bez návratové hodnoty; chyba jako text.
async fn prikaz_bez_argumentu(cmd: &str) -> Result<(), String> {
    invoke(cmd).await.map(|_| ()).map_err(|e| chyba(&e))
}

/// Příkaz `zahajit_doladeni`: zahájí doladění rozmístění `layout` sestavy `key` a otevře
/// okno doladění přes každý displej.
pub async fn zahajit_doladeni(key: &str, layout: &PhysicalLayout) -> Result<(), String> {
    prikaz("zahajit_doladeni", args(&Pouziti { key, layout })?).await
}

/// Příkaz `stav_doladeni`: stav doladění (`None`, když neběží), nebo text chyby.
pub async fn stav_doladeni() -> Result<Option<TuningView>, String> {
    let hodnota = invoke("stav_doladeni").await.map_err(|e| chyba(&e))?;
    serde_wasm_bindgen::from_value(hodnota).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Index {
    index: usize,
}

/// Příkaz `doladeni_vybrat`: vybere displej `index`, jehož obrazec se bude posouvat.
pub async fn doladeni_vybrat(index: usize) -> Result<(), String> {
    prikaz("doladeni_vybrat", args(&Index { index })?).await
}

#[derive(Serialize)]
struct Posun {
    dx: f64,
    dy: f64,
}

/// Příkaz `doladeni_posun`: posune obrazec na vybraném displeji o (`dx`, `dy`) mm.
pub async fn doladeni_posun(dx: f64, dy: f64) -> Result<(), String> {
    prikaz("doladeni_posun", args(&Posun { dx, dy })?).await
}

/// Příkaz `doladeni_potvrdit`: uloží doladěné rozmístění a nakrájí podle něj obrázek.
pub async fn doladeni_potvrdit() -> Result<(), String> {
    prikaz_bez_argumentu("doladeni_potvrdit").await
}

/// Příkaz `doladeni_zrusit`: zruší doladění bez uložení.
pub async fn doladeni_zrusit() -> Result<(), String> {
    prikaz_bez_argumentu("doladeni_zrusit").await
}
