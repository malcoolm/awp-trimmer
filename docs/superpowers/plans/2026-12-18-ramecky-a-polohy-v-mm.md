# Rámečky monitorů a polohy displejů v mm – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** U monitoru jde v okně zadat rámečky v mm, výchozí rozmístění s nimi počítá, a
u displeje jde zadat přesnou polohu v mm vůči vztažnému displeji (story #29).

**Architecture:** Rámečky jsou nový modul `awp-core/src/bezel.rs` (typy, převod podle
otočení, rámečky členů sestavy, zápis) a pole `State::monitors`. `derive_layout`/`layout_for`
dostanou rámečky členů a mezeru počítají pro každou dvojici zvlášť; jádro si rámečky čte ze
stavu samo, takže aplikace a `awp-probe` dál předávají jen výchozí mezeru. Vztažný displej
a kontrola zadaných čísel jsou v `arrange.rs`. Aplikace přidá příkaz `ulozit_ramecky`;
tabulka „Podrobnosti“ se přesune do komponenty stolu a dostane číselná políčka.

**Tech Stack:** Rust 2024, serde, thiserror, Tauri 2, Leptos 0.8 CSR, `web-sys`.

**Spec:** `docs/superpowers/specs/2026-12-18-ramecky-a-polohy-v-mm-design.md` (navazuje na
`2026-12-17-rozmisteni-displeju-design.md` a `2026-12-17-rozestaveni-v-okne-design.md`).
Story: https://github.com/malcoolm/awp-trimmer/issues/29

## Global Constraints

- `unsafe` jen v `crates/awp-macos`; tento plán žádný nepotřebuje. Clippy `-D warnings`
  (i pro `wasm32`), `cargo xtask check` končí „všechny kontroly prošly“.
- `awp-core` bez macOS API, testuje se na všech OS. UI a aplikace se ověřují na sestavě.
- Česky texty, komentáře, dokumentace; commity anglicky s `(#29)`, `(closes #29)` až po
  ověření na sestavě; práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Formátovat jen dotčené soubory (`rustfmt --edition 2024 <soubory>`), ne `cargo fmt --all`.
- Hodnoty ze spec: nezadaný rámeček = `DEFAULT_GAP_MM / 2` (7,5 mm); rámeček 0–1000 mm;
  poloha nejvýš 10 000 mm v absolutní hodnotě; desetinná čárka i tečka; `state.json` verze
  zůstává 1.
- Přesné texty: `Rámeček musí být číslo od 0 do 1000 mm`, `Poloha musí být číslo v mm`,
  `Poloha musí být nejvýš 10 000 mm od vztažného displeje`, nápověda prázdného rámečku
  `7,5`, záhlaví `x (mm)`, `y (mm)`, `Rámeček vlevo`, `vpravo`, `nahoře`, `dole`
  (všechna v mm), chyba příkazu `sestava se mezitím změnila`.

## Review Focus

1. **Otočený monitor:** rámečky zadané na výšku se uloží v orientaci panelu a v sestavě na
   šířku vyjdou na správných stranách (Task 1 test `bezels_round_trip_through_rotation`;
   směr otočení macOS ověřit na sestavě s Dellem na výšku, bod v checklistu).
2. **Jen část rámečků zadaná:** nezadané strany berou 7,5 mm, zadané se použijí (Task 2
   `one_entered_side_uses_default_for_other`).
3. **Stav z 0.4/0.5 bez `monitors`:** načte se a bez rámečků se zapíše beze změny tvaru
   (Task 1 `state_without_monitors_loads_and_omits_field`).
4. **Vztažný displej není nejlevější:** polohy ostatních jsou záporné a zadání nepohne
   ostatními (Task 3 `positions_relative_to_reference_may_be_negative`,
   `set_position_keeps_others`).
5. **Smazání hodnoty rámečku:** prázdné políčko vrátí stranu na nezadanou a monitor bez
   zadaných stran zmizí ze stavu (Task 1 `clearing_all_sides_removes_monitor`, Task 3
   `empty_bezel_text_is_unset`).

---

### Task 1: Rámečky v jádru a ve stavu

**Files:**
- Create: `crates/awp-core/src/bezel.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod bezel;`), `crates/awp-core/src/store.rs`
  (`State`)

