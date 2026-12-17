# Rozestavění displejů v okně – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** V okně jde displeje aktuální sestavy přetáhnout na stole s náhledem obrázku pod
nimi a „Použít“ rozmístění uloží, nakrájí a nastaví pozadí (story #28).

**Architecture:** Čistá logika (překryv, přichytávání, normalizace, obdélník obrázku v mm,
pohled pro okno, náhled obrázku) je v `awp-core` a testuje se na všech OS; okno (Leptos/WASM)
ji volá přímo, takže náhled počítá stejný kód jako krájení. Aplikace přidá tři příkazy
(rozmístění, náhled, použití) nad `recut` z #18. Stůl jsou HTML prvky s pointer událostmi.

**Tech Stack:** Rust 2024, `image` 0.25 (jpeg), Tauri 2 (`tauri::ipc::Response`), Leptos 0.8 CSR, `web-sys`/`js-sys`.

**Spec:** `docs/superpowers/specs/2026-12-17-rozestaveni-v-okne-design.md` (navazuje na
`2026-12-17-rozmisteni-displeju-design.md`; mockup A v
`.superpowers/brainstorm/72841-1797539552/content/rozmisteni-layout.html`, první karta).
Story: https://github.com/malcoolm/awp-trimmer/issues/28

## Global Constraints

- `unsafe` jen v `crates/awp-macos`; tento plán žádný nepotřebuje. Clippy `-D warnings`
  (i pro `wasm32`), `cargo xtask check` končí „všechny kontroly prošly“.
- `awp-core` bez macOS API; nové funkce se testují v `awp-core`. UI a aplikace se ověřují na
  sestavě.
- Česky texty, komentáře, dokumentace; commity anglicky s `(#28)`, poslední `(closes #28)` až
  po ověření; práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Formátovat jen dotčené soubory (`rustfmt --edition 2024 <soubory>`), ne `cargo fmt --all`.
- Hodnoty ze spec: přichytávání **3 mm** (`SNAP_MM`), šipky **1 mm**, se Shiftem **10 mm**,
  náhled delší strana nejvýš **1600 px**, JPEG kvalita **85**, adresář `library/nahledy/`.
- Přesné texty UI: `Podle systému`, `Použít`, `Displeje se překrývají`,
  `Nejdřív vyberte obrázek`, `Podrobnosti`, poloha `{jméno}: x {x} mm · y {y} mm`,
  chyby příkazů `sestava se mezitím změnila`, `krájení už běží`.

## Review Focus

1. **Otočený displej (na výšku):** rozměry v mm i náhled na výšku (Task 1 `overlaps`
   a Task 4 testy s otočeným displejem; ověření na iPadu otočeném v Nastavení, je-li to možné).
2. **Zrcadlená skupina:** jeden člen v rozmístění a jeden prvek na stole (Task 4
   `layout_view_mirrored_setup`).
3. **Sestava z 0.4 bez uloženého rozmístění:** `saved: false`, „Použít“ aktivní bez úprav
   (Task 4 `layout_view_without_stored_layout_is_unsaved`).
4. **Chybějící kopie obrázku:** `layout_view` vrátí `image: None`, náhled chybu, okno šedé
   displeje bez pádu (Task 3 `preview_missing_copy_is_error`, Task 4 `layout_view_missing_copy_has_no_image`).
5. **Rozmístění odeslané pro starou sestavu** (změna mezi načtením a „Použít“): chyba
   „sestava se mezitím změnila“, nic se nezapíše (Task 5 `apply_check_rejects_other_setup`).

---

### Task 1: Úpravy rozmístění v jádře (`arrange`)

**Files:**
- Create: `crates/awp-core/src/arrange.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod arrange;`)

**Interfaces:**
- Produces:
  - `pub const SNAP_MM: f64 = 3.0;`
  - `pub fn overlaps(layout: &PhysicalLayout) -> BTreeSet<SetupMember>`
  - `pub fn snap(layout: &PhysicalLayout, index: usize, proposed: RectMm, tolerance_mm: f64) -> RectMm`
  - `pub fn normalized(layout: &PhysicalLayout) -> PhysicalLayout`

