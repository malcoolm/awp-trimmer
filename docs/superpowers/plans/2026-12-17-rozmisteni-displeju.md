# Rozmístění displejů (základ) – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sestava si pamatuje rozmístění displejů v mm a krájí se podle něj; obrázek jde
znovu nakrájet z kopie v knihovně a aplikace ho sama znovu nakrájí po změně sousedství
nebo rozlišení (story #18).

**Architecture:** `StoredSetup` dostane volitelné `layout: Option<StoredLayout>`. Všechny
zápisy `state.json` jdou přes `Store::update` (načti–uprav–ulož pod `Mutex` uvnitř `Store`).
Krájení v `awp-core::cut` bere rozmístění z `layout_for` (uložené, nebo nově odvozené),
nová funkce `recut` krájí z kopie v knihovně a `recut_reason` rozhoduje, zda je po změně
sestavy potřeba krájet znovu. Aplikace to vyhodnotí při startu a v `refresh` a případně
spustí `recut` stejnou cestou jako krájení z okna.

**Tech Stack:** Rust (edice 2024), `serde`, `image`, Tauri 2, Leptos 0.8 (beze změn UI).

**Spec:** `docs/superpowers/specs/2026-12-17-rozmisteni-displeju-design.md` (podklad
`2026-12-11-awp-trimmer-design.md` kap. 7.3, 7.7, 7.8). Story:
https://github.com/malcoolm/awp-trimmer/issues/18

## Global Constraints

- `unsafe` jen v `crates/awp-macos`; tento plán žádný `unsafe` nepotřebuje. Clippy
  `-D warnings` (`unwrap_used` mimo testy zakázané); `cargo xtask check` končí „všechny
  kontroly prošly“.
- `awp-core` se sestaví a testuje na Linuxu i Windows (žádné macOS API).
- Texty, komentáře, dokumentace česky; commity anglicky s `(#18)`, poslední story
  `(closes #18)` až po ověření na sestavě; práce na `main`; commit končí prázdným řádkem
  a `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- `state.json` zůstává **verze 1**; `layout` je nepovinné
  (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
- Výchozí mezera pro odvození rozmístění: **15 mm** (`DEFAULT_GAP_MM`).
- Vše, nebo nic: selhání krájení nezmění `state.json` a smaže zapsané řezy.
- Přesný text chyby bez kopie v knihovně:
  `sestava nemá obrázek v knihovně, vyberte obrázek znovu`.
- Přesný text chyby neplatného rozmístění: `rozmístění neodpovídá sestavě`.

## Review Focus

1. **Aktualizace z 0.4:** `state.json` bez `layout` se načte, pozadí se nastaví a při startu
   se nic nepřekrajuje, pokud řezy sedí rozlišením (Task 1 `state_without_layout_loads`,
   Task 3 `no_stored_layout_and_sizes_fit_is_none`).
2. **Ručně smazaná kopie v knihovně:** `recut` vrátí čitelnou chybu a `state.json` ani řezy
   se nezmění (Task 2 `recut_missing_library_copy_writes_nothing`).
3. **Zrcadlené displeje:** rozmístění obsahuje i zrcadlící displej; `recut` s uloženým
   rozmístěním zrcadlené sestavy projde (Task 2 `recut_mirrored_setup`).
4. **Panika uvnitř `update`:** otrávený zámek nesmí zablokovat další zápisy
   (Task 1 `update_after_panic_still_works`).
5. **Opakovaný `refresh` během automatického krájení:** druhé krájení se nespustí a nevznikne
   smyčka (`CutState::try_begin`; ověření na sestavě v Task 5, bod „přerovnání“).

---

### Task 1: Úložiště – rozmístění u sestavy a `Store::update`

**Files:**
- Modify: `crates/awp-core/src/store.rs` (`StoredSetup`, `Store`, testy)
- Modify: `crates/awp-core/src/cut.rs:139-145` (zápis přes `update`, ať se po zúžení `save` sestaví)
- Modify: `crates/app/src/mac/sync.rs:242` (test: `save` → `update`)

**Interfaces:**
- Produces:
  - `StoredSetup { id, slices, image, layout: Option<StoredLayout> }` (`StoredLayout` z `crate::layout`)
  - `Store::update<R>(&self, f: impl FnOnce(&mut State) -> R) -> Result<R, StoreError>`
  - `Store::save` přestane být veřejné (`fn save`, jen uvnitř `store.rs`)

- [ ] **Step 1: Write the failing tests** (v `store.rs`, modul `tests`)

```rust
#[test]
fn state_without_layout_loads() {
    // JSON ve tvaru verze 0.4: sestava s řezy a obrázkem, bez "layout".
    let json = r#"{"version":1,"setups":[{"id":[],"slices":[],"image":"library/a.png"}]}"#;
    // zapsat do <tmp>/state.json, store.load() -> setups[0].layout == None
}

#[test]
fn none_layout_is_not_serialized() {
    // update(|s| s.record(stored(1)))  ->  obsah state.json neobsahuje "layout"
}

#[test]
fn layout_is_stored_and_loaded() {
    // stored(1) s layout = Some(StoredLayout{ adjacency: adjacencies(&setup),
    //   layout: derive_layout(&setup, 15.0, &BTreeMap::new()) })  (setup = fixtures::verified_setup())
    // update(record) -> load() == stejný StoredSetup
}

#[test]
fn update_concurrent_writers_keep_all() {
    // Arc<Store>; 2 vlákna × 25 iterací; vlákno t v iteraci i: update(|s| s.record(stored(t*100+i)))
    // s různým id (SetupId s jedním členem, ordinal = t*100+i).
    // Po join: load().setups.len() == 50
}

#[test]
fn update_returns_closure_result() {
    // assert_eq!(store.update(|s| s.setups.len()).unwrap(), 0)
}

#[test]
fn update_on_corrupt_state_does_not_call_closure() {
    // state.json = "{" ; update(|_| panic!("nemá se volat")) -> Err(StoreError::Parse(_)); soubor beze změny
}

#[test]
fn update_after_panic_still_works() {
    // catch_unwind(AssertUnwindSafe(|| store.update(|_| panic!("x")))) je Err;
    // pak store.update(|s| s.record(stored(1))).is_ok() a load().setups.len() == 1
}
```

Stávající testy, které volají `store.save`, nech beze změny (jsou ve stejném modulu).
Pomocná `stored(n)` dostane `layout: None`; pro test souběhu přidej pomocnou funkci
s vlastním `SetupId`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core store::`
Expected: FAIL při překladu (`layout` ani `update` neexistují).

- [ ] **Step 3: Implement**

- `StoredSetup.layout: Option<StoredLayout>` se serde atributy z Global Constraints; doplnit
  `layout: None` všude, kde se `StoredSetup` vytváří (`cut.rs`, `sync.rs` testy, `store.rs` testy).
- `Store { root, lock: Mutex<()> }`; `Store::new` beze změny signatury.
- `update`: zamknout (`lock().unwrap_or_else(PoisonError::into_inner)`), `load()?`,
  `let r = f(&mut state)`, `save(&state)?`, `Ok(r)`.
- `save` → soukromé. V `cut.rs` nahradit `load` na konci + `record` + `save` voláním
  `store.update(|s| s.record(...))` (úvodní `load` v `cut_at` zůstává kvůli brzkému selhání
  na nečitelném stavu). V `sync.rs` test nahradit `save` za `update`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo test -p app`
Expected: PASS (včetně stávajících testů `cut::` a `sync::`).

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/store.rs crates/awp-core/src/cut.rs crates/app/src/mac/sync.rs
git commit -m "feat(core): setup stores its layout, single writer for state (#18)"
```

---

### Task 2: Krájení podle uloženého rozmístění a `recut`

**Files:**
- Modify: `crates/awp-core/src/cut.rs`
- Modify: `crates/awp-macos/examples/awp-probe.rs:39-44` (jen nápověda `--mezera`)

**Interfaces:**
- Consumes: Task 1 (`StoredSetup.layout`, `Store::update`), `layout::{layout_for, StoredLayout, PhysicalLayout}`, `adjacency::adjacencies`
- Produces:
  - `cut_for_setup(store: &Store, setup: &Setup, image: &Path, default_gap_mm: f64) -> Result<CutResult, CutError>` (signatura beze změny; `default_gap_mm` jen pro odvození)
  - `recut(store: &Store, setup: &Setup, layout: Option<PhysicalLayout>, default_gap_mm: f64) -> Result<CutResult, CutError>`
  - `CutError::NoImage` (`#[error("sestava nemá obrázek v knihovně, vyberte obrázek znovu")]`)
  - `CutError::InvalidLayout` (`#[error("rozmístění neodpovídá sestavě")]`)

- [ ] **Step 1: Write the failing tests** (v `cut.rs`, modul `tests`)

```rust
#[test]
fn cut_stores_layout() {
    // cut_for_setup(two_dells, 15.0) -> záznam má layout == Some(StoredLayout{
    //   adjacency: adjacencies(&setup), layout: derive_layout(&setup, 15.0, &{}) })
}

#[test]
fn recut_with_layout_records_it_and_uses_library_copy() {
    // cut_for_setup s obrázkem img; smazat img (originál);
    // vlastní = odvozené rozmístění s pravým Dellem posunutým o +40 mm v x;
    // recut(Some(vlastní)) -> Ok; záznam.layout.layout == vlastní; adjacency == adjacencies(&setup);
    // řezy nového běhu existují (pngs_in obsahuje "<run>-0.png" a "<run>-1.png")
}

#[test]
fn cut_reuses_stored_layout() {
    // po recut(Some(vlastní)) zavolat cut_for_setup s novým obrázkem ->
    // záznam.layout.layout == vlastní (ne nově odvozené)
}

#[test]
fn cut_rederives_after_adjacency_change() {
    // uložit záznam s layout, jehož adjacency je prázdná množina (simuluje jiné sousedství);
    // cut_for_setup -> záznam.layout.adjacency == adjacencies(&setup)
    //   a layout == derive_layout(&setup, 15.0, &{})
}

#[test]
fn recut_without_library_copy_is_no_image() {
    // záznam s image: None -> recut(None) == Err(CutError::NoImage); state.json beze změny;
    // neznámá sestava (prázdný stav) -> Err(CutError::NoImage)
}

#[test]
fn recut_missing_library_copy_writes_nothing() {
    // cut_for_setup; smazat soubor kopie (store.absolute(záznam.image)); recut(None) ->
    // Err(CutError::Image(SliceError::Read(_))); state.json i soubory v rendered/ beze změny
}

#[test]
fn recut_invalid_layout_writes_nothing() {
    // a) rozmístění s jedním displejem pro dvoučlennou sestavu, b) šířka 0, c) výška NaN
    // -> Err(CutError::InvalidLayout); state.json beze změny, žádné nové řezy
}

#[test]
fn recut_mirrored_setup() {
    // sestava se zrcadlenou skupinou (vzor jako store::tests::mirrored_group_uses_root):
    // cut_for_setup, pak recut(None) -> Ok a záznam má jeden řez na zrcadlenou skupinu
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core cut::`
Expected: FAIL při překladu (`recut`, `CutError::NoImage`, `CutError::InvalidLayout` neexistují).

- [ ] **Step 3: Implement**

- Společná vnitřní funkce, např. `cut_bytes(store, setup, bytes: &[u8], layout: Option<PhysicalLayout>, default_gap_mm, image: Option<String>, run)`:
  rozmístění = zadané (ověřené), jinak `layout_for(setup, stored.layout.as_ref(), default_gap_mm, &BTreeMap::new()).0.layout`;
  záznam se zapíše přes `update` s `layout: Some(StoredLayout { adjacency: adjacencies(setup), layout })`.
- `cut_for_setup`: přečte soubor, importuje do knihovny (jako dnes) a zavolá společnou funkci.
- `recut`: `load()?`, najde záznam; chybí-li záznam nebo `image` → `NoImage`; přečte
  `store.absolute(&image)` (chyba → `SliceError::Read`); knihovnu znovu neimportuje
  (cesta `image` se přenese do záznamu).
- Ověření zadaného rozmístění: stejný počet a stejní členové ve stejném pořadí jako
  `setup.displays`; `width`, `height` konečné a > 0; `x`, `y` konečné. Jinak `InvalidLayout`,
  dřív než se cokoli zapíše.
- `awp-probe`: nápověda u `Slice::mezera` → „Mezera mezi sousedy v mm pro nově odvozené
  rozmístění (uložené rozmístění sestavy má přednost), výchozí 15.“

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo build -p awp-macos --examples`
Expected: PASS, příklad se sestaví.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/cut.rs crates/awp-macos/examples/awp-probe.rs
git commit -m "feat(core): cut by stored layout, recut from library copy (#18)"
```

---

### Task 3: Rozhodnutí o znovunakrájení (`recut_reason`)

**Files:**
- Modify: `crates/awp-core/src/cut.rs`

**Interfaces:**
- Consumes: Task 1, Task 2; `Store::assignments`, `layout_for`, `LayoutOutcome`
- Produces:
  - `pub enum RecutReason { Layout, Resolution }` (`Debug, Clone, Copy, PartialEq, Eq`)
  - `pub fn recut_reason(store: &Store, setup: &Setup) -> Result<Option<RecutReason>, StoreError>`

Pravidla (spec, „Automatické znovunakrájení“), v tomto pořadí:
1. záznam sestavy chybí nebo nemá `image` → `None`,
2. záznam má `layout` a `layout_for(...)` vrátí jiné než `Reused` → `Some(Layout)`,
3. `store.assignments(setup, záznam)` vrátí `Err(StoreError::SizeMismatch { .. })` → `Some(Resolution)`,
4. jinak `None` (i jiné chyby přiřazení: ty hlásí `sync`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn unknown_setup_is_none()                       // prázdný stav -> Ok(None)
#[test] fn without_image_is_none()                       // záznam bez image, řezy nesedí -> Ok(None)
#[test] fn fresh_cut_is_none()                           // hned po cut_for_setup -> Ok(None)
#[test] fn changed_adjacency_is_layout()                 // uložená adjacency = prázdná množina -> Ok(Some(Layout))
#[test] fn changed_resolution_is_resolution()            // po cut_for_setup změnit pixel_size jednoho displeje
                                                         // v setupu (stejné id) -> Ok(Some(Resolution))
#[test] fn no_stored_layout_and_sizes_fit_is_none()      // záznam z 0.4 (layout None), řezy sedí -> Ok(None)
#[test] fn no_stored_layout_and_size_mismatch_is_resolution() // layout None, řez nesedí -> Ok(Some(Resolution))
#[test] fn corrupt_state_is_error()                      // state.json = "{" -> Err(StoreError::Parse(_))
```

Změna rozlišení v testu: displej sestavy se stejnou identitou a polohou, jen jiný
`pixel_size` (např. 1920×1080 → 2560×1440 při stejné velikosti v mm), aby `layout_for`
vrátil `Reused`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core cut::`
Expected: FAIL při překladu (`recut_reason` neexistuje).

- [ ] **Step 3: Implement `recut_reason` v `cut.rs`** podle pravidel výše (`layout_for` s `DEFAULT_GAP_MM`, rozhoduje jen výsledek `LayoutOutcome`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/cut.rs
git commit -m "feat(core): decide when a setup needs recutting (#18)"
```

---

### Task 4: Aplikace – automatické znovunakrájení při startu a po změně sestavy

**Files:**
- Modify: `crates/app/src/mac/sync.rs` (`Synced` nese sestavu)
- Modify: `crates/app/src/mac/cut.rs` (`recut_if_needed`, sdílené spuštění krájení)
- Modify: `crates/app/src/mac/watch.rs` (`refresh`)
- Modify: `crates/app/src/mac/mod.rs` (start)

**Interfaces:**
- Consumes: Task 2 (`recut`), Task 3 (`recut_reason`, `RecutReason`)
- Produces:
  - `Synced { view, failure, setup: Option<Setup> }` (`None`, když displeje nejde přečíst)
  - `pub fn recut_if_needed(app: &AppHandle, setup: &Setup)` v `mac/cut.rs`

- [ ] **Step 1: Write the failing test** (v `mac/cut.rs`, modul `tests`; čistá funkce bez Tauri)

```rust
#[test]
fn recut_log_line_names_reason() {
    assert_eq!(
        recut_line("DELL", RecutReason::Layout),
        "sestava DELL: změnilo se sousedství displejů, obrázek se znovu nakrájí"
    );
    assert_eq!(
        recut_line("DELL", RecutReason::Resolution),
        "sestava DELL: změnilo se rozlišení, obrázek se znovu nakrájí"
    );
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p app recut_log_line`
Expected: FAIL při překladu.

- [ ] **Step 3: Implement**

- `fn recut_line(setup_name: &str, reason: RecutReason) -> String` s texty z testu.
- `sync` vyplní `Synced.setup` přečtenou sestavou.
- `spawn_cut` zobecnit tak, aby vlákno spouštělo předanou úlohu
  (`impl FnOnce(&Store) -> Result<CutResult, CutError> + Send + 'static`); krájení z okna
  předá `cut_for_setup(.., &path, DEFAULT_GAP_MM)`, znovunakrájení
  `recut(.., None, DEFAULT_GAP_MM)`. Zachytávání paniky a `complete` zůstávají společné.
- `recut_if_needed`: bez úložiště nic; `recut_reason` → `Ok(None)` nic, `Err(e)` jen
  `eprintln!`; `Some(reason)`: když `CutState::try_begin()` vrátí `false`, `eprintln!`
  („krájení už běží, znovunakrájení se přeskočí“) a konec; jinak vypsat `recut_line`,
  `changed(app)` a spustit úlohu s `from_menu = false` (okno se samo neotevře).
- `refresh` (watch.rs): po uložení pohledu zavolat `recut_if_needed(app, &setup)`, pokud
  `synced.setup` je `Some`. `complete` volá `refresh` ještě ve stavu `Busy`, takže se tím
  znovunakrájení samo nespustí znovu.
- Start (`mod.rs`): `sync` vrací sestavu; po `app.manage(tray)` zavolat
  `cut::recut_if_needed(app.handle(), &setup)`.

- [ ] **Step 4: Run tests and checks**

Run: `cargo xtask check`
Expected: „všechny kontroly prošly“.

- [ ] **Step 5: Commit**

```bash
git add crates/app/src/mac/
git commit -m "feat(app): recut automatically after layout or resolution change (#18)"
```

---

### Task 5: Dokumentace a ověření na sestavě

**Files:**
- Modify: `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (kap. 7.3, 7.7, 7.8)
- Modify: `docs/testing-sestavy.md` (nová sekce za „Krájení v aplikaci (story #17)“)

- [ ] **Step 1: Hlavní spec**

- 7.3: rozmístění svítících ploch v mm uložené u sestavy; zadání třemi způsoby (B tažení,
  C zkušební obrazec, A přesná čísla; rozhodnutí uživatele 2026-12-17); rámečky u monitoru
  jako zdroj výchozího rozmístění; po změně sousedství nové odvození a znovunakrájení, po
  změně rozlišení znovunakrájení se stejným rozmístěním; odkaz na
  `2026-12-17-rozmisteni-displeju-design.md`.
- 7.7: `state.json` má u sestavy rozmístění; všechny zápisy přes jeden zapisovatel.
- 7.8: v náčrtu okna místo „Mezery: 12 mm“ odkaz na editor rozmístění (#28), doladění (#30)
  a přesná čísla (#29).

- [ ] **Step 2: Kontrolní body** – sekce `## Rozmístění displejů (story #18)` se seznamem:

1. Aktualizace z 0.4.0: po spuštění nové verze má každá známá sestava pozadí, v logu není
   znovunakrájení a `state.json` je načtený.
2. Po prvním krájení v 0.5.0 má záznam sestavy v `state.json` pole `layout`.
3. Změna rozlišení (Nastavení → Monitory, jiné rozlišení u Dellu): po ustálení log
   „změnilo se rozlišení, obrázek se znovu nakrájí“, pozadí sedí bez problému v okně;
   `layout` v `state.json` beze změny.
4. Přerovnání (notebook z pod Dellů vedle Dellů) při běžící aplikaci: log „změnilo se
   sousedství“, nové pozadí; po vrácení zpět totéž. Během krájení okno ukazuje „Krájím…“
   a krájení proběhne jen jednou.
5. Totéž přerovnání při ukončené aplikaci: po spuštění se obrázek znovu nakrájí.
6. Přepnutí na sestavu jen s notebookem a zpět: každá sestava má své pozadí a `layout`.
7. Smazání původního souboru obrázku: body 3 a 4 fungují dál (kopie v knihovně).

- [ ] **Step 3: Commit dokumentace**

```bash
git add docs/
git commit -m "docs: display arrangement in spec and test checklist (#18)"
```

- [ ] **Step 4: Ověření na sestavě 2× 24" + notebook** podle sekce z kroku 2 (`cargo xtask dev`
  nebo sestavená aplikace); výsledky zapsat do sekce s datem a commitnout
  `docs: display arrangement verified on real setup (closes #18)`. Kritérium „změna
  rozmístění se projeví“ z UI ověří #28; v issue #18 to uvést v komentáři.
