# Kostra aplikace v liště – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** AWP Trimmer běží v horní liště bez ikony v Docku, menu ukazuje název aktuální
sestavy a mění ho po změně sestavy, okno ukazuje seznam displejů (story #9).

**Architecture:** `awp-core` dostane serializovatelný pohled na sestavu (`SetupView`) a její
název. `crates/ui` (Leptos CSR, Trunk) ho zobrazí. `crates/app` (Tauri 2) drží aktuální
`SetupView` ve stavu, ukazuje ho v menu lišty a vrací ho příkazem `aktualni_sestava`.
Události z `awp_macos::watch` spustí odpočet ustálení 2 s, po něm se sestava přečte znovu.
Na jiném OS než macOS je `crates/app` prázdná binárka, na jiném cíli než `wasm32` je
prázdná i `crates/ui` (varianta A návrhu).

**Tech Stack:** Rust 1.100.1 (edice 2024), Tauri 2.13 (`tray-icon`, `image-png`), Leptos 0.8
(`csr`), Trunk 0.22, `wasm-bindgen`, `wasm-bindgen-futures`, `serde-wasm-bindgen`.

**Spec:** `docs/superpowers/specs/2026-12-14-kostra-aplikace-design.md` (hlavní návrh
`docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`, kap. 7.1, 7.6, 7.8). Story:
https://github.com/malcoolm/awp-trimmer/issues/9

## Global Constraints

- `awp-core` a `xtask` se sestaví a projdou testy na Linuxu, Windows i macOS. Linuxové
  workflow „Kontroly“ (`checks.yml`) se nemění a musí projít.
- `unsafe` jen v `awp-macos`; tento plán žádný nepřidává. Clippy `-D warnings`, workspace
  lints (`[lints] workspace = true`) i v nových crates. `cargo deny check` projde.
- Texty UI a dokumentace česky; commity anglicky, `(#9)`, poslední `(closes #9)`; práce
  na `main`.
- Stabilní verze: `tauri = "2.13"`, `tauri-build = "2.13"` (nebo odpovídající 2.x), `leptos = "0.8"`.
- Ustálení sestavy: **2 s** bez další události (`DisplaysChanged`, `Woke`). `SpaceChanged`
  se v této story ignoruje (#11).
- Žádné periodické dotazování; odpočet se spouští jen událostí.
- Popisky: menu „Otevřít AWP Trimmer“, „Ukončit“; chyba čtení „Sestavu nejde zjistit“;
  okno a jeho titulek „AWP Trimmer“; název bez displejů „Žádný displej“; displej bez názvu
  „Neznámý monitor“; událost pro UI `sestava-zmenena`; příkaz `aktualni_sestava`.
- *(Volba plánu:)* balíčky `awp-trimmer` (`crates/app`, binárka `awp-trimmer`) a `awp-ui`
  (`crates/ui`).
- *(Volba plánu:)* `crates/ui/dist` vzniká Trunkem; `cargo xtask check` ho na macOS sestaví
  před clippy (zároveň ověří, že UI jde přeložit pro WASM). `dist/` je v `.gitignore`.
- *(Volba plánu:)* odpočet ustálení je vlákno se `sleep` a číslem generace; výsledek se do
  hlavního vlákna vrací přes `AppHandle::run_on_main_thread`. AppKit (`awp_macos::displays`)
  se volá jen z hlavního vlákna; příkaz `aktualni_sestava` čte jen uložený stav.

## Review Focus

- **Dávka událostí při zavření notebooku** (desítky `DisplaysChanged` během milisekund):
  sestava se přečte jednou, 2 s po poslední. → test `burst_runs_once` v Tasku 4.
- **Čtení displejů selže**: menu „Sestavu nejde zjistit“, příkaz vrátí chybu, aplikace běží.
  → test `menu_label_for_error` v Tasku 3.
- **Zrcadlené displeje**: v názvu i seznamu jen jednou (kořen skupiny). → test
  `mirrored_group_counts_once` v Tasku 1.
- **Displej bez názvu**: „Neznámý monitor“, ne prázdný text. → test
  `empty_name_is_unknown_monitor` v Tasku 1.
- **Okno zavřené a znovu otevřené po změně sestavy**: ukáže aktuální sestavu (čte ze stavu,
  ne z doby otevření). → ověření v Tasku 5.

---

### Task 1: Pohled na sestavu a její název v `awp-core`

**Files:**
- Create: `crates/awp-core/src/view.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod view;`)

**Interfaces:**
- Consumes: `Setup`, `SetupDisplay` (`setup.rs`), `Display`, `PixelSize`, `Rotation`, `SizeMm`
  (`display.rs`), `display_size_mm` (`size.rs`), testovací `fixtures`.
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct DisplayView { pub name: String, pub builtin: bool, pub pixel_size: PixelSize,
                           pub rotation: Rotation, pub size_mm: SizeMm }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct SetupView { pub name: String, pub displays: Vec<DisplayView> }
  pub fn setup_name(setup: &Setup) -> String;
  pub fn setup_view(setup: &Setup) -> SetupView;
  ```

- [ ] **Step 1: Write the failing tests** (`#[cfg(test)] mod tests` ve `view.rs`)
  - `verified_setup_name`: `verified_setup()` s názvy displejů přepsanými na „DELL P2419H“ (oba
    Delly) a „Vestavěný displej“ (notebook) → `"2× DELL P2419H + Vestavěný displej"`.
  - `different_monitors_in_setup_order`: Delly pojmenované „A“ a „B“, bez notebooku →
    `"A + B"` v pořadí `setup.displays`.
  - `builtin_is_last`: notebook (v `setup.displays` první) pojmenovaný „Vestavěný displej“,
    jeden Dell „DELL“ → `"DELL + Vestavěný displej"`.
  - `empty_name_is_unknown_monitor`: Dell s názvem `""` (i jen mezery) → `"Neznámý monitor"`.
  - `no_displays`: `Setup::from_displays(&[])` → `"Žádný displej"`, `displays` prázdné.
  - `mirrored_group_counts_once`: levý Dell s `mirror_of = Some(3)` (zrcadlí pravý) →
    název jen jednou „DELL P2419H“ (bez „2×“), `setup_view(..).displays.len() == 1`.
  - `view_lists_displays`: `setup_view(&verified_setup())` má 3 položky ve stejném pořadí
    jako `setup.displays`; u notebooku `builtin == true`, `pixel_size == 3024×1964`,
    `size_mm == display_size_mm(display, None)`.
  - `view_roundtrips_json`: `serde_json` serializace a deserializace `SetupView` vrátí shodnou
    hodnotu.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core view`
Expected: FAIL (modul `view` neexistuje)

- [ ] **Step 3: Implement `setup_name` and `setup_view` in `view.rs`**

Název: projít `setup.displays`, nejdřív externí, pak vestavěné; shodné (oříznuté) názvy
sloučit v pořadí prvního výskytu a sečíst (`"{n}× {název}"` pro n > 1, znak `×` U+00D7);
spojit `" + "`. Prázdný název → „Neznámý monitor“ (slučuje se taky). `size_mm` přes
`display_size_mm(&d.display, None)`. Komentáře česky.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS, žádná varování

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/view.rs crates/awp-core/src/lib.rs
git commit -m "feat(core): setup name and serializable setup view (#9)"
```

---

### Task 2: Frontend `crates/ui` a kontroly s Trunkem

**Files:**
- Create: `crates/ui/Cargo.toml`, `crates/ui/index.html`, `crates/ui/Trunk.toml`,
  `crates/ui/src/main.rs`, `crates/ui/src/app.rs`, `crates/ui/src/tauri.rs`, `crates/ui/style.css`
- Modify: `Cargo.toml` (members `crates/ui`), `rust-toolchain.toml`
  (`targets = ["wasm32-unknown-unknown"]`), `.gitignore` (`crates/ui/dist/`),
  `xtask/src/main.rs`, `.github/workflows/os-checks.yml`, `deny.toml`

**Interfaces:**
- Consumes: `awp_core::view::{SetupView, DisplayView}` (Task 1).
- Produces: `crates/ui/dist/` (Trunk), který vloží Tauri v Tasku 3; v `xtask`
  `struct Step { program: &'static str, args: Vec<&'static str>, dir: &'static str }`
  a `fn check_steps(macos: bool) -> Vec<Step>`; událost `sestava-zmenena` a příkaz
  `aktualni_sestava`, které frontend volá (implementuje Task 3/4).

- [ ] **Step 1: Write the failing xtask tests** (nahradí `check_runs_clippy_deny_and_tests`)
  - `check_steps_other_os`: `check_steps(false)` = clippy workspace (jako dosud), `deny check`,
    `test --workspace --locked`, vše `program == "cargo"`, `dir == ""` (kořen).
  - `check_steps_macos`: `check_steps(true)` = nejdřív `trunk build` s `dir == "crates/ui"`,
    pak stejné kroky jako `false` a mezi clippy workspace a `deny` navíc
    `cargo clippy -p awp-ui --target wasm32-unknown-unknown --locked -- -D warnings`.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p xtask`
Expected: FAIL (`check_steps` nemá parametr)

- [ ] **Step 3: Implement `Step`, `check_steps(macos)`; `check()` volá `check_steps(cfg!(target_os = "macos"))` a spouští `program` v `root().join(dir)`**

- [ ] **Step 4: Create `crates/ui`**

- `Cargo.toml`: balíček `awp-ui`, `publish = false`, `[lints] workspace = true`; závislosti jen
  `[target.'cfg(target_arch = "wasm32")'.dependencies]`: `leptos = { version = "0.8", features = ["csr"] }`,
  `awp-core` (cesta), `serde`, `wasm-bindgen`, `wasm-bindgen-futures`, `serde-wasm-bindgen`.
- `main.rs`: moduly `app` a `tauri` jen pro `wasm32`; `main` na `wasm32` volá
  `leptos::mount::mount_to_body(app::App)`, jinde nic.
- `tauri.rs`: `wasm_bindgen` extern na `window.__TAURI__.core.invoke` (`catch`, async)
  a `window.__TAURI__.event.listen`; funkce
  `pub async fn aktualni_sestava() -> Result<SetupView, String>` a
  `pub fn on_setup_changed(f: impl Fn() + 'static)` (closure se drží po celou dobu běhu
  přes `Closure::forget`, okno žije stejně dlouho jako stránka).
- `app.rs`: komponenta `App`: `LocalResource` volající `aktualni_sestava`, obnoví se na
  `sestava-zmenena`. Zobrazí nadpis s `name` a tabulku: Displej, Rozlišení (`1920 × 1080 px`),
  Otočení (`0°`), Velikost (`530 × 301 mm`, zaokrouhleno), Vestavěný (`ano`/prázdné).
  Při chybě text chyby. Styl prostý (systémové písmo, světlý i tmavý režim přes
  `prefers-color-scheme`); vzhled se řeší až s mockupy.
- `Trunk.toml`: `[build] target = "index.html"`, `dist = "dist"`.

- [ ] **Step 5: Workspace, toolchain, CI, deny**

- `Cargo.toml` members + `crates/ui`; `rust-toolchain.toml` `targets = ["wasm32-unknown-unknown"]`.
- `os-checks.yml`: k `cargo-deny` v `taiki-e/install-action` přidat `trunk@0.22.2`
  (na Windows se nespouští, nevadí).
- `deny.toml` `[graph]`: `targets = ["aarch64-apple-darwin", "x86_64-apple-darwin",
  "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "wasm32-unknown-unknown"]`
  s komentářem (graf jen pro cíle, na kterých projekt běží). Nové licence nebo advisories
  hlášené `cargo deny` přidat jen ty skutečně hlášené, každou s komentářem a odkazem na #9.

- [ ] **Step 6: Verify**

Run: `cargo xtask check`
Expected: `trunk build` vytvoří `crates/ui/dist/index.html` a `.wasm`, všechny kroky projdou
(„všechny kontroly prošly“). Navíc `cargo clippy --workspace --all-targets --locked -- -D warnings`
bez Trunku (jako linuxové CI) projde.

- [ ] **Step 7: Commit**

```bash
git add Cargo.toml Cargo.lock rust-toolchain.toml .gitignore deny.toml crates/ui xtask .github/workflows/os-checks.yml
git commit -m "feat(ui): Leptos frontend skeleton built with Trunk (#9)"
```

---

### Task 3: Aplikace `crates/app` v liště

**Files:**
- Create: `crates/app/Cargo.toml`, `crates/app/build.rs`, `crates/app/tauri.conf.json`,
  `crates/app/capabilities/default.json`, `crates/app/icons/icon.png`,
  `crates/app/icons/tray.png`, `crates/app/src/main.rs`, `crates/app/src/mac/mod.rs`,
  `crates/app/src/mac/current.rs`, `crates/app/src/mac/tray.rs`
- Modify: `Cargo.toml` (members `crates/app`), `xtask/src/main.rs` (příkaz `dev`), `deny.toml`
  (jen skutečně hlášené licence), `README.md` (jak spustit `cargo xtask dev`)

**Interfaces:**
- Consumes: `awp_core::{setup::Setup, view::{setup_view, SetupView}}`,
  `awp_macos::{displays, MainThreadMarker}`, `crates/ui/dist` (Task 2).
- Produces (pro Task 4):
  ```rust
  // mac/current.rs
  pub struct CurrentSetup(pub Mutex<Result<SetupView, String>>);
  pub fn read_current(mtm: MainThreadMarker) -> Result<SetupView, String>;
  pub fn menu_label(current: &Result<SetupView, String>) -> String;
  #[tauri::command] pub fn aktualni_sestava(state: State<CurrentSetup>) -> Result<SetupView, String>;
  // mac/tray.rs
  pub struct SetupMenuItem(pub MenuItem<Wry>);   // ve stavu Tauri
  pub fn create_tray(app: &App) -> tauri::Result<SetupMenuItem>;
  ```

- [ ] **Step 1: Write the failing tests** (`current.rs`)
  - `menu_label_for_setup`: `Ok(SetupView { name: "2× DELL P2419H + Vestavěný displej", .. })`
    → stejný text.
  - `menu_label_for_error`: `Err("…")` → `"Sestavu nejde zjistit"`.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p awp-trimmer`
Expected: FAIL (crate neexistuje / `menu_label` chybí)

- [ ] **Step 3: Create the crate**

- `Cargo.toml`: balíček `awp-trimmer`, `publish = false`, `[lints] workspace = true`, `[[bin]] name = "awp-trimmer"`;
  `[target.'cfg(target_os = "macos")'.dependencies]`: `tauri = { version = "2.13", features = ["tray-icon", "image-png"] }`,
  `awp-core`, `awp-macos`, `serde`; `[target.'cfg(target_os = "macos")'.build-dependencies]`: `tauri-build = "2"`.
- `build.rs`: na macOS `tauri_build::build()`, jinde nic (`#[cfg(target_os = "macos")]`;
  build skript běží pro hostitele, který je v CI i lokálně shodný s cílem).
