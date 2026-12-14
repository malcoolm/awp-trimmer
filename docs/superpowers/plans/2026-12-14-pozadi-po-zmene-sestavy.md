# Pozadí se po změně sestavy přenastaví samo – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikace po změně sestavy a při startu nastaví uložené řezy známé sestavy, u neznámé
nabídne v menu „Nová sestava – nastavit“; `awp-probe slice` řezy ukládá do úložiště aplikace
(story #10).

**Architecture:** Nový modul `awp_core::store` (testovaný na všech OS) drží formát `state.json`,
klíč sestavy, atomický zápis, cesty k řezům, úklid generací a výběr řezů pro aktuální sestavu.
`awp_macos::app_support_dir` dá kořen úložiště. `awp-probe slice` i aplikace používají `Store`.
V aplikaci `sync` (start i `refresh` z #9) přečte sestavu, nastaví řezy a vrátí pohled pro
menu a okno.

**Tech Stack:** Rust 1.100.1 (edice 2024), `serde`/`serde_json`, `thiserror`, `tempfile` (testy),
Tauri 2.13, Leptos 0.8.

**Spec:** `docs/superpowers/specs/2026-12-14-pozadi-po-zmene-sestavy-design.md` (hlavní návrh
`docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`, kap. 7.5–7.7). Story:
https://github.com/malcoolm/awp-trimmer/issues/10

## Global Constraints

- `awp-core` a `xtask` se sestaví a projdou testy na Linuxu, Windows i macOS; cesty v testech
  přes `Path::join`, žádné pevné `/`. `unsafe` jen v `awp-macos` (tento plán žádný nepřidává).
  Clippy `-D warnings`, `cargo deny check` projde, `cargo xtask check` končí „všechny
  kontroly prošly“.
- Texty a dokumentace česky; commity anglicky, `(#10)`, poslední `(closes #10)`; práce na
  `main`; commit končí prázdným řádkem a `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Úložiště: `~/Library/Application Support/awp-trimmer/`; `state.json`; řezy
  `rendered/<klíč sestavy>/<běh>-<index>.png` (běh = čas v ms od UNIX epochy, index = pořadí
  člena v `setup.displays`).
- `state.json`: `{"version": 1, "setups": [{"id": SetupId, "slices": [{"member": SetupMember,
  "file": "rendered/<klíč>/<běh>-<i>.png", "pixel_size": {"width", "height"}}]}]}`; cesty
  relativní k úložišti s oddělovačem `/`. Zápis atomicky (dočasný soubor `state.json.tmp` ve
  stejném adresáři + přejmenování).
- Klíč sestavy: FNV-1a 64 bit (offset `0xcbf29ce484222325`, prime `0x100000001b3`) přes
  `serde_json::to_vec(&SetupId)`, 16 malých hex znaků. `DefaultHasher` se nepoužívá.
- Úklid: v `rendered/<klíč>/` zůstane aktuální běh a jeden nejnovější předchozí; chyby mazání
  jen na stderr.
- Řezy pro sestavu: vše, nebo nic. Chybí člen, soubor neexistuje nebo `pixel_size` ≠
  `display.pixel_size` → chyba a nenastaví se nic. Zrcadlená skupina → `system_id` kořene
  (displej v `setup.displays`).
- Nečitelný `state.json` nebo `version` ≠ 1 → chyba; aplikace ani probe ho nepřepíší.
  Neexistující `state.json` = prázdný stav.
- Popisky: menu „Nová sestava – nastavit“ (id `nastavit`, jen u neznámé sestavy, hned pod
  názvem sestavy); nápověda v okně: „Pro tuto sestavu zatím nejsou řezy. Nakrájej obrázek
  příkazem `awp-probe slice <obrázek>`.“
- AppKit (`displays`, `set_wallpaper`) jen v hlavním vlákně. V klidu žádné dotazování.

## Review Focus

- **Poškozený `state.json`** (ruční úprava, starší verze): pozadí se nemění, soubor se
  nepřepíše, aplikace běží. → testy `corrupt_state_is_error`, `unknown_version_is_error`
  (Task 1) a `sync_with_corrupt_state_keeps_wallpaper` (Task 4).
- **Smazaný řez** (uživatel promazal adresář): nic se nenastaví. → test
  `missing_file_is_error` (Task 2).
- **Změna rozlišení displeje** po uložení řezů: řez s jiným rozlišením se nenastaví. → test
  `size_mismatch_is_error` (Task 2).
- **Zrcadlené displeje**: řez dostane kořen skupiny, ne zrcadlící displej. → test
  `mirrored_group_uses_root` (Task 2).
- **Probe zapisuje, zatímco aplikace čte**: aplikace nikdy nevidí rozepsaný `state.json`. →
  test `save_is_atomic` (Task 1).

---

### Task 1: Stav úložiště a klíč sestavy (`awp-core::store`)

**Files:**
- Create: `crates/awp-core/src/store.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod store;`), `crates/awp-core/Cargo.toml`
  (`serde_json` z dev-dependencies do dependencies)

**Interfaces:**
- Consumes: `awp_core::setup::{SetupId, SetupMember}`, `awp_core::display::PixelSize`.
- Produces:
  ```rust
  pub const STATE_VERSION: u32 = 1;
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct StoredSlice { pub member: SetupMember, pub file: String, pub pixel_size: PixelSize }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct StoredSetup { pub id: SetupId, pub slices: Vec<StoredSlice> }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct State { pub version: u32, pub setups: Vec<StoredSetup> }   // Default: version 1, prázdné
  impl State { pub fn find(&self, id: &SetupId) -> Option<&StoredSetup>;
               pub fn record(&mut self, setup: StoredSetup); }        // nahradí záznam se stejným id
  #[derive(Debug, thiserror::Error)]
  pub enum StoreError { Io { path: PathBuf, message: String }, Parse(String),
                        UnsupportedVersion(u32), MissingSlice(String), MissingFile(PathBuf),
                        SizeMismatch { file: PathBuf, expected: PixelSize, actual: PixelSize } }
  pub fn setup_key(id: &SetupId) -> String;
  pub struct Store { root: PathBuf }
  impl Store { pub fn new(root: PathBuf) -> Store; pub fn root(&self) -> &Path;
               pub fn load(&self) -> Result<State, StoreError>;
               pub fn save(&self, state: &State) -> Result<(), StoreError>; }
  ```
  Chybové texty česky (`#[error("…")]`), např. `MissingSlice`: „sestava nemá řez pro displej {0}“.

- [ ] **Step 1: Write the failing tests** (`tempfile::tempdir()`, `fixtures::verified_setup()`)
  - `fnv_known_vectors`: pomocná `fnv1a64(b"") == 0xcbf29ce484222325`,
    `fnv1a64(b"a") == 0xaf63dc4c8601ec8c`.
  - `setup_key_is_stable_hex`: `setup_key(&id)` má 16 znaků `[0-9a-f]`, dvakrát stejný; sestava
    bez notebooku (`Setup::from_displays` z Dellů) má jiný klíč.
  - `missing_state_is_empty`: `load()` v prázdném adresáři → `State::default()`.
  - `state_roundtrip`: `save` pak `load` vrátí stejný stav (jedna sestava, dva řezy).
  - `save_is_atomic`: po `save` v adresáři není `state.json.tmp`; `save` do neexistujícího
    kořene ho vytvoří.
  - `record_replaces_same_setup`: dvakrát `record` se stejným `id` → `setups.len() == 1`
    s řezy z druhého; jiné `id` → 2.
  - `corrupt_state_is_error`: `state.json` = `"{"` → `Err(StoreError::Parse(_))`.
  - `unknown_version_is_error`: `{"version": 2, "setups": []}` →
    `Err(StoreError::UnsupportedVersion(2))`.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p awp-core store`
Expected: FAIL (modul `store` neexistuje)

- [ ] **Step 3: Implement** typy, `setup_key` (FNV-1a podle Global Constraints), `load`
  (neexistující soubor = default; `version` se kontroluje po deserializaci), `save`
  (`create_dir_all(root)`, zápis `state.json.tmp`, `rename`; chyby → `StoreError::Io`).

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS, bez varování

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core
git commit -m "feat(core): app state store with setup key and atomic save (#10)"
```

---

### Task 2: Řezy v úložišti a výběr pro sestavu (`awp-core::store`)

**Files:**
- Modify: `crates/awp-core/src/store.rs`

**Interfaces:**
- Consumes: Task 1; `awp_core::setup::Setup` (`displays: Vec<SetupDisplay { member, display }>`).
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq)]
  pub struct Assignment { pub system_id: u32, pub path: PathBuf }
  impl Store {
      /// Relativní cesta řezu: `rendered/<klíč>/<run>-<index>.png`.
      pub fn slice_file(id: &SetupId, run: u128, index: usize) -> String;
      pub fn absolute(&self, file: &str) -> PathBuf;              // root + segmenty podle `/`
      pub fn ensure_setup_dir(&self, id: &SetupId) -> Result<PathBuf, StoreError>;
      pub fn prune(&self, id: &SetupId, keep_run: u128);          // chyby jen na stderr
      pub fn assignments(&self, setup: &Setup, stored: &StoredSetup)
          -> Result<Vec<Assignment>, StoreError>;
  }
  ```

- [ ] **Step 1: Write the failing tests**
  - `slice_file_format`: `Store::slice_file(&id, 1700, 2) == format!("rendered/{}/1700-2.png", setup_key(&id))`;
    `absolute` z něj vede do `root.join("rendered").join(key).join("1700-2.png")`.
  - `prune_keeps_current_and_previous`: v adresáři sestavy soubory běhů 100, 200, 300 (po dvou
    indexech) a `poznamka.txt` → `prune(&id, 300)` nechá 200 a 300 a `poznamka.txt`, smaže 100.
  - `prune_missing_dir_is_noop`: neexistující adresář → bez paniky.
  - `assignments_for_known_setup`: `verified_setup()`, řezy pro všechny 3 členy (soubory
    existují, `pixel_size` = rozlišení displeje) → 3 přiřazení se `system_id` displejů a
    absolutními cestami, v pořadí `setup.displays`.
  - `missing_member_is_error`: záznam bez řezu pro notebook → `Err(MissingSlice(_))`.
  - `missing_file_is_error`: řez v záznamu, soubor neexistuje → `Err(MissingFile(_))`.
  - `size_mismatch_is_error`: `pixel_size` 1920×1080 u notebooku (3024×1964) →
    `Err(SizeMismatch { .. })`.
  - `mirrored_group_uses_root`: levý Dell `mirror_of = Some(3)` (zrcadlí pravý Dell, id 3),
    řez pro člena skupiny → přiřazení se `system_id == 3`, jedno pro skupinu.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p awp-core store`