**Interfaces:**
- Produces:
  ```rust
  // bezel.rs
  #[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
  pub struct SideBezels { pub left: Option<f64>, pub right: Option<f64>,
                          pub top: Option<f64>, pub bottom: Option<f64> } // mm
  impl SideBezels {
      pub fn standing(self, rotation: Rotation) -> SideBezels; // z orientace panelu (R0) do zobrazené
      pub fn panel(self, rotation: Rotation) -> SideBezels;    // opačný převod
      pub fn side(&self, side: Side) -> Option<f64>;           // Side z adjacency.rs
      pub fn is_empty(&self) -> bool;
  }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  pub struct StoredMonitor { pub identity: DisplayIdentity, pub bezels: SideBezels } // orientace panelu
  pub type MemberBezels = BTreeMap<SetupMember, SideBezels>; // zobrazená orientace
  pub fn member_bezels(monitors: &[StoredMonitor], setup: &Setup) -> MemberBezels;
  pub fn set_member_bezels(monitors: &mut Vec<StoredMonitor>, member: &SetupMember, standing: SideBezels);
  // store.rs
  pub struct State { pub version: u32, pub setups: Vec<StoredSetup>,
      #[serde(default, skip_serializing_if = "Vec::is_empty")] pub monitors: Vec<StoredMonitor> }
  ```

Otočení: `R90` = panel otočený o 90° po směru hodinových ručiček, tedy zobrazená
`top` = panelová `left`, `right` = `top`, `bottom` = `right`, `left` = `bottom`; `R180`
prohodí protilehlé, `R270` opačně než `R90`. `member_bezels`: pro každého člena první
identita skupiny (`member.identities` v pořadí), která má záznam, převedená `standing`
s otočením té identity; člen bez záznamu má `SideBezels::default()`. `set_member_bezels`
zapíše všem identitám člena (`panel` s otočením každé identity), záznam bez zadaných stran
odstraní.

- [ ] **Step 1: Write the failing tests** (v `bezel.rs`, fixtures z `crate::fixtures`)

```rust
#[test] fn r0_keeps_sides()  // standing(R0) == vstup
#[test] fn r90_moves_left_to_top() {
    let b = SideBezels { left: Some(1.0), right: Some(2.0), top: Some(3.0), bottom: Some(4.0) };
    assert_eq!(b.standing(Rotation::R90),
        SideBezels { top: Some(1.0), right: Some(3.0), bottom: Some(2.0), left: Some(4.0) });
}
#[test] fn bezels_round_trip_through_rotation() // pro R0..R270: b.standing(r).panel(r) == b
#[test] fn member_without_record_has_no_bezels() // member_bezels(&[], &verified_setup()) má default u všech členů
#[test] fn set_then_read_in_other_rotation() // set_member_bezels pro Dell R90, member_bezels v sestavě s tím Dellem R0 vrátí panelové strany
#[test] fn mirrored_group_writes_all_identities() // člen se 2 identitami → 2 záznamy
#[test] fn clearing_all_sides_removes_monitor() // set default → monitors prázdné
#[test] fn state_without_monitors_loads_and_omits_field() // serde_json::from_str stavu bez "monitors" → prázdné; to_string bez rámečků neobsahuje "monitors"
```

- [ ] **Step 2: Run** `cargo test -p awp-core bezel` → FAIL (modul neexistuje)
- [ ] **Step 3: Implement** `bezel.rs` a pole `State::monitors` (+ `Default`) podle Interfaces.
- [ ] **Step 4: Run** `cargo test -p awp-core` → PASS (všechny dosavadní testy dál prochází)
- [ ] **Step 5: Commit** `feat(core): monitor bezels stored per monitor (#29)`

### Task 2: Odvození rozmístění s rámečky

**Files:**
- Modify: `crates/awp-core/src/layout.rs` (`derive_layout`, `layout_for`, `place`,
  `place_detached`, `Contact`), `crates/awp-core/src/cut.rs` (`cut_with`, `recut_reason`,
  `validate_layout` beze změny), `crates/awp-core/src/view.rs` (`layout_view`),
  `crates/awp-macos/examples/awp-probe.rs` (jen nová signatura)