- [ ] **Step 1: Write the failing tests** (v `arrange.rs`; rozmístění skládat ručně z `LayoutDisplay`
  s členy `SetupMember { identities: vec![], ordinal: i }`)

```rust
#[test] fn touching_edges_do_not_overlap()      // A 0..100, B 100..200 (x) -> overlaps prázdné
#[test] fn overlapping_pair_is_reported()       // A 0..100, B 99..199 -> {A, B}; třetí C daleko není
#[test] fn overlap_tolerance_is_hundredth_mm()  // B začíná na 99.995 -> prázdné
#[test] fn snap_left_edge_to_right_edge()       // A 0..100; navržené B.x = 102 -> 100 (do 3 mm)
#[test] fn snap_centers_vertically()             // A y 0..200 (střed 100); B výška 100, navržené y = 52 -> 50
#[test] fn snap_axes_independently()            // x se přichytí, y mimo toleranci zůstane
#[test] fn no_snap_beyond_tolerance()            // navržené B.x = 104 -> 104
#[test] fn snap_picks_nearest_candidate()        // dva kandidáti v toleranci -> bližší
#[test] fn snap_ignores_itself()                  // jediný displej -> navržené beze změny
#[test] fn normalized_moves_min_to_zero()         // displeje na x -50 a 20, y 10 -> x 0 a 70, y 0
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core arrange::`
Expected: FAIL při překladu (modul nemá funkce).

- [ ] **Step 3: Implement** `overlaps`, `snap`, `normalized` podle Interfaces. `snap`: pro osu x
  kandidáti = {levá, střed, pravá} navrženého × {levá, střed, pravá} ostatních displejů
  (index `index` se vynechá); vezme se rozdíl s nejmenší absolutní hodnotou ≤ tolerance
  a posune se o něj celý obdélník; osa y stejně, nezávisle. Překryv: průnik s kladnou šířkou
  i výškou větší než 0,01 mm.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core arrange::`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/arrange.rs crates/awp-core/src/lib.rs
git commit -m "feat(core): overlap, snapping and normalisation of a layout (#28)"
```

---

### Task 2: `recut` odmítne překryv a ukládá normalizované rozmístění

**Files:**
- Modify: `crates/awp-core/src/cut.rs` (`validate_layout`, `recut`)

**Interfaces:**
- Consumes: Task 1 `overlaps`, `normalized`
- Produces: `recut(store, setup, Some(layout), gap)` uloží `normalized(layout)`; překryv → `CutError::InvalidLayout`

- [ ] **Step 1: Write the failing tests** (v `cut.rs`)

```rust
#[test] fn recut_rejects_overlapping_layout()
// moved_layout s pravým Dellem posunutým na x = levý.x + 10 -> Err(InvalidLayout), state.json beze změny
#[test] fn recut_stores_normalized_layout()
// rozmístění posunuté o (-30, -20) mm celé -> uložené má nejmenší x i y = 0 a stejné vzájemné polohy
```

- [ ] **Step 2: Run** `cargo test -p awp-core cut::` — Expected: FAIL (překryv projde, uloží se nenormalizované).

- [ ] **Step 3: Implement**: `validate_layout` navíc `overlaps(layout).is_empty()`; `recut` normalizuje zadané rozmístění před krájením.

- [ ] **Step 4: Run** `cargo test -p awp-core` — Expected: PASS

- [ ] **Step 5: Commit** `fix(core): recut rejects overlaps and stores a normalised layout (#28)`

---

### Task 3: Náhled obrázku v knihovně

**Files:**
- Modify: `crates/awp-core/src/library.rs`
- Modify: `crates/awp-core/src/cut.rs` (náhled při krájení)

**Interfaces:**
- Produces:
  - `pub const PREVIEW_MAX_PX: u32 = 1600;`
  - `pub fn preview_file(image: &str) -> String` — `library/nahledy/<název kopie bez přípony>.jpg`
  - `pub fn preview(store: &Store, image: &str) -> Result<PathBuf, SliceError>` — vrátí absolutní cestu; chybí-li náhled, vytvoří ho z kopie
  - `pub(crate) fn write_preview(store: &Store, image: &str, pixels: &RgbImage) -> Result<PathBuf, SliceError>`