Expected: FAIL (funkce chybí)

- [ ] **Step 3: Implement** podle signatur. `prune`: soubory `<běh>-<n>.png` (běh = číslo
  před první `-`), ponechat `keep_run` a největší jiný běh; ostatní soubory nechat. Logika
  odpovídá dosavadnímu `remove_old_runs` v `crates/awp-macos/examples/awp-probe.rs` (ten se
  v Tasku 3 odstraní). `assignments`: pro každý `SetupDisplay` najít `StoredSlice` se stejným
  `member`.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/store.rs
git commit -m "feat(core): slice files, generation cleanup and assignments for a setup (#10)"
```

---

### Task 3: `awp-probe slice` ukládá do úložiště aplikace

**Files:**
- Modify: `crates/awp-macos/src/lib.rs` (+ nový `crates/awp-macos/src/paths.rs`),
  `crates/awp-macos/examples/awp-probe.rs`, `docs/macos-overeni.md` (zmínky o adresáři probe)

**Interfaces:**
- Consumes: Task 1–2 (`Store`, `State`, `StoredSetup`, `StoredSlice`, `slice_file`,
  `absolute`, `ensure_setup_dir`, `prune`).
- Produces: `pub fn app_support_dir() -> Result<PathBuf, MacError>` =
  `$HOME/Library/Application Support/awp-trimmer` (chybí `HOME` → `MacError::Api("chybí proměnná HOME")`).

- [ ] **Step 1: Write the failing test** `app_support_dir_ends_with_app_name` (unit test v
  `paths.rs`): cesta končí `Library/Application Support/awp-trimmer` a je absolutní.

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p awp-macos --lib paths`
Expected: FAIL