**Interfaces:**
- Consumes: `MemberBezels`, `SideBezels::side`, `member_bezels`, `State::monitors` (Task 1).
- Produces:
  ```rust
  pub fn derive_layout(setup: &Setup, default_gap_mm: f64, bezels: &MemberBezels,
                       diagonals: &BTreeMap<SetupMember, f64>) -> PhysicalLayout;
  pub fn layout_for(setup: &Setup, stored: Option<&StoredLayout>, default_gap_mm: f64,
                    bezels: &MemberBezels, diagonals: &BTreeMap<SetupMember, f64>)
                    -> (StoredLayout, LayoutOutcome);
  ```

Mezera mezi rodičem `p` a dítětem `c`, které leží na straně `s` rodiče:
`p.side(s).unwrap_or(half) + c.side(s.opposite()).unwrap_or(half)`, kde `half` je platná
výchozí mezera / 2 (neplatná výchozí mezera = 0 jako dnes; zadaný rámeček mimo 0–1000 nebo
nekonečný se bere jako nezadaný). `Contact` dostane `gap: f64` pro svou dvojici;
`place_detached` u „vedle“ na ose počítá mezeru pro nejbližší umístěný displej a stranu,
na které dítě leží; záložní umístění „vpravo od všech“ dál výchozí mezeru. `cut_with`,
`recut_reason` a `layout_view` (`layout` i `system`) berou `member_bezels(&state.monitors,
setup)`; parametry `default_gap_mm` ve veřejném API (`cut_for_setup`, `recut`) zůstávají.

- [ ] **Step 1: Write the failing tests** (v `layout.rs`, sestava dvou Dellů vedle sebe a
  notebook pod nimi z fixtures)

```rust
#[test] fn no_bezels_match_uniform_gap() // stávající testy (např. gap_separates_neighbours: mezera 10 → pravý Dell x = 541.493) dál prochází s prázdnými rámečky; navíc Dell right=5, pravý left=5 s výchozí 15 → stejné x jako mezera 10
#[test] fn gap_is_sum_of_adjacent_bezels() // levý Dell right=4, pravý Dell left=6 → x pravého = šířka levého + 10
#[test] fn one_entered_side_uses_default_for_other() // jen levý Dell right=4 → mezera 4 + 7,5
#[test] fn vertical_gap_uses_top_and_bottom() // Dell bottom=20, notebook top=5 → notebook y = výška Dellu + 25
#[test] fn stored_layout_ignores_new_bezels() // layout_for se Some(stored) a sedícím sousedstvím vrátí Reused a stejné rozmístění i s rámečky
```
a v `view.rs`: `layout_view_system_uses_bezels` (stav s `monitors` → `system` má mezeru
z rámečků) a v `cut.rs`: `cut_uses_bezels_from_state` (bez uloženého rozmístění se krájí
a ukládá s mezerou z rámečků).

- [ ] **Step 2: Run** `cargo test -p awp-core` → nové testy FAIL (nepřeloží se / špatná mezera)
- [ ] **Step 3: Implement** podle Interfaces; upravit volání v testech (`&BTreeMap::new()`).
- [ ] **Step 4: Run** `cargo test -p awp-core` a `cargo clippy --workspace -- -D warnings` → PASS
- [ ] **Step 5: Commit** `feat(core): derived layout spaces neighbours by their bezels (#29)`

### Task 3: Vztažný displej, zadaná čísla a pohled pro okno

**Files:**
- Modify: `crates/awp-core/src/arrange.rs`, `crates/awp-core/src/view.rs` (`LayoutView`,
  `layout_view`)

**Interfaces:**
- Consumes: `member_bezels`, `SideBezels` (Task 1).
- Produces:
  ```rust
  // arrange.rs
  pub const MAX_BEZEL_MM: f64 = 1000.0;
  pub const MAX_POSITION_MM: f64 = 10_000.0;
  pub fn reference_index(layout: &PhysicalLayout) -> Option<usize>; // největší plocha, při shodě nejnižší index
  pub fn position_from_reference(layout: &PhysicalLayout, index: usize) -> Option<(f64, f64)>;
  pub fn set_position_from_reference(layout: &mut PhysicalLayout, index: usize, x: f64, y: f64);
  #[derive(Debug, Clone, PartialEq, thiserror::Error)]
  pub enum InputError {
      #[error("Rámeček musí být číslo od 0 do 1000 mm")] Bezel,
      #[error("Poloha musí být číslo v mm")] Position,
      #[error("Poloha musí být nejvýš 10 000 mm od vztažného displeje")] PositionRange,
  }
  pub fn parse_bezel(text: &str) -> Result<Option<f64>, InputError>; // "" (po trim) → None
  pub fn parse_position(text: &str) -> Result<f64, InputError>;
  pub fn validate_bezels(b: &SideBezels) -> Result<(), InputError>;
  // view.rs – LayoutView dostane:
  pub bezels: Vec<SideBezels>, // zobrazená orientace, v pořadí layout.displays
  pub reference: Option<usize>, // reference_index(&layout)
  ```

