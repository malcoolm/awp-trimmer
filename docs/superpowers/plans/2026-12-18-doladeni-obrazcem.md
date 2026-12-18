# Doladění rozmístění zkušebním obrazcem – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tlačítko „Doladit obrazcem“ otevře na každém displeji okno přes celou plochu se
zkušebním obrazcem v mm; kliknutí vybere displej, šipky posouvají obrazec na něm, Enter
uloží a nakrájí, Esc zruší (story #30).

**Architecture:** Stav doladění (`Tuning`) a geometrie obrazce jsou čisté funkce v novém
modulu `awp-core/src/tuning.rs`. Aplikace drží `Tuning` v `TuningState`, otevírá a zavírá
okna `doladeni-{i}`, obsluhuje příkazy a po každé změně pošle událost `doladeni-zmeneno`;
`watch::refresh` doladění zruší, když se sestava změní. Okno doladění je komponenta
v `crates/ui/src/doladeni.rs`, připojená místo `App`, když adresa okna má parametr
`?doladeni={i}`; kreslí obrazec na `<canvas>`.

**Tech Stack:** Rust 2024, serde, thiserror, Tauri 2 (`WebviewWindowBuilder`), Leptos 0.8
CSR, `web-sys` (canvas).

**Spec:** `docs/superpowers/specs/2026-12-18-doladeni-obrazcem-design.md` (navazuje na
`2026-12-17-rozestaveni-v-okne-design.md` a `2026-12-18-ramecky-a-polohy-v-mm-design.md`).
Story: https://github.com/malcoolm/awp-trimmer/issues/30

## Global Constraints

- `unsafe` jen v `crates/awp-macos`; tento plán žádný nepotřebuje. Clippy `-D warnings`
  (i pro `wasm32`), `cargo xtask check` končí „všechny kontroly prošly“.
- `awp-core` bez macOS API, testuje se na všech OS. UI a aplikace se ověřují na sestavě.
- Česky texty, komentáře, dokumentace; commity anglicky s `(#30)`, `(closes #30)` až po
  ověření na sestavě 2× 24" + notebook; práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Formátovat jen dotčené soubory (`rustfmt --edition 2024 <soubory>`), ne `cargo fmt --all`.
- Hodnoty ze spec: krok šipky 1 mm, se Shiftem 10 mm; mřížka po 50 mm; kružnice po 100 mm
  se středem uprostřed obrysu na začátku doladění; úhlopříčky přes tento obrys; šipka ↑
  posune obrazec nahoru = displej v rozmístění o krok dolů (y roste dolů).
- Přesné texty: tlačítko `Doladit obrazcem`; panel `Klikněte na displej, který chcete
  posunout`, `Šipky posunou obrazec (Shift po 10 mm) · Enter uloží · Esc zruší`,
  `posunuto o x {dx} mm, y {dy} mm` (znaménko `+`/`−` U+2212, desetinná čárka, celá čísla
  bez desetin), `Displeje se překrývají`, `Rozmístění nejde uložit: {text}`; chyba
  v hlavním okně `Doladění nejde spustit: {text}`; chyby příkazů `sestava se mezitím
  změnila`, `doladění už běží`, `doladění neběží`, a stávající `BUSY` z `cut.rs`.
- Okno doladění: bez rámečku, bez stínu, neměnné velikosti, nad ostatními okny, poloha
  a velikost = `frame` displeje (body, stejně jako spike v #30).

## Review Focus

1. **Esc hned po otevření bez kliknutí:** fokus dostane okno na displeji s hlavním oknem
   (Task 3 `focus_index_*`; na sestavě bod 1 checklistu).
2. **Zavření notebooku / změna rozlišení během doladění:** okna se zavřou, nic se neuloží
   (Task 3 `stale_when_key_changes`, `stale_when_frame_changes`; checklist bod 6).
3. **Posun jednoho displeje nepohne obrazcem jinde:** obrazec je v souřadnicích stolu ze
   začátku doladění (Task 1 `nudge_keeps_other_displays`, Task 2 `pattern_is_anchored`).
4. **Enter při překryvu:** nic se neuloží, okna zůstanou (Task 1
   `confirm_rejects_overlap`).
5. **Zavření okna doladění systémem (⌘W):** obsluha `CloseRequested` skrývá jen `main`;
   okno doladění zavřené jinak než Esc doladění zruší (Task 3, krok s
   `WindowEvent::Destroyed`).

---

### Task 1: Stav doladění v jádru

**Files:**
- Create: `crates/awp-core/src/tuning.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod tuning;`),
  `crates/awp-core/src/arrange.rs` (`bounds` zveřejnit jako `pub fn outline`)

**Interfaces:**
- Consumes: `arrange::{overlaps, normalized}`, `PhysicalLayout`, `RectMm`.
- Produces:
  ```rust
  // arrange.rs
  pub fn outline(rects: impl IntoIterator<Item = RectMm>) -> Option<RectMm>; // dnešní `bounds`
  // tuning.rs
  pub const STEP_MM: f64 = 1.0;
  pub const STEP_SHIFT_MM: f64 = 10.0;
  #[derive(Debug, Clone, PartialEq)]
  pub struct Tuning { pub key: String, pub names: Vec<String>, pub start: PhysicalLayout,
                      pub layout: PhysicalLayout, pub outline: RectMm,
                      pub selected: Option<usize>, pub error: Option<String> }
  #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
  pub enum TuningError { #[error("Displeje se překrývají")] Overlap }
  impl Tuning {
      pub fn new(key: String, names: Vec<String>, layout: PhysicalLayout) -> Tuning; // start = layout, outline = obrys, selected None
      pub fn select(&mut self, index: usize);           // mimo rozsah nic
      pub fn nudge_pattern(&mut self, dx: f64, dy: f64); // displej selected o (-dx, -dy); bez výběru nic; smaže error
      pub fn offset(&self, index: usize) -> (f64, f64);  // posun obrazce od začátku = start - layout
      pub fn confirmable(&self) -> Result<PhysicalLayout, TuningError>; // normalized(layout), nebo Overlap
      pub fn view(&self) -> TuningView;
  }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct TuningView { pub key: String, pub names: Vec<String>, pub layout: PhysicalLayout,
                          pub outline: RectMm, pub selected: Option<usize>,
                          pub overlapping: Vec<usize>, pub offsets: Vec<(f64, f64)>,
                          pub error: Option<String> }
  pub fn offset_text(dx: f64, dy: f64) -> String; // "posunuto o x +3 mm, y −1 mm"
  ```

- [ ] **Step 1: Write the failing tests** (v `tuning.rs`; rozmístění dvou displejů 500×300
  vedle sebe s mezerou 15 mm, druhý na x = 515)

```rust
#[test] fn new_has_no_selection_and_start_outline() // selected None; outline == RectMm{0,0,1015,300}
#[test] fn nudge_without_selection_does_nothing()
#[test] fn nudge_up_moves_display_down() // select(1); nudge_pattern(0.0, -1.0) → layout[1].rect.y == 1.0
#[test] fn nudge_keeps_other_displays() // select(1); nudge_pattern(10.0, 0.0) → layout[0] == start[0], layout[1].x == 505
#[test] fn select_out_of_range_is_ignored() // select(5) → selected None
#[test] fn offset_is_pattern_shift() // select(1); nudge_pattern(3.0, -1.0) → offset(1) == (3.0, -1.0), offset(0) == (0.0, 0.0)
#[test] fn confirm_normalizes() // posunout displej 0 na x = -20 → confirmable().unwrap() má min x 0
#[test] fn confirm_rejects_overlap() // select(1); nudge_pattern(100.0, 0.0) → Err(TuningError::Overlap); view().overlapping == vec![0, 1]
#[test] fn nudge_clears_error() // error = Some(..); select(0); nudge → error None
#[test] fn offset_text_formats_sign_and_comma() // offset_text(3.0, -1.0) == "posunuto o x +3 mm, y −1 mm"; offset_text(0.5, 0.0) == "posunuto o x +0,5 mm, y 0 mm"
```

- [ ] **Step 2: Run** `cargo test -p awp-core tuning` → FAIL (modul neexistuje)
- [ ] **Step 3: Implement** `tuning.rs` podle Interfaces; `outline` je přejmenovaná
  `bounds` (volání v `arrange.rs` upravit). `overlapping` = indexy displejů, jejichž člen je
  v `overlaps(&layout)`, vzestupně. Čísla v `offset_text` zaokrouhlit na desetiny, nula bez
  znaménka.
- [ ] **Step 4: Run** `cargo test -p awp-core` → PASS
- [ ] **Step 5: Commit** `feat(core): tuning state for the test pattern (#30)`

### Task 2: Geometrie obrazce

**Files:**
- Modify: `crates/awp-core/src/tuning.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const GRID_MM: f64 = 50.0;
  pub const CIRCLE_STEP_MM: f64 = 100.0;
  #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
  pub enum Stroke {
      Grid { from: (f64, f64), to: (f64, f64) },     // mm na stole
      Diagonal { from: (f64, f64), to: (f64, f64) },
      Circle { center: (f64, f64), radius: f64 },
  }
  /// Tahy obrazce, které protínají `area` (obdélník displeje); `outline` = obrys na začátku.
  pub fn pattern(outline: RectMm, area: RectMm) -> Vec<Stroke>;
  ```
  Mřížka: svislé čáry `x = k · GRID_MM` (k celé) uvnitř `area` (včetně hran), každá od
  `area.y` do `area.y + area.height`; vodorovné obdobně. Úhlopříčky: obě úhlopříčky
  `outline` celé (oříznutí dělá canvas), jen pokud protínají `area`. Kružnice: střed
  `outline` uprostřed, poloměry `k · CIRCLE_STEP_MM` (k ≥ 1), jen ty, které `area`
  protínají (nejmenší vzdálenost středu od `area` ≤ r ≤ největší vzdálenost od rohů).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn grid_lines_inside_area() // area {60,0,100,40}: svislé Grid x == 100.0 a 150.0; vodorovné y == 0.0
#[test] fn pattern_is_anchored() // pattern(o, a) a pattern(o, a posunutá o 7 mm) mají stejné x svislých čar mřížky (pokud padnou do obou)
#[test] fn diagonals_are_outline_corners() // outline {0,0,1000,300}, area celé → Diagonal (0,0)-(1000,300) a (1000,0)-(0,300)
#[test] fn diagonal_outside_area_is_skipped() // area daleko mimo outline → žádné Diagonal
#[test] fn circles_crossing_area_only() // outline {0,0,1000,300} (střed 500,150), area {0,0,100,100}: vzdálenost středu od area ≈ 403,1, od nejvzdálenějšího rohu ≈ 522,0 → jediná Circle { r: 500.0 }
```

- [ ] **Step 2: Run** `cargo test -p awp-core tuning` → nové testy FAIL
- [ ] **Step 3: Implement** `pattern` podle Interfaces.
- [ ] **Step 4: Run** `cargo test -p awp-core` → PASS
- [ ] **Step 5: Commit** `feat(core): test pattern geometry in mm (#30)`

### Task 3: Doladění v aplikaci (stav, okna, příkazy)

**Files:**
- Create: `crates/app/src/mac/tuning.rs`
- Modify: `crates/app/src/mac/mod.rs` (modul, `.manage(TuningState::default())`, příkazy
  v `generate_handler!`, `CloseRequested` jen pro `main`, `WindowEvent::Destroyed` u
  `doladeni-*`), `crates/app/src/mac/watch.rs` (`refresh` volá `cancel_if_stale`),
  `crates/app/capabilities/default.json` (`"windows": ["main", "doladeni-*"]`)

**Interfaces:**
- Consumes: `Tuning`, `TuningView` (Task 1); `apply_check`, `current_displays` z
  `arrange.rs` (zpřístupnit `pub(super)`); `start_recut`, `CutState` z `cut.rs`.
- Produces:
  ```rust
  pub const CHANGED_EVENT: &str = "doladeni-zmeneno";
  pub const WINDOW_PREFIX: &str = "doladeni-";
  #[derive(Default)] pub struct TuningState(Mutex<Option<Session>>);
  struct Session { tuning: Tuning, frames: Vec<PointRect> } // frames v pořadí setup.displays
  pub fn is_stale(key: &str, frames: &[PointRect], current: &Setup) -> bool; // jiný klíč nebo jiné frames
  pub fn focus_index(frames: &[PointRect], point: (f64, f64)) -> usize;    // frame s bodem, jinak 0
  pub fn cancel_if_stale(app: &AppHandle, current: Option<&Setup>);       // z watch::refresh; None = zrušit
  #[tauri::command] pub fn zahajit_doladeni(app: AppHandle, key: String, layout: PhysicalLayout) -> Result<(), String>;
  #[tauri::command] pub fn stav_doladeni(state: State<TuningState>) -> Option<TuningView>;
  #[tauri::command] pub fn doladeni_vybrat(app: AppHandle, index: usize);
  #[tauri::command] pub fn doladeni_posun(app: AppHandle, dx: f64, dy: f64);
  #[tauri::command] pub fn doladeni_potvrdit(app: AppHandle) -> Result<(), String>;
  #[tauri::command] pub fn doladeni_zrusit(app: AppHandle);
  ```

`zahajit_doladeni`: `current_displays()`, `apply_check`; když `CutState::get() ==
CutStatus::Busy` → `BUSY`; když stav už `Some` → `doladění už běží`. Uloží `Session`
(`Tuning::new(key, názvy v pořadí setup.displays přes `view::display_name` – zveřejnit jako `pub fn`, layout)`) a pro každý
displej `i` otevře `WebviewWindowBuilder::new(app, format!("doladeni-{i}"),
WebviewUrl::App(format!("index.html?doladeni={i}").into()))` s `decorations(false)`,
`resizable(false)`, `shadow(false)`, `always_on_top(true)`, `position(frame.x, frame.y)`,
`inner_size(frame.width, frame.height)`. Když build selže, zavře už otevřená okna, stav
vyprázdní a vrátí chybu. Pak `set_focus` na okně `focus_index(frames, střed hlavního okna
v bodech)` (`outer_position`/`outer_size` děleno `scale_factor`; bez hlavního okna 0).
`doladeni_vybrat`/`doladeni_posun`: změní `Tuning`, pošle `CHANGED_EVENT`; bez sezení nic.
`doladeni_potvrdit`: bez sezení `doladění neběží`; `confirmable()` chyba → uloží
`error = Some("Rozmístění nejde uložit: Displeje se překrývají")`, pošle událost, vrátí
`Ok(())`; jinak `current_displays()`, `is_stale` → zrušit a `Err(sestava se mezitím
změnila)`; `start_recut(app, setup, layout)` chyba → `error`, událost; úspěch → zavřít.
Zavřít = vzít stav (`take`) a `destroy()` všech oken s `WINDOW_PREFIX` (stav se bere dřív,
aby `Destroyed` nevolalo rušení znovu). `WindowEvent::Destroyed` okna `doladeni-*`, když
stav ještě běží → zavřít (zrušení). `cancel_if_stale` vola `refresh` s `synced.setup`.
Žádný příkaz nedrží zámek stavu během `destroy`, `build` ani `emit`.

- [ ] **Step 1: Write the failing tests** (v `tuning.rs` aplikace, sestava jako v testech
  `arrange.rs`)

```rust
#[test] fn stale_when_key_changes() // is_stale(klíč jiné sestavy, frames, &setup) == true
#[test] fn stale_when_frame_changes() // stejný klíč, frame s jinou šířkou → true
#[test] fn not_stale_for_same_setup() // klíč a frames ze setup → false
#[test] fn focus_index_finds_frame() // frames [(0,0,1920,1080),(1920,0,1920,1080)], bod (2000, 500) → 1
#[test] fn focus_index_defaults_to_first() // bod mimo všechny → 0
```

- [ ] **Step 2: Run** `cargo test -p awp-trimmer tuning` → FAIL
- [ ] **Step 3: Implement** modul podle Interfaces a úpravy `mod.rs`, `watch.rs`,
  capabilities.
- [ ] **Step 4: Run** `cargo test --workspace` a `cargo clippy --workspace -- -D warnings`
  → PASS
- [ ] **Step 5: Commit** `feat(app): tuning windows over every display (#30)`

### Task 4: Okno doladění a tlačítko v hlavním okně

**Files:**
- Create: `crates/ui/src/doladeni.rs`
- Modify: `crates/ui/src/main.rs` (výběr komponenty podle `?doladeni=`),
  `crates/ui/src/tauri.rs` (příkazy a `on_tuning_changed`), `crates/ui/src/stul.rs`
  (tlačítko), `crates/ui/Cargo.toml` (`web-sys` features `CanvasRenderingContext2d`,
  `HtmlCanvasElement`, `Location`, `UrlSearchParams`), `crates/ui/style.css`

**Interfaces:**
- Consumes: příkazy z Task 3, `TuningView`, `pattern`, `Stroke`, `offset_text`,
  `STEP_MM`, `STEP_SHIFT_MM` (Task 1–2).
- Produces:
  ```rust
  // tauri.rs
  pub async fn zahajit_doladeni(key: &str, layout: &PhysicalLayout) -> Result<(), String>;
  pub async fn stav_doladeni() -> Result<Option<TuningView>, String>;
  pub async fn doladeni_vybrat(index: usize) -> Result<(), String>;
  pub async fn doladeni_posun(dx: f64, dy: f64) -> Result<(), String>;
  pub async fn doladeni_potvrdit() -> Result<(), String>;
  pub async fn doladeni_zrusit() -> Result<(), String>;
  pub fn on_tuning_changed(f: impl Fn() + 'static); // listen_event("doladeni-zmeneno", f)
  // doladeni.rs
  #[component] pub fn Doladeni(index: usize) -> impl IntoView;
  // main.rs: index z `?doladeni=` → mount_to_body(move || view!{ <Doladeni index/> }), jinak App
  ```

Okno: `LocalResource` se `stav_doladeni`, obnovované `on_tuning_changed`; `<canvas>` přes
celé okno (CSS `position:fixed; inset:0`), velikost `innerWidth/innerHeight ×
devicePixelRatio`, překreslení při změně stavu a `resize`. Převod mm → px: `sx =
innerWidth / rect.width`, `sy = innerHeight / rect.height`, `px = (x − rect.x) · sx`.
Kreslení: pozadí `#111`; `Grid` 1 px `#2f6a99`; `Diagonal` 3 px `#ffffff`; `Circle` 2 px
`#f5b942` (`ellipse` s poloměry `r·sx`, `r·sy`); vybraný displej modrý okraj 8 px
`#4a9eff` uvnitř hrany; překrývající se displej překryv `rgba(255,0,0,0.25)`. Panel
uprostřed obrazovky (horní pruh může zakrývat lišta systému): název displeje, buď
`Klikněte na displej…` (bez výběru) nebo na vybraném `offset_text`, řádek ovládání,
`Displeje se překrývají` u překrývajících se displejů, `error` červeně.
Klávesy přes `window_event_listener(ev::keydown, …)`: šipky (`preventDefault`) →
`doladeni_posun` s krokem `STEP_MM`/`STEP_SHIFT_MM` ve směru šipky (↑ = `dy` záporné),
`Enter` → `doladeni_potvrdit`, `Escape` → `doladeni_zrusit`. `pointerdown` na canvasu →
`doladeni_vybrat(index)`. Chyby příkazů vypsat do konzole (`leptos::logging::error!`).
Když `stav_doladeni` vrátí `None`, okno nic nekreslí (aplikace ho právě zavírá).
Hlavní okno: tlačítko `Doladit obrazcem` v `.ovladani` mezi „Podle systému“ a „Použít“,
`disabled=!lze_upravit()`, kliknutí → `zahajit_doladeni(&key, &normalized(&layout()))`,
chyba → `selhani.set(Some(format!("Doladění nejde spustit: {text}")))`.

- [ ] **Step 1: Build** `cargo clippy -p awp-ui --target wasm32-unknown-unknown -- -D warnings`
  a `trunk build` v `crates/ui` → PASS (UI nemá testy; logika je v jádru)
- [ ] **Step 2: Run** `cargo xtask check` → „všechny kontroly prošly“
- [ ] **Step 3: Smoke test** `cargo xtask dev`: tlačítko otevře okna na všech displejích,
  Esc je zavře bez kliknutí (Review Focus 1); šipka bez výběru nic nedělá
- [ ] **Step 4: Commit** `feat(ui): test pattern window and tuning button (#30)`

### Task 5: Dokumentace a ověření na sestavě

**Files:**
- Modify: `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (kap. 7.8: doladění
  obrazcem – tlačítko, ovládání, okna přes displeje, odkaz na návrh #30),
  `docs/testing-sestavy.md` (nová sekce)

Sekce `## Doladění zkušebním obrazcem (story #30)` ve stylu sekce #29 (příprava: aplikace
z `cargo xtask dist` z `main`, nakrájená sestava), tabulka `| # | Když … | pak … | Výsledek |`:

1. kliknu „Doladit obrazcem“ → na všech displejích obrazec přes celou plochu, čáry
   navazují podle aktuálního rozmístění; Esc hned (bez kliknutí) vše zavře, nic se nezmění
2. kliknu na displej → modrý okraj, panel ukazuje posun 0
3. šipka / Shift+šipka → obrazec na displeji se hned posune o 1 / 10 mm směrem šipky,
   ostatní displeje se nehnou, panel ukazuje posun
4. doladím, až čáry navazují, Enter → okna zmizí, krájí se, pozadí přes rámečky navazuje,
   stůl v okně ukazuje nové uložené rozmístění
5. posunu do překryvu a Enter → červený nádech, „Rozmístění nejde uložit: Displeje se
   překrývají“, nic se neuloží
6. během doladění zavřu notebook (nebo změním rozlišení) → okna zmizí, nic se neuloží
7. horní lišta systému: zda zakrývá horní pruh obrazce (jen poznamenat)

- [ ] **Step 1: Write** sekci a úpravu kap. 7.8
- [ ] **Step 2: Commit** `docs: tuning by the test pattern in spec and checklist (#30)`
- [ ] **Step 3: Ověření** na domácí sestavě (notebook + iPad přes Sidecar) autorem, výsledky
  do tabulky; story zůstává `Rozpracováno` do ověření na sestavě 2× 24" + notebook (po
  Novém roce), pak commit `(closes #30)`.
