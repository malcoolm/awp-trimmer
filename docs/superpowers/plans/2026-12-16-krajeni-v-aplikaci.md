# Krájení obrázku v aplikaci – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Uživatel vybere obrázek v okně nebo v menu v liště a aplikace ho nakrájí pro
aktuální sestavu (výchozí výřez, mezera 15 mm), uloží kopii do knihovny a nastaví pozadí
(story #17).

**Architecture:** Pipeline z `awp-probe slice` se přesune do `awp-core` (modul `cut`) jako
funkce bez nastavování pozadí; volá ji `awp-probe` i aplikace. Aplikace otevře panel pluginu
Tauri `dialog`, v hlavním vlákně přečte sestavu, krájí ve vedlejším vlákně a pozadí nastaví
existujícím `refresh`. Stav krájení (`CutStatus` v `awp-core::view`) drží aplikace, menu podle
něj mění položku „Vybrat obrázek…“ a okno ho čte příkazem a událostí.

**Tech Stack:** Rust (edice 2024), `image`, Tauri 2.13, `tauri-plugin-dialog` 2, Leptos 0.8 (CSR).

**Spec:** `docs/superpowers/specs/2026-12-16-krajeni-v-aplikaci-design.md` (podklad návrh
`2026-12-11-awp-trimmer-design.md` kap. 7.4, 7.7, 7.8). Story:
https://github.com/malcoolm/awp-trimmer/issues/17

## Global Constraints

- `unsafe` jen v `crates/awp-macos`, každý blok s `// SAFETY:`; tento plán žádný `unsafe`
  nepotřebuje. Clippy `-D warnings`; `cargo xtask check` končí „všechny kontroly prošly“.
- `awp-core` se sestaví a testuje na Linuxu i Windows (žádné macOS API, cesty přes `Path`).
- Aplikace (`crates/app`) je jen pro macOS: nové závislosti pod
  `[target.'cfg(target_os = "macos")'.dependencies]`.
- Texty, komentáře, dokumentace česky; commity anglicky s `(#17)`, poslední `(closes #17)`;
  práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Výchozí mezera **15 mm** (`DEFAULT_GAP_MM`), všechny displeje souvislé, výchozí výřez.
- Vše, nebo nic: selhání zápisu řezu nebo `state.json` smaže zapsané řezy a `state.json`
  nezmění; pozadí se nemění.
- `state.json` zůstává verze 1; nové pole `image` je nepovinné.
- Přesné texty UI:
  - položka menu: `Vybrat obrázek…`; během panelu/krájení neaktivní `Krájím…`
  - okno, neznámá sestava: `Pro tuto sestavu zatím nejsou řezy. Vyberte obrázek.`
  - okno, tlačítko: `Vybrat obrázek…` / během `Krájím…` (neaktivní)
  - nízké rozlišení: `Obrázek je pro displej {název} malý, zvětší se {x,y}×.` (jedno desetinné
    místo, desetinná čárka)
  - chyba: `Obrázek nejde nakrájet: {chyba}`
  - pozadí nejde nastavit: `Obrázek je nakrájený, ale pozadí nejde nastavit: {problém}`
  - jiná sestava: `Obrázek je nakrájený pro sestavu {název}; nastaví se, až ji znovu připojíte.`

## Review Focus

1. **Dvojí výběr za sebou** (dvojklik na položku, klik v menu při otevřeném panelu z okna):
   druhý panel ani druhé krájení nesmí začít. Test `pick_is_ignored_while_busy` (Task 4).
2. **Zrušení panelu**: stav se vrátí na předchozí výsledek, položka zase aktivní, nic se
   nezapíše. Test `cancel_restores_previous_status` (Task 4).
3. **Soubor s příponou `.jpg`, ale obsahem HEIC nebo textu**: chyba „nepodporovaný formát“,
   nic se nezapíše do knihovny ani `rendered/`. Test `unsupported_file_writes_nothing` (Task 2).
4. **Stejný obrázek vybraný podruhé**: knihovna má jednu kopii, `state.json` ukazuje na ni,
   staré řezy uklidí `prune`. Test `same_image_is_copied_once` (Task 1) a
   `second_cut_keeps_one_library_copy` (Task 2).
5. **Starší `state.json` bez pole `image`** (uživatelé 0.2/0.3): načte se, sestava zůstane
   známá. Test `state_without_image_loads` (Task 1).

---

### Task 1: Knihovna a pole `image` v záznamu sestavy

**Files:**
- Create: `crates/awp-core/src/library.rs`
- Modify: `crates/awp-core/src/lib.rs` (modul `library`), `crates/awp-core/src/store.rs`
  (`StoredSetup.image`), `crates/awp-core/src/slice.rs` (`decode_image`, `LoadedImage.format`)

**Interfaces:**
- Produces:
  - `slice::ImageKind` = `enum { Jpeg, Png, WebP }` s `fn extension(self) -> &'static str`
    (`"jpg"`, `"png"`, `"webp"`)
  - `slice::decode_image(bytes: Vec<u8>) -> Result<LoadedImage, SliceError>`; `load_image(path)`
    zůstane jako `std::fs::read` + `decode_image`
  - `LoadedImage { pixels, icc_profile, kind: ImageKind }`
  - `library::import(store: &Store, bytes: &[u8], kind: ImageKind) -> Result<String, StoreError>`
    – vrátí relativní cestu `library/<hash16>.<přípona>` (hash = FNV-1a 64 obsahu, stejná
    funkce jako `setup_key`, zpřístupnit jako `pub(crate) fn fnv1a64`); existující soubor se
    nepřepisuje; zápis přes `<cíl>.tmp` + `write_synced` + přejmenování
  - `StoredSetup.image: Option<String>` s `#[serde(default, skip_serializing_if = "Option::is_none")]`

- [ ] **Step 1: Testy** v `library.rs` a `store.rs`:
  - `import_writes_hash_named_copy`: `import` vrátí `library/<16 hex>.png`, soubor má přesně
    vstupní bajty;
  - `same_image_is_copied_once`: dvakrát stejné bajty → stejná cesta, v `library/` jeden
    soubor; jiné bajty → jiná cesta;
  - `import_leaves_no_tmp_file`: po `import` v `library/` není `*.tmp`;
  - `state_without_image_loads`: JSON verze 1 se záznamem bez `image` se načte, `image == None`;
    uložený záznam s `image: None` pole `image` neobsahuje;
  - v `slice.rs`: `decode_image_reports_kind` (PNG → `ImageKind::Png`, JPEG → `Jpeg`, WebP → `WebP`).
- [ ] **Step 2:** `cargo test -p awp-core` – nové testy neprojdou (chybí typy).
- [ ] **Step 3:** Implementovat podle Interfaces; existující testy `load_image` musí projít beze změny.
- [ ] **Step 4:** `cargo test -p awp-core` – vše prošlo.
- [ ] **Step 5:** Commit `feat(core): image library copy and source image in setup record (#17)`.

### Task 2: Sdílené krájení `cut::cut_for_setup` v `awp-core`

**Files:**
- Create: `crates/awp-core/src/cut.rs`
- Modify: `crates/awp-core/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 (`decode_image`, `library::import`, `StoredSetup.image`), existující
  `derive_layout`, `continuous_area`, `default_crop`, `low_resolution`, `slice`, `save_png`,
  `Store::{load, save, ensure_setup_dir, slice_file, absolute}`.
- Produces:
  - `pub const DEFAULT_GAP_MM: f64 = 15.0;`
  - `pub fn cut_for_setup(store: &Store, setup: &Setup, image: &Path, gap_mm: f64) -> Result<CutResult, CutError>`
  - `pub struct CutResult { pub setup_id: SetupId, pub run: u128, pub low_resolution: Vec<LowResolutionNamed> }`
  - `pub struct LowResolutionNamed { pub member: SetupMember, pub name: String, pub magnification: f64 }`
    (`name` = název kořenového displeje člena přes `view` pravidlo pro prázdný název)
  - `pub enum CutError` (`thiserror`): `Image(#[from] SliceError)`, `Store(#[from] StoreError)`,
    `NoDisplays` („sestava nemá žádný displej“)

Pořadí uvnitř (vše, co může selhat, před zápisem řezů): přečíst bajty → `decode_image` →
`store.load()` → rozložení (`derive_layout(setup, gap_mm, &BTreeMap::new())`), oblast všech
členů (`NoDisplays`, když `None`) → výřez → upozornění → `library::import` → `slice` →
zapsat PNG (`run` = ms od epochy, jako dnes v probe) → `state.record`
s `image: Some(cesta)` → `store.save`. Při chybě zápisu řezu nebo `save` smazat zapsané řezy.
`prune` nevolá (volá ho volající až po nastavení pozadí).

- [ ] **Step 1: Testy** v `cut.rs` (fixtures `two_dells`-like sestava z `fixtures.rs`,
  syntetický PNG ze `slice.rs` testů – přesunout pomocníka `pattern`/`png_bytes` do
  `fixtures.rs`, dočasné úložiště `tempfile`):
  - `cut_writes_slices_and_record`: v `state.json` záznam sestavy, řez pro každého člena
    s `pixel_size` displeje, soubory existují, `image == Some("library/…png")`;
  - `unsupported_file_writes_nothing`: soubor s textem → `CutError::Image(UnsupportedFormat)`,
    `library/` i `rendered/` prázdné/neexistují, `state.json` neexistuje;
  - `unreadable_state_writes_nothing`: poškozený `state.json` → `CutError::Store(Parse)`,
    `rendered/` bez souborů, `state.json` beze změny;
  - `failed_save_removes_slices`: `state.json.tmp` je adresář (zápis selže) →
    `CutError::Store`, v `rendered/<klíč>/` žádné PNG;
  - `second_cut_keeps_one_library_copy`: dvakrát stejný obrázek → jedna kopie, druhý `run` > první;
  - `low_resolution_is_named`: obrázek 100×50 px pro dva Delly → upozornění s `name`
    „Displej 1“/„Displej 2“ a `magnification > 1.0`;
  - `empty_setup_is_error`: sestava bez displejů → `CutError::NoDisplays`, nic nezapsáno.
- [ ] **Step 2:** `cargo test -p awp-core cut` – neprojde.
- [ ] **Step 3:** Implementovat `cut_for_setup`.
- [ ] **Step 4:** `cargo test -p awp-core` – vše prošlo.
- [ ] **Step 5:** Commit `feat(core): shared cutting of an image for a setup (#17)`.

### Task 3: `awp-probe` používá sdílené krájení

**Files:**
- Modify: `crates/awp-macos/examples/awp-probe.rs`, `README.md`

**Interfaces:**
- Consumes: `cut::{cut_for_setup, DEFAULT_GAP_MM, CutResult}`.

- [ ] **Step 1:** `slice` v probe: sestava z `awp_macos::displays` → `cut_for_setup` →
  nastavit řezy přes `store.assignments(&setup, state.find(&id))` a `set_wallpaper`
  (zrcadlené displeje jako dnes) → `store.prune(&id, run)`. Výstupní JSON beze změny
  (`slices` s `system_id`, `mirrored_by`, `name`, `path`; `low_resolution` s `name`,
  `magnification`).
- [ ] **Step 2:** `--mezera` u `layout` i `slice`: `default_value_t = DEFAULT_GAP_MM`.
- [ ] **Step 3:** README: krájení je v aplikaci („Vybrat obrázek…“ v okně nebo v menu);
  `awp-probe slice` zůstává jako vývojový nástroj, výchozí mezera 15 mm.
- [ ] **Step 4:** `cargo xtask check` – prošlo; ručně `cargo run -p awp-macos --release
  --example awp-probe -- slice <obrázek>` nastaví pozadí a v `library/` je kopie.
- [ ] **Step 5:** Commit `refactor(probe): slice through shared core cutting (#17)`.

### Task 4: Stav krájení a jeho podoba v menu a okně

**Files:**
- Modify: `crates/awp-core/src/view.rs` (typ `CutStatus` sdílený s UI)
- Create: `crates/app/src/mac/cut.rs` (čisté funkce + testy; zapojení až Task 5)
- Modify: `crates/app/src/mac/mod.rs` (modul)

**Interfaces:**
- Produces (v `awp_core::view`, `Serialize`/`Deserialize`, `Clone`, `PartialEq`):
  ```rust
  pub enum CutStatus {
      Idle,
      Busy,                                   // panel otevřený nebo krájení běží
      Done { setup: String, current: bool, warnings: Vec<String>, problem: Option<String> },
      Failed(String),
  }
  ```
  `warnings` jsou hotové texty upozornění (viz Global Constraints).
- Produces (v `mac/cut.rs`):
  - `pub fn warning_text(name: &str, magnification: f64) -> String`
  - `pub fn menu_item(status: &CutStatus) -> (&'static str, bool)` – `Busy` →
    `("Krájím…", false)`, jinak `("Vybrat obrázek…", true)`
  - `pub fn opens_window(status: &CutStatus) -> bool` – po krájení z menu: `Failed` → true;
    `Done` s `current && (problem.is_some() || !warnings.is_empty())` → true; jinak false
  - `pub struct CutState { status: Mutex<CutStatus>, previous: Mutex<CutStatus> }` s
    `try_begin(&self) -> bool` (Busy, uloží předchozí; false, když už Busy),
    `cancel(&self)` (vrátí předchozí), `finish(&self, CutStatus)`, `get(&self) -> CutStatus`

- [ ] **Step 1: Testy** v `mac/cut.rs`:
  - `warning_text_uses_decimal_comma`: `warning_text("DELL P2419H", 1.44)` ==
    `"Obrázek je pro displej DELL P2419H malý, zvětší se 1,4×."`;
  - `menu_while_busy` / `menu_when_idle_or_done`;
  - `opens_window_on_failure`, `opens_window_on_warning`, `opens_window_on_problem`,
    `no_window_on_clean_success`, `no_window_for_other_setup` (`current: false` s upozorněním);
  - `pick_is_ignored_while_busy`: druhé `try_begin` vrátí false;
  - `cancel_restores_previous_status`: `finish(Failed)` → `try_begin` → `cancel` → `get() == Failed`.
- [ ] **Step 2:** `cargo test -p awp-trimmer cut` – neprojde.
- [ ] **Step 3:** Implementovat.
- [ ] **Step 4:** `cargo test -p awp-trimmer` – prošlo.
- [ ] **Step 5:** Commit `feat(app): cutting status and its menu and window behaviour (#17)`.

### Task 5: Zapojení v aplikaci: panel, vlákno, menu, příkazy

**Files:**
- Modify: `crates/app/Cargo.toml` (`tauri-plugin-dialog = "2"`), `crates/app/src/mac/mod.rs`
  (plugin, `CutState` ve stavu, příkazy), `crates/app/src/mac/cut.rs` (spuštění),
  `crates/app/src/mac/tray.rs` (položka), `crates/app/src/mac/current.rs` (zrušit
  `offer_new_setup` a jeho test)

**Interfaces:**
- Consumes: Task 2 (`cut_for_setup`, `DEFAULT_GAP_MM`), Task 4, `watch::refresh`,
  `tray::open_window` (zpřístupnit `pub(super)`).
- Produces:
  - `pub fn pick_and_cut(app: &AppHandle, from_menu: bool)` v `mac/cut.rs`
  - příkazy `#[tauri::command] vybrat_obrazek(app: AppHandle)` (= `pick_and_cut(&app, false)`)
    a `stav_krajeni(state: State<CutState>) -> CutStatus`
  - událost `krajeni-zmeneno` (bez dat) po každé změně stavu
  - `TrayMenu::show_cut(&self, status: &CutStatus)`

Průběh `pick_and_cut`: `CutState::try_begin` (jinak konec) → obnovit menu, emit → aktivovat
aplikaci (`app.show()`; ověřit, že panel z menu je v popředí) → `app.dialog().file()
.add_filter("Obrázky", &["jpg","jpeg","png","webp"]).pick_file(callback)` → v callbacku:
`None` → `cancel` + obnovit menu + emit; `Some(cesta)` (`FilePath::into_path`) →
`run_on_main_thread`: `displays` → `Setup` (chyba → `finish(Failed)`) → `std::thread::spawn`:
`cut_for_setup(store, &setup, &cesta, DEFAULT_GAP_MM)` → `run_on_main_thread`: při chybě
`finish(Failed(text))` a `eprintln!`; při úspěchu `refresh(app, mtm)`, `store.prune(&setup_id,
run)`, a `Done { setup: setup_name(&setup), current: aktuální id == setup_id, warnings,
problem: aktuální view.problem }`; když `refresh` displeje nepřečte (`Err(text)`), pak `current: true, problem: Some(text)` → obnovit menu, emit → když `from_menu && opens_window`,
`open_window`. Chybějící úložiště (`AppStore(None)`) → `Failed("úložiště aplikace nejde najít")`.

Menu: položka `Vybrat obrázek…` (id `vybrat`) trvale pod názvem sestavy místo „Nová sestava –
nastavit“; `show` už položku nevkládá ani neodebírá.

- [ ] **Step 1:** Přidat závislost a plugin (`.plugin(tauri_plugin_dialog::init())`);
  `cargo xtask check` projde (`cargo deny` přijme licence; jinak přidat licenci do
  `deny.toml` s komentářem).
- [ ] **Step 2:** Menu, příkazy, `pick_and_cut`, odstranění `offer_new_setup`.
- [ ] **Step 3:** `cargo xtask check` – prošlo.
- [ ] **Step 4:** Ručně `cargo xtask dev`: z menu vybrat obrázek → pozadí se změní, okno se
  neotevře; zrušit panel → položka zase aktivní; vybrat textový soubor přejmenovaný na
  `.jpg` → otevře se okno (prázdné do Task 6, stav je v `stav_krajeni`).
- [ ] **Step 5:** Commit `feat(app): pick and cut an image from the tray menu (#17)`.

### Task 6: Okno: tlačítko a výsledek krájení

**Files:**
- Modify: `crates/ui/src/tauri.rs`, `crates/ui/src/app.rs`, `crates/ui/style.css`

**Interfaces:**
- Consumes: příkazy `vybrat_obrazek`, `stav_krajeni`, událost `krajeni-zmeneno`, `CutStatus`.
- Produces: `tauri::vybrat_obrazek() -> Result<(), String>`, `tauri::stav_krajeni() ->
  Result<CutStatus, String>`, `tauri::on_cut_changed(f)` (obecný `listen` pro obě události).

Okno: nad tabulkou tlačítko `Vybrat obrázek…` (při `Busy` text `Krájím…`, `disabled`); u
neznámé sestavy místo nápovědy s `awp-probe` text `Pro tuto sestavu zatím nejsou řezy.
Vyberte obrázek.`; pod tlačítkem výsledek: `Failed` → `Obrázek nejde nakrájet: …` (třída
`chyba`); `Done` s `problem` → `Obrázek je nakrájený, ale pozadí nejde nastavit: …` (`chyba`);
`Done` s `current: false` → text o jiné sestavě; jinak každé upozornění jako odstavec
(třída `napoveda`). Stav se načte při startu a znovu po `krajeni-zmeneno`.

- [ ] **Step 1:** Implementovat; `trunk build` přes `cargo xtask check` projde.
- [ ] **Step 2:** Ručně `cargo xtask dev`: krájení z okna (tlačítko neaktivní během krájení,
  upozornění u malého obrázku), chyba z menu otevře okno s textem.
- [ ] **Step 3:** Commit `feat(ui): pick an image and show the cutting result in the window (#17)`.

### Task 7: Kontrolní body a ověření na sestavě

**Files:**
- Modify: `docs/testing-sestavy.md` (nová sekce „Krájení v aplikaci (story #17)“)

- [ ] **Step 1:** Sekce s body *Když … pak …* (aplikace z `cargo xtask dist`, nový uživatel
  bez řezů): výběr z okna u neznámé sestavy; výběr z menu se zavřeným oknem; malý obrázek
  (upozornění, okno se otevře); soubor HEIC nebo přejmenovaný text (chyba, pozadí zůstane);
  zrušení panelu; zavření a otevření notebooku po nakrájení (řezy z aplikace se vrátí);
  smazání originálu a kontrola kopie v `library/`; panel z menu je v popředí.
- [ ] **Step 2:** Commit `docs: cutting checklist (#17)`; push; ruční ověření s uživatelem,
  výsledky zapsat a uzavřít commitem `docs: cutting in the app verified on real setup (closes #17)`.