- [ ] **Step 3: Implement `app_support_dir` and change `slice` in awp-probe**

Postup `slice`: `Store::new(app_support_dir()?)`; nejdřív `load()` (chyba = konec bez zápisu);
`run` v ms; `ensure_setup_dir`; řez člena s indexem `i` (pořadí `setup.displays`) uložit
`save_png` na `absolute(&slice_file(&id, run, i))`, při chybě smazat už zapsané a skončit;
`record` + `save`; `set_wallpaper` pro kořen každého řezu (jako dosud); `prune(&id, run)`.
Odstranit `slice_dir` a `remove_old_runs`. Výstup JSON beze změny (cesty absolutní).
V `docs/macos-overeni.md` u příkazů probe uvést nové umístění řezů.

- [ ] **Step 4: Verify**

Run: `cargo xtask check`, pak `cargo run --release -p awp-macos --example awp-probe -- slice <obrázek>`
Expected: kontroly projdou; v `~/Library/Application Support/awp-trimmer/` vznikne
`state.json` s aktuální sestavou a `rendered/<klíč>/` s řezy, pozadí se nastaví; po třetím
běhu zůstanou soubory jen ze dvou posledních.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-macos docs/macos-overeni.md
git commit -m "feat(macos): awp-probe slice stores slices in the app store (#10)"
```

---

### Task 4: Aplikace nastaví řezy po změně sestavy a při startu

**Files:**
- Create: `crates/app/src/mac/sync.rs`
- Modify: `crates/awp-core/src/view.rs` (pole `known`), `crates/app/src/mac/current.rs`,
  `crates/app/src/mac/tray.rs`, `crates/app/src/mac/watch.rs`, `crates/app/src/mac/mod.rs`,
  `crates/ui/src/app.rs`

**Interfaces:**
- Consumes: `Store`, `State::find`, `Store::assignments` (Task 1–2), `app_support_dir`
  (Task 3), `awp_macos::{displays, set_wallpaper}`, `Settle`/`refresh` (#9).
- Produces:
  ```rust
  // awp-core view.rs: SetupView dostane `pub known: bool` (setup_view vrací false)
  // mac/sync.rs
  #[derive(Debug, PartialEq)]
  pub enum Applied { Set, Unknown, Unreadable(String), Failed(String) }  // Unreadable = state.json nejde přečíst
  pub fn apply_with(store: &Store, setup: &Setup,
                    set: impl FnMut(u32, &Path) -> Result<(), String>) -> Applied;
  pub fn sync(mtm: MainThreadMarker, store: Option<&Store>) -> Result<SetupView, String>;
  // mac/current.rs: read_current nahradí sync; menu_label zůstává
  pub fn offer_new_setup(current: &Result<SetupView, String>) -> bool;  // Ok(v) && !v.known
  // mac/tray.rs: SetupMenuItem nahradí
  pub struct TrayMenu { menu: Menu<Wry>, setup: MenuItem<Wry>, new_setup: MenuItem<Wry> }
  impl TrayMenu { pub fn show(&self, current: &Result<SetupView, String>); }
  pub fn create_tray(app: &App, current: &Result<SetupView, String>) -> tauri::Result<TrayMenu>;
  ```

- [ ] **Step 1: Write the failing tests** (app testy běží na macOS; `tempfile` jako dev-dependency `crates/app`)
  - `apply_known_setup_sets_all` (`sync.rs`): uložený stav pro sestavu se 3 řezy → `Applied::Set`,
    setter zavolán 3× se správnými `system_id`.
  - `apply_unknown_setup`: prázdný stav → `Applied::Unknown`, setter nezavolán.
  - `sync_with_corrupt_state_keeps_wallpaper`: `state.json` = `"{"` → `Applied::Unreadable(_)`,
    setter nezavolán, `state.json` beze změny.
  - `apply_missing_file_fails`: řez chybí na disku → `Applied::Failed(_)`, setter nezavolán.
  - `apply_setter_error_continues`: setter selže u prvního displeje → ostatní se zavolají,
    výsledek `Applied::Failed(text s chybou)`.
  - `offer_new_setup_only_for_unknown` (`current.rs`): `Ok(known=false)` → true;
    `Ok(known=true)` → false; `Err` → false.
  - Upravit testy `awp-core::view` na pole `known == false`.
  Sestavu pro testy sestavit přímo z `Display` hodnot (testovací pomocník v `sync.rs`; fixtures
  `awp-core` jsou `cfg(test)` a v aplikaci nejsou dostupné).

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p awp-trimmer`
Expected: FAIL (`sync`, `offer_new_setup` chybí)