- [ ] **Step 1: Write the failing tests** (v `library.rs`; obrázek `fixtures::pattern`)

```rust
#[test] fn preview_file_name()                 // "library/0123456789abcdef.png" -> "library/nahledy/0123456789abcdef.jpg"
#[test] fn preview_fits_max_size()             // kopie 4000×1000 -> náhled 1600×400, JPEG
#[test] fn small_image_preview_keeps_size()    // kopie 800×600 -> náhled 800×600
#[test] fn preview_is_cached()                 // druhé volání nečte kopii: smazat kopii po prvním volání, druhé projde
#[test] fn preview_missing_copy_is_error()     // kopie neexistuje -> Err(SliceError::Read(_))
#[test] fn preview_rejects_foreign_path()      // "../x.png" -> Err (žádný zápis mimo úložiště)
```

a v `cut.rs`:

```rust
#[test] fn cut_writes_preview()                // po cut_for_setup existuje store.absolute(preview_file(záznam.image))
```

- [ ] **Step 2: Run** `cargo test -p awp-core library:: cut::cut_writes_preview` — Expected: FAIL při překladu.

- [ ] **Step 3: Implement**: zmenšení `image::imageops::resize` (filtr `Triangle`) jen když je
  delší strana > 1600, kódování `JpegEncoder::new_with_quality(.., 85)`, zápis atomicky
  (dočasný soubor + přejmenování jako `import`). Cizí cesta (`!is_plain_relative`) →
  `SliceError::Read(io::Error::new(ErrorKind::InvalidInput, ..))`. V `cut_with` po zapsání
  řezů `write_preview` z dekódovaného obrázku; chyba se jen vypíše (`eprintln!`), krájení
  nezastaví.

- [ ] **Step 4: Run** `cargo test -p awp-core` — Expected: PASS

- [ ] **Step 5: Commit** `feat(core): image preview in the library (#28)`

---

### Task 4: Pohled na rozmístění pro okno

**Files:**
- Modify: `crates/awp-core/src/crop.rs` (`image_rect_mm`)
- Modify: `crates/awp-core/src/view.rs` (`LayoutView`, `layout_view`)

**Interfaces:**
- Consumes: `layout_for`, `derive_layout`, `DEFAULT_GAP_MM`, `setup_name`/`display_name`
- Produces:
  - `pub fn image_rect_mm(area: RectMm, crop: Crop) -> RectMm` — celý obrázek v mm při výřezu `crop` namapovaném na `area`
  - `pub struct LayoutView { pub key: String, pub names: Vec<String>, pub layout: PhysicalLayout, pub system: PhysicalLayout, pub saved: bool, pub image: Option<PixelSize> }` (`Serialize, Deserialize`; `names` v pořadí `layout.displays`)
  - `pub fn layout_view(store: &Store, setup: &Setup) -> Result<LayoutView, StoreError>`

Pravidla `layout_view`: `layout` = `layout_for(setup, uložené, DEFAULT_GAP_MM, &{})`;
`system` = `derive_layout(setup, DEFAULT_GAP_MM, &{})`; `saved` = uložené existuje a
`layout_for` vrátil `Reused`; `image` = rozměr kopie v knihovně (`image::image_dimensions`),
`None` bez záznamu, bez kopie nebo když soubor chybí.

- [ ] **Step 1: Write the failing tests**

```rust
// crop.rs
#[test] fn image_rect_for_full_crop_is_area()     // crop FULL -> rovno area
#[test] fn image_rect_extends_beyond_area()       // area 0,0,200×100; crop x 0.25 w 0.5 y 0 h 1 -> x -100, šířka 400, y 0, výška 100
// view.rs
#[test] fn layout_view_of_unknown_setup()         // saved false, image None, layout == system
#[test] fn layout_view_after_cut_is_saved()       // po cut_for_setup: saved true, image Some(rozměr), names podle displejů
#[test] fn layout_view_without_stored_layout_is_unsaved() // záznam s image a layout None -> saved false, image Some
#[test] fn layout_view_keeps_custom_layout()      // po recut(Some(vlastní)) -> layout == vlastní (normalizované), system == odvozené
#[test] fn layout_view_missing_copy_has_no_image() // kopie smazaná -> image None
#[test] fn layout_view_mirrored_setup()           // zrcadlená skupina -> 1 jméno, 1 displej
```