- [ ] **Step 1: Write the failing tests** (v `arrange.rs`)

```rust
#[test] fn reference_is_largest_display() // [100×50, 300×200, 300×200] → Some(1)
#[test] fn positions_relative_to_reference_may_be_negative() // ref na x=200, druhý na x=0 → (-200, …)
#[test] fn set_position_keeps_others() // set_position_from_reference(i=0, -50, 10) změní jen displej 0; ostatní rect beze změny
#[test] fn parse_accepts_comma_and_dot() // parse_bezel("7,5") == Ok(Some(7.5)), parse_bezel(" 7.5 ") == Ok(Some(7.5))
#[test] fn empty_bezel_text_is_unset() // parse_bezel("  ") == Ok(None)
#[test] fn bezel_out_of_range_or_text_is_rejected() // "-1", "1000,1", "abc", "NaN", "inf" → Err(InputError::Bezel); "1000" → Ok
#[test] fn position_errors() // "abc" → Position; "10000,5" a "-10001" → PositionRange; "-10000" → Ok
#[test] fn input_error_texts() // to_string() přesně podle Global Constraints
```
a v `view.rs`: `layout_view_reports_bezels_and_reference` (stav s rámečky Dellu R90 →
`bezels` v zobrazené orientaci; `reference` = index největšího displeje).

- [ ] **Step 2: Run** `cargo test -p awp-core` → FAIL
- [ ] **Step 3: Implement** podle Interfaces (`parse_*`: `trim`, `,`→`.`, `f64::from_str`,
  odmítnout nekonečné a NaN).
- [ ] **Step 4: Run** `cargo test -p awp-core` → PASS
- [ ] **Step 5: Commit** `feat(core): positions from the reference display and input checks (#29)`

### Task 4: Příkaz aplikace pro uložení rámečků

**Files:**
- Modify: `crates/app/src/mac/arrange.rs`, `crates/app/src/mac/mod.rs` (registrace),
  `crates/ui/src/tauri.rs`

**Interfaces:**
- Consumes: `set_member_bezels`, `validate_bezels`, `apply_check`, `Store::update`.
- Produces:
  ```rust
  // app
  #[tauri::command]
  pub fn ulozit_ramecky(app: AppHandle, key: String, index: usize, bezels: SideBezels) -> Result<(), String>;
  pub fn save_bezels(state: &mut State, setup: &Setup, index: usize, bezels: SideBezels) -> Result<(), String>; // testovatelná část
  // ui
  pub async fn ulozit_ramecky(key: &str, index: usize, bezels: &SideBezels) -> Result<(), String>;
  ```

`ulozit_ramecky`: `current_displays()`, `apply_check`, `validate_bezels` (text chyby
`InputError`), pak `store.update(|s| save_bezels(s, &setup, index, bezels))`. `save_bezels`
vrátí chybu pro index mimo sestavu. Nekrájí, nevysílá událost (okno si rozmístění znovu
načte samo).

- [ ] **Step 1: Write the failing tests** (v `arrange.rs` aplikace, vzor stávajících testů)
  `save_bezels_writes_monitor` (zápis pro index 0 → `state.monitors` má identitu Dellu)
  a `save_bezels_rejects_bad_index`.
- [ ] **Step 2: Run** `cargo test -p awp-trimmer` → FAIL
- [ ] **Step 3: Implement** příkaz, registraci v `mod.rs` vedle `pouzit_rozmisteni` a most v `ui/src/tauri.rs` (vzor `pouzit_rozmisteni`, argumenty `{ key, index, bezels }`).
- [ ] **Step 4: Run** `cargo xtask check` → „všechny kontroly prošly“
- [ ] **Step 5: Commit** `feat(app): command to save monitor bezels (#29)`

### Task 5: Tabulka s polohami a rámečky v okně