- `main.rs`: `#[cfg(target_os = "macos")] mod mac;` `main` na macOS `mac::run()`, jinde
  vypíše „AWP Trimmer je jen pro macOS“ a skončí kódem 1.
- `tauri.conf.json`: `productName` „AWP Trimmer“, `identifier` `cz.malcoolm.awp-trimmer`,
  `build.frontendDist` `"../ui/dist"`, `app.withGlobalTauri: true`, jedno okno `label` `main`,
  `title` „AWP Trimmer“, 900×600, `visible: false`; `bundle.active: false` (balení je #12).
- `capabilities/default.json`: okno `main`, oprávnění `core:default`.
- Ikony: `icons/tray.png` 36×36 px šablona (černá s alfou: dva obdélníky monitorů vedle sebe
  a pod nimi menší), `icons/icon.png` 512×512 (tři bílé obdélníky na tmavě modrém pozadí).
  Vyrobit jednorázovým programem v scratchpadu (`image`), commitnout jen PNG.

- [ ] **Step 4: Implement `mac/current.rs`, `mac/tray.rs`, `mac/mod.rs`**

- `read_current`: `awp_macos::displays(mtm)` → `Setup::from_displays` → `setup_view`; chybu
  převést na text a vypsat na stderr.
- `create_tray`: menu = `MenuItem` s id `sestava`, `enabled = false`, text `menu_label(..)`;
  oddělovač; `otevrit` „Otevřít AWP Trimmer“; oddělovač; `ukoncit` „Ukončit“.
  `TrayIconBuilder::with_id("main")`, `include_image!("icons/tray.png")`,
  `icon_as_template(true)`, `show_menu_on_left_click(true)`. `otevrit` → okno `main`
  `show()`, `unminimize()`, `set_focus()`; `ukoncit` → `app.exit(0)`.
- `run()`: `tauri::Builder::default()`, `invoke_handler(generate_handler![aktualni_sestava])`,
  `setup`: `app.set_activation_policy(ActivationPolicy::Accessory)`,
  `MainThreadMarker::new().expect("setup běží v hlavním vlákně")`, `manage(CurrentSetup(..))`
  s výsledkem `read_current`, `create_tray`, `manage(SetupMenuItem)`.
  `on_window_event`: `CloseRequested` → `api.prevent_close()` a `window.hide()`.
- `xtask`: `Dev` („Spustí aplikaci: Trunk sestaví UI, pak cargo run“) = `fn dev_steps() -> Vec<Step>`:
  `trunk build` v `crates/ui`, `cargo run -p awp-trimmer`. Na jiném OS než macOS `bail!`
  „cargo xtask dev je jen pro macOS“. Test `dev_steps_build_ui_then_run`.

- [ ] **Step 5: Run tests and checks**

Run: `cargo xtask check`
Expected: PASS včetně `menu_label_*` a `dev_steps_build_ui_then_run`

- [ ] **Step 6: Manual check**

Run: `cargo xtask dev`
Expected: ikona v liště, žádná v Docku; menu ukazuje název sestavy (neaktivní), Otevřít
zobrazí okno s tabulkou displejů, zavření okna aplikaci neukončí, Ukončit ji ukončí.

- [ ] **Step 7: Commit**

```bash
git add Cargo.toml Cargo.lock deny.toml README.md crates/app xtask
git commit -m "feat(app): menu bar app with setup name and window (#9)"
```

---

### Task 4: Název sestavy se po změně sám obnoví

**Files:**
- Create: `crates/app/src/mac/settle.rs`, `crates/app/src/mac/watch.rs`
- Modify: `crates/app/src/mac/mod.rs` (spustit hlídání v `setup`)

**Interfaces:**
- Consumes: `CurrentSetup`, `SetupMenuItem`, `read_current`, `menu_label` (Task 3),
  `awp_macos::{watch, SystemEvent, Watcher, MainThreadMarker}`.
- Produces (pro #10):
  ```rust
  // mac/settle.rs – odpočet ustálení, nezávislý na Tauri
  pub struct Settle { /* delay, Arc<AtomicU64> generace */ }
  impl Settle { pub fn new(delay: Duration) -> Settle;
                pub fn trigger(&self, f: impl FnOnce() + Send + 'static); }
  // mac/watch.rs
  pub const SETTLE_DELAY: Duration = Duration::from_secs(2);
  pub fn start(app: &AppHandle, mtm: MainThreadMarker);
  fn refresh(app: &AppHandle, mtm: MainThreadMarker); // přečte sestavu, stav, menu, emit
  ```

- [ ] **Step 1: Write the failing tests** (`settle.rs`, zpoždění 50 ms, výsledky přes `mpsc`)
  - `runs_after_delay`: jeden `trigger` → `f` proběhne, ne dřív než po 50 ms.
  - `burst_runs_once`: pět `trigger` po 10 ms, každý posílá své číslo → přijde jen poslední
    (`recv_timeout(500 ms)` = 4, další `recv_timeout(200 ms)` je `Timeout`).
  - `separate_triggers_both_run`: dva `trigger` 150 ms od sebe → oba proběhnou.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p awp-trimmer settle`
Expected: FAIL (`Settle` neexistuje)

- [ ] **Step 3: Implement `Settle`**

`trigger` zvýší generaci a spustí vlákno, které po `delay` zavolá `f`, jen když je generace
stále jeho. Dokumentační komentář: žádné dotazování, vlákno jen čeká na jednu událost.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p awp-trimmer settle`
Expected: PASS

- [ ] **Step 5: Implement `watch.rs` and call `watch::start` in `setup`**

Handler `watch`: `DisplaysChanged` a `Woke` → `settle.trigger(move || app.run_on_main_thread(...))`,
kde closure získá `MainThreadMarker::new().expect(..)` a zavolá `refresh`; `SpaceChanged`
ignorovat (komentář: #11). `refresh`: `read_current`, uložit do `CurrentSetup`,
`SetupMenuItem.0.set_text(menu_label(..))`, `app.emit("sestava-zmenena", ())`; chyby Tauri
vypsat na stderr, nepanikařit. `Watcher` není `Send`, proto ho drží `thread_local!`
v hlavním vlákně po celou dobu běhu (komentář proč).

- [ ] **Step 6: Run checks and manual check**

Run: `cargo xtask check`, pak `cargo xtask dev`
Expected: kontroly projdou; po zavření notebooku se do ~2 s změní název v menu
i v otevřeném okně, po otevření se vrátí.

- [ ] **Step 7: Commit**

```bash
git add crates/app/src
git commit -m "feat(app): refresh setup name after display changes settle (#9)"
```

---

### Task 5: Ověření na skutečné sestavě

**Files:**
- Modify: `docs/testing-sestavy.md` (sekce „Aplikace v liště (story #9)“ místo „Zatím žádné“)

- [ ] **Step 1: Zapsat kontrolní body** (tvar *Když … pak …*): ikona v liště a ne v Docku;
  název sestavy v menu; změna po zavření a otevření notebooku (do ~2 s); po probuzení
  aktuální název; Otevřít AWP Trimmer ukáže tabulku displejů; okno zavřené a znovu otevřené
  po změně sestavy ukáže novou sestavu; zavření okna aplikaci neukončí; Ukončit ano;
  světlý i tmavý režim lišty (šablonová ikona).
- [ ] **Step 2: Uživatel ověří body na sestavě 2× 24" + notebook** (`cargo xtask dev`);
  výsledky zapsat do sekce. Neúspěch = oprava v příslušném tasku, ne odklad.
- [ ] **Step 3: Commit**

```bash
git add docs/testing-sestavy.md
git commit -m "docs: menu bar app verified on real setup (closes #9)"
```