- [ ] **Step 3: Implement**
  - `apply_with`: `load` (chyba → `Unreadable`), `find` (`None` → `Unknown`), `assignments`
    (chyba → `Failed`), pak setter pro každé přiřazení; chyby setteru sesbírat a pokračovat.
    `Unreadable`, `Failed` i chyby zapsat na stderr.
  - `sync`: `displays` → `Setup` → `apply_with(…, |id, p| set_wallpaper(mtm, id, p).map_err(|e| e.to_string()))`
    (bez `store` → `Unreadable("úložiště nejde najít")`) → `setup_view` s
    `known = matches!(applied, Set | Failed(_))` (nečitelný stav = sestava se bere jako neznámá, spec).
  - `mod.rs` `setup`: `Store::new(app_support_dir())` (chyba → stderr, `None`), `manage(AppStore(Option<Store>))`,
    `current = sync(..)` (pozadí se tím nastaví i při startu), `create_tray(app, &current)`,
    `manage(TrayMenu)`. `watch::refresh` volá `sync` místo `read_current` a `TrayMenu::show`.
  - `TrayMenu::show`: `setup.set_text(menu_label(current))`; podle `offer_new_setup` vložit
    `new_setup` na pozici 1 (`menu.insert`), nebo ho odebrat (`menu.remove`), jen když se stav
    mění (`menu.get("nastavit")`). Chyby na stderr. Klik na `nastavit` → `open_window`.
  - UI: u `known == false` pod nadpisem odstavec s nápovědou z Global Constraints.