- [ ] **Step 2: Run** `cargo test -p awp-core view:: crop::` — Expected: FAIL při překladu.

- [ ] **Step 3: Implement** podle Interfaces a pravidel.

- [ ] **Step 4: Run** `cargo test -p awp-core && cargo clippy -p awp-core --target wasm32-unknown-unknown -- -D warnings` — Expected: PASS, bez varování.

- [ ] **Step 5: Commit** `feat(core): layout view for the window (#28)`

---

### Task 5: Příkazy aplikace

**Files:**
- Modify: `crates/app/src/mac/current.rs` (aktuální `Setup` vedle pohledu)
- Modify: `crates/app/src/mac/watch.rs`, `crates/app/src/mac/mod.rs` (ukládat `Setup`)
- Create: `crates/app/src/mac/arrange.rs` (příkazy)
- Modify: `crates/app/src/mac/cut.rs` (spuštění `recut(Some(..))` přes `spawn_cut`)
- Modify: `crates/app/src/mac/mod.rs` (registrace příkazů)

**Interfaces:**
- Consumes: Task 4 `layout_view`, Task 3 `preview`, `recut`, `CutState`, `spawn_cut`
- Produces:
  - `pub struct CurrentDisplays(pub Mutex<Option<Setup>>)` (plní `refresh` a start)
  - `#[tauri::command] fn rozmisteni_sestavy(..) -> Result<LayoutView, String>`
  - `#[tauri::command] async fn nahled_obrazku(..) -> Result<tauri::ipc::Response, String>` (bajty JPEG)
  - `#[tauri::command] fn pouzit_rozmisteni(app, key: String, layout: PhysicalLayout) -> Result<(), String>`
  - `pub fn apply_check(current: Option<&Setup>, key: &str) -> Result<(), String>` (čistá, testovaná)
  - v `cut.rs`: `pub fn start_recut(app: &AppHandle, setup: Setup, layout: PhysicalLayout) -> Result<(), String>` (Err `krájení už běží`)

- [ ] **Step 1: Write the failing tests** (v `arrange.rs`, bez Tauri)

```rust
#[test] fn apply_check_accepts_current_setup()   // Some(setup), key = setup_key(&setup.id()) -> Ok
#[test] fn apply_check_rejects_other_setup()     // jiný key -> Err("sestava se mezitím změnila")
#[test] fn apply_check_without_displays()        // None -> Err("sestava se mezitím změnila")
```

- [ ] **Step 2: Run** `cargo test -p awp-trimmer arrange::` — Expected: FAIL při překladu.

- [ ] **Step 3: Implement**
  - `rozmisteni_sestavy`: z `CurrentDisplays` a `AppStore` → `layout_view`; bez sestavy chyba
    textu jako u `aktualni_sestava`.
  - `nahled_obrazku`: najde `image` záznamu aktuální sestavy, `preview(..)` a vrátí bajty
    (`tauri::ipc::Response::new(bytes)`); bez obrázku chyba `sestava nemá obrázek v knihovně`.
  - `pouzit_rozmisteni`: `apply_check`, pak `start_recut` (krájení přes `spawn_cut`
    s `recut(store, setup, Some(layout), DEFAULT_GAP_MM)` a `CutStatus::Failed`,
    `from_menu = false`); po dokončení existující `refresh` a události.

- [ ] **Step 4: Run** `cargo xtask check` — Expected: „všechny kontroly prošly“.

- [ ] **Step 5: Commit** `feat(app): commands to load, preview and apply a layout (#28)`

---

### Task 6: Okno – stůl s displeji

**Files:**
- Modify: `crates/ui/Cargo.toml` (`js-sys`, `web-sys` s funkcemi `Blob`, `BlobPropertyBag`, `Url`)
- Modify: `crates/ui/src/tauri.rs` (`rozmisteni_sestavy`, `nahled_obrazku` → Blob URL, `pouzit_rozmisteni`, `invoke` s argumenty)
- Create: `crates/ui/src/stul.rs` (komponenta stolu a stav úprav)
- Modify: `crates/ui/src/app.rs` (rozvržení A, „Podrobnosti“ s tabulkou)
- Modify: `crates/ui/style.css`