**Files:**
- Modify: `crates/ui/src/app.rs` (tabulka „Podrobnosti“ se přesune do stolu; `Sestava`
  předá `sestava.displays` do `Stul`), `crates/ui/src/stul.rs`, `crates/ui/style.css`

**Interfaces:**
- Consumes: `LayoutView::{bezels, reference}`, `position_from_reference`,
  `set_position_from_reference`, `parse_bezel`, `parse_position`, `tauri::ulozit_ramecky`,
  `desk_view_after_move` (stávající `prepocitat`).

Chování (spec, kap. Okno):
- `Stul` dostane `displeje: Vec<DisplayView>` (stejné pořadí jako `layout.displays`, obojí
  z `setup.displays`) a vykreslí `<details><summary>Podrobnosti</summary>` s dosavadními
  sloupci a novými `x (mm)`, `y (mm)`, `Rámeček vlevo`, `vpravo`, `nahoře`, `dole`.
- x, y: hodnota `position_from_reference` z aktuální úpravy, jedno desetinné místo
  s čárkou. Událost `change` (Enter i opuštění) → `parse_position`; při chybě hláška pod
  tabulkou a políčko zpět na hodnotu z úpravy; jinak `set_position_from_reference` v úpravě,
  výběr displeje, `prepocitat()`. Políčka vztažného displeje `disabled`; ostatní `disabled`
  za stejných podmínek jako tažení (`lze_upravit`).
- Rámečky: hodnota z `view.bezels[i]`, prázdná s `placeholder="7,5"`. `change` →
  `parse_bezel`; při chybě hláška a návrat; jinak `tauri::ulozit_ramecky` s upravenou
  stranou a po úspěchu `rozmisteni.refetch()` (resource předat do `Stul` nebo callbackem
  z `App`). Chyba příkazu → hláška pod tabulkou. Aktivní i bez obrázku, neaktivní při
  krájení.
- Popisek pod stolem `{jméno}: x … mm · y … mm` z `position_from_reference` (místo
  `normalized`).
- Hláška pod tabulkou zmizí po další úspěšné změně.

- [ ] **Step 1: Implement** podle chování výše; CSS: úzká číselná políčka (`width: 5em`,
  zarovnání vpravo), světlý i tmavý režim přes stávající proměnné.
- [ ] **Step 2: Run** `cargo xtask check` → „všechny kontroly prošly“
- [ ] **Step 3: Run** `cargo xtask run`, ověřit okno: tabulka pod „Podrobnosti“, zadání
  x u iPadu posune iPad na stole, zadání rámečku a „Podle systému“ změní mezeru.
- [ ] **Step 4: Commit** `feat(ui): positions and bezels in mm in the details table (#29)`

### Task 6: Dokumentace a checklist

**Files:**
- Modify: `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (kap. 7.3, 7.7, 7.8),
  `docs/testing-sestavy.md`

- [ ] **Step 1:** Kap. 7.3: rámečky u monitoru jako zdroj výchozího rozmístění (mezera =
  součet přilehlých rámečků, nezadaný 7,5 mm); 7.7: `state.json` má `monitors`; 7.8: čísla
  v mm v tabulce, polohy vůči vztažnému displeji. Odkaz na spec #29.
- [ ] **Step 2:** `docs/testing-sestavy.md` – nová sekce „Rámečky a polohy v mm (story #29)“
  s body *Když … pak …*:
  1. zadám rámečky Dellu → po zavření a otevření okna jsou tam, i v sestavě bez notebooku;
  2. „Podle systému“ po zadání rámečků → mezera mezi Delly = součet přilehlých rámečků
     (popisek polohy), „Použít“ nakrájí a obraz přes rámečky navazuje;
  3. nová sestava (připojím monitor poprvé) → výchozí rozmístění s rámečky;
  4. zadám x, y iPadu/Dellu → displej se na stole posune, ostatní čísla se nezmění,
     „Použít“ uloží; vztažný displej má 0, 0 a nejde měnit;
  5. zadám `-1`, `1001`, `abc` do rámečku a `abc` do polohy → hláška, nic se neuloží;
  6. Dell otočený na výšku → rámečky zadané na šířku jsou na správných stranách (ověří
     směr otočení);
  7. smažu hodnotu rámečku → políčko prázdné s „7,5“, „Podle systému“ počítá s 7,5 mm.
- [ ] **Step 3: Commit** `docs: bezels and positions in mm in spec and test checklist (#29)`