- [ ] **Step 4: Run tests and checks**

Run: `cargo xtask check`
Expected: PASS („všechny kontroly prošly“)

- [ ] **Step 5: Manual smoke check**

Run: `cargo xtask dev` na pozadí, pár sekund výstup, pak ukončit podle PID.
Expected: start bez chyb; se `state.json` z Tasku 3 aplikace nastaví pozadí (log bez chyb).

- [ ] **Step 6: Commit**

```bash
git add crates/awp-core/src/view.rs crates/app crates/ui Cargo.lock
git commit -m "feat(app): apply stored slices on setup change and at start (#10)"
```

---

### Task 5: Ověření na skutečné sestavě

**Files:**
- Modify: `docs/testing-sestavy.md` (sekce „Pozadí po změně sestavy (story #10)“)

- [ ] **Step 1: Zapsat kontrolní body** (*Když … pak …*):
  `awp-probe slice` pro sestavu s notebookem i bez něj → `state.json` a řezy v úložišti;
  zavření notebooku → do ~2 s řezy sestavy bez notebooku; otevření → řezy s notebookem;
  odpojení a připojení monitoru; probuzení; start aplikace nastaví řezy; neznámá sestava
  (např. monitor otočený na výšku) → pozadí beze změny, v menu „Nová sestava – nastavit“,
  okno s nápovědou; smazaný řez → pozadí beze změny, chyba v logu; po nastavení v logu
  nepřibude další obnovení (žádné zacyklení).
- [ ] **Step 2: Uživatel ověří body** na sestavě 2× 24" + notebook (`cargo xtask dev`);
  výsledky zapsat. Neúspěch = oprava v příslušném tasku.
- [ ] **Step 3: Commit**

```bash
git add docs/testing-sestavy.md
git commit -m "docs: automatic wallpaper verified on real setup (closes #10)"
```