**Interfaces:**
- Consumes: Task 1 (`snap`, `overlaps`, `SNAP_MM`), Task 4 (`LayoutView`, `image_rect_mm`, `continuous_area`, `default_crop`), Task 5 příkazy
- Produces: komponenta `Stul` použitá v `App`

- [ ] **Step 1: Implement** podle spec (Návrh → Okno a Volby návrhu):
  - stav úprav (`RwSignal` v `App`, mimo `Transition`): `key`, výchozí uložené rozmístění,
    upravené rozmístění, vybraný index; zahodí se při jiném `key` nebo jiném výchozím
    uloženém rozmístění po novém načtení,
  - měřítko px/mm z obrysu displejů a obdélníku obrázku (`image_rect_mm`) s okrajem, pevné
    během tažení,
  - náhled: celý obrázek ztlumený na `image_rect_mm`, displeje jako prvky s
    `background-image` Blob URL, `background-size`/`-position` podle téhož obdélníku,
  - tažení `pointerdown`/`pointermove`/`pointerup` se `set_pointer_capture`, `snap(.., SNAP_MM)`
    bez ⌥; šipky 1 mm / Shift 10 mm bez přichytávání; stůl má `tabindex="0"`,
  - vybraný displej modře, překrývající se červeně (`overlaps`),
  - řádek pod stolem: poloha vybraného, `Podle systému`, `Použít` (pravidla aktivity ze spec),
    `Displeje se překrývají` / `Nejdřív vyberte obrázek`,
  - `<details><summary>Podrobnosti</summary>` s dnešní tabulkou.

- [ ] **Step 2: Run** `cargo xtask check` — Expected: „všechny kontroly prošly“.

- [ ] **Step 3: Ruční kontrola** `cargo xtask dist`, spustit, otevřít okno na domácí sestavě:
  displeje v proporcích, náhled, tažení, přichytávání, šipky, překryv, Použít. Opravit, co
  nesedí (opravy logiky v jádře s testem).

- [ ] **Step 4: Commit** `feat(ui): arrange displays on a desk with the image preview (#28)`

---

### Task 7: Dokumentace a ověření

**Files:**
- Modify: `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (kap. 7.8: editor podle mockupu A, odkaz na návrh #28)
- Modify: `docs/testing-sestavy.md` (sekce `## Rozestavění displejů v okně (story #28)`)

- [ ] **Step 1: Kontrolní body** (tabulka *Když … pak …*):
  1. otevřu okno → displeje ve skutečných proporcích v uloženém rozmístění, pod nimi náhled, mimo displeje ztlumený;
  2. přetáhnu iPad → posune se, poloha pod stolem se mění; u hrany notebooku se přichytí, s ⌥ ne;
  3. vyberu displej a šipkami ho posunu → 1 mm, se Shiftem 10 mm, bez přichytávání;
  4. přetáhnu iPad přes notebook → oba červeně, „Použít“ neaktivní, „Displeje se překrývají“;
  5. upravím a dám „Použít“ → „Krájím…“, pak pozadí odpovídá náhledu (obraz přes rámečky navazuje), `layout` v `state.json` je nový;
  6. „Podle systému“ → rozmístění odvozené ze systému, „Použít“ aktivní;
  7. sestava bez obrázku (nová sestava, např. s Apple TV) → šedé displeje, nejdou táhnout, „Nejdřív vyberte obrázek“;
  8. během úprav odpojím iPad → okno ukáže novou sestavu, úpravy zahozené; po připojení uložené rozmístění;
  9. iPad nad notebookem (Nastavení → Monitory) → stůl ho ukazuje nad notebookem.
- [ ] **Step 2: Kap. 7.8 spec** podle mockupu A a odkaz na návrh.
- [ ] **Step 3: Commit** `docs: arranging displays in spec and test checklist (#28)`
- [ ] **Step 4: Ověření na domácí sestavě**, výsledky do tabulky, commit
  `docs: arranging displays verified on home setup (closes #28)`.
