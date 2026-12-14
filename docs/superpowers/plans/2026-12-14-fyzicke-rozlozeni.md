# Fyzické rozložení – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `awp-core` z uspořádání displejů v bodech odvodí rozložení ve skutečných mm, pozná
změnu sousedství a doplní fyzickou velikost, když ji monitor hlásí špatně (story #4).

**Architecture:** Tři moduly v `awp-core` bez závislosti na OS: `size` (velikost displeje
v mm), `adjacency` (sousedství z bodového uspořádání), `layout` (skládání v mm podle
sousedství). Vstupem je `Setup` z `awp-core::setup` (#3). `awp-probe layout` rozložení
aktuální sestavy vypíše.

**Tech Stack:** Rust 1.100.1 (edice 2024), `serde`; testy `cargo test -p awp-core`.

**Spec:** `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (7.2, 7.3) a krátký návrh
`docs/superpowers/specs/2026-12-14-fyzicke-rozlozeni-design.md`. Story:
https://github.com/malcoolm/awp-trimmer/issues/4

## Global Constraints

- `awp-core` se sestaví a projde testy na Linuxu, Windows i macOS; bez `unsafe`; clippy
  `-D warnings`; testy smějí `unwrap`.
- Komentáře, dokumentace a CLI česky; commity anglicky, conventional commits, `(#4)`,
  poslední commit story `(closes #4)`; práce na `main`.
- Souřadnice v mm mají stejnou orientaci jako macOS: x doprava, y dolů.
- Varianta A: skládání po sousedech od největšího displeje (upřesněno při implementaci,
  původně od hlavního); každý displej se přiloží k umístěnému sousedovi s nejdelší
  společnou hranou.
- Zarovnání podél hrany: přichytit levou/horní hranu, pravou/dolní hranu nebo střed, když se
  v bodech shodují (tolerance 2 body); jinak poměrná poloha středu vůči hraně rodiče.
- Jedna mezera v mm pro všechny sousední dvojice, výchozí 0.
- EDID nesmyslný: poměr stran se liší od poměru pixelů o víc než 10 %, nebo úhlopříčka mimo
  7–100"; odhad 220 ppi vestavěný, 110 ppi externí; zadaná úhlopříčka má vždy přednost.

## Review Focus

- **Displej, který s ostatními nesousedí** (rozpojené uspořádání, chyba systému): umístí se
  vpravo od ostatních s mezerou, nepřekryje je. → test `disconnected_display_goes_right_of_others`
  v Tasku 3.
- **Záporná nebo neplatná mezera** (`-5`, `NaN` z poškozeného nastavení): bere se jako 0. →
  test `invalid_gap_is_zero` v Tasku 3.
- **Dva monitory se dotýkají jen rohem**: nejsou sousedé. → test `corner_touch_is_not_adjacent`
  v Tasku 2.
- **Mřížka 2×2 stejných monitorů**: žádné překryvy. → test `grid_of_equal_monitors_has_no_overlap`
  v Tasku 3.
- **Displej s nulovým rozlišením** (nečitelný režim): odhad velikosti nesmí dělit nulou ani
  vrátit `NaN`; vrátí nahlášenou velikost, jinak 0 × 0. → test `zero_pixels_do_not_panic`
  v Tasku 1.

---

### Task 1: Velikost displeje v mm

**Files:**
- Create: `crates/awp-core/src/size.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod size;`)

**Interfaces:**
- Consumes: `Display`, `SizeMm`, `PixelSize` z `awp_core::display`.
- Produces:

```rust
/// Fyzická velikost displeje v mm v zobrazené orientaci. `diagonal_in` (úhlopříčka
/// zadaná uživatelem) má přednost; jinak hlášená velikost, když dává smysl; jinak odhad.
pub fn display_size_mm(display: &Display, diagonal_in: Option<f64>) -> SizeMm;
```

- [ ] **Step 1: Write the failing tests** (v `size.rs`, `mod tests`; pomocná `ext(px_w, px_h,
  mm: Option<(f64, f64)>, builtin: bool) -> Display`; porovnání s tolerancí 0,01 mm):
  - `reported_size_is_used_when_sane`: 1920×1080, 530,087×301,451 → stejné.
  - `missing_size_is_estimated_at_110_ppi`: externí 1920×1080, `None` → 443,345×249,382.
  - `builtin_size_is_estimated_at_220_ppi`: vestavěný 3024×1964, `None` → 349,135×226,753.
  - `size_with_wrong_aspect_is_estimated`: 1920×1080, 300×300 mm → 443,345×249,382.
  - `size_with_absurd_diagonal_is_estimated`: 1920×1080, 30×16,9 mm (1,4") → odhad.
  - `diagonal_override_wins`: 1920×1080, hlášené 530×301, `Some(24.0)` → 531,312×298,863.
  - `diagonal_override_follows_portrait`: 1080×1920, `Some(24.0)` → 298,863×531,312.
  - `zero_pixels_do_not_panic`: 0×0 px, `None` → 0×0, výsledek bez `NaN`; 0×0 px s
    hlášenými 530×301 → 530×301.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core size`
Expected: FAIL při překladu (`display_size_mm` neexistuje).

- [ ] **Step 3: Implement `display_size_mm` v `crates/awp-core/src/size.rs`**

Úhlopříčka z mm: `hypot(w, h) / 25.4`. Poměr stran: `(w/h) / (px_w/px_h)` mimo 0,9–1,1 =
nesmyslné. Odhad: `px / ppi * 25.4`. Úhlopříčka zadaná: rozdělit `diagonal_in * 25.4` v poměru
pixelů. Při nulových pixelech poměr neověřovat (hlášená velikost platí, je-li kladná).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS, bez varování.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/size.rs crates/awp-core/src/lib.rs
git commit -m "feat(core): physical display size with EDID sanity check and estimate (#4)"
```

---

### Task 2: Sousedství z bodového uspořádání

**Files:**
- Create: `crates/awp-core/src/adjacency.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod adjacency;`)

**Interfaces:**
- Consumes: `Setup`, `SetupMember`, `SetupDisplay` z `awp_core::setup`; `PointRect`.
- Produces:

```rust
/// Strana displeje `a`, na které leží `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side { Left, Right, Top, Bottom }

/// `b` leží na straně `side` displeje `a`; normalizované: `a < b`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Adjacency { pub a: SetupMember, pub b: SetupMember, pub side: Side }

/// Hrana v bodech mezi dvěma displeji sestavy: indexy do `setup.displays`, strana `a`
/// a délka společné hrany v bodech.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge { pub a: usize, pub b: usize, pub side: Side, pub shared_pt: f64 }

/// Všechny dotyky displejů sestavy (pro skládání v Tasku 3).
pub fn edges(setup: &Setup) -> Vec<Edge>;

/// Sousedství sestavy jako množina (pro uložení a porovnání).
pub fn adjacencies(setup: &Setup) -> BTreeSet<Adjacency>;

/// Zda se sousedství sestavy liší od uloženého (spec 7.3: kontrola po každé změně).
pub fn adjacency_changed(stored: &BTreeSet<Adjacency>, setup: &Setup) -> bool;
```

Dotyk: pravá hrana jednoho = levá hrana druhého (nebo horní = dolní) s tolerancí 1 bod
a společný úsek na druhé ose delší než 1 bod. Normalizace: když `a > b`, prohodit a stranu
zrcadlit (Left↔Right, Top↔Bottom).

- [ ] **Step 1: Write the failing tests** (sestava ze skutečných `frame` z ověření: notebook
  `(0,0,1512,982)`, P2417H `(-1080,-1080,1920,1080)`, P2419H `(840,-1080,1920,1080)`;
  identity jako v testech `setup.rs`):
  - `verified_setup_adjacency`: `adjacencies` = {notebook–L: L je `Top` notebooku,
    notebook–R: `Top`, L–R: R je `Right` L} (ve normalizovaném tvaru podle pořadí členů).
  - `edges_report_shared_length`: hrana L–R má `shared_pt == 1080`, notebook–L 840,
    notebook–R 672.
  - `corner_touch_is_not_adjacent`: `(0,0,100,100)` a `(100,100,100,100)` → prázdná množina.
  - `near_touch_within_tolerance_is_adjacent`: mezera 0,5 bodu → sousedé.
  - `resolution_change_keeps_adjacency`: uložené `adjacencies` sestavy, pak notebook
    `(0,0,1800,1169)` → `adjacency_changed == false`.
  - `moved_display_changes_adjacency`: notebook přesunutý vpravo od P2419H `(2760,0,1512,982)`
    → `adjacency_changed == true`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core adjacency`
Expected: FAIL při překladu.

- [ ] **Step 3: Implement `Side`, `Adjacency`, `Edge`, `edges`, `adjacencies`, `adjacency_changed`**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS, bez varování.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/adjacency.rs crates/awp-core/src/lib.rs
git commit -m "feat(core): display adjacency from arrangement and change detection (#4)"
```

---

### Task 3: Skládání rozložení v mm

**Files:**
- Create: `crates/awp-core/src/layout.rs`
- Modify: `crates/awp-core/src/lib.rs` (`pub mod layout;`)

**Interfaces:**
- Consumes: `display_size_mm` (Task 1), `edges`, `Edge`, `Side` (Task 2), `Setup`,
  `SetupMember` (#3).
- Produces (používají #5, #6, #7):

```rust
/// Obdélník v mm, x doprava, y dolů.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectMm { pub x: f64, pub y: f64, pub width: f64, pub height: f64 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDisplay { pub member: SetupMember, pub rect: RectMm }

/// Fyzické rozložení; nejmenší x i y je 0. Pořadí jako `setup.displays`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalLayout { pub displays: Vec<LayoutDisplay> }

/// `diagonals`: úhlopříčky zadané uživatelem podle člena sestavy.
pub fn derive_layout(
    setup: &Setup,
    gap_mm: f64,
    diagonals: &BTreeMap<SetupMember, f64>,
) -> PhysicalLayout;
```

> Po závěrečné kontrole upraveno (platí kód v `crates/awp-core/src/layout.rs`): každou osu
> dítěte určí nejdelší pevný dotyk na ní (soused vlevo/vpravo určí x, nad/pod y), zarovnání
> podél hrany jen pro osu bez pevného dotyku; jinak by se dva displeje vedle sebe pod velkým
> monitorem v mm překryly. Displej bez souseda se položí k nejbližšímu umístěnému (vedle,
> nad, pod nebo do rohu) a skládání pokračuje. Přibylo `layout_for` + `StoredLayout` +
> `LayoutOutcome`: uložené rozložení platí dál, dokud se nezmění sousedství, členové ani
> velikosti (kritérium „změna rozlišení rozložení nemění“). Úhlopříčka mimo 7–100" se
> ignoruje, mezera nad 1 m se bere jako 0.

Algoritmus:

```
velikosti = display_size_mm(displej, diagonals.get(člen))
kořen = největší displej (plocha v mm), při shodě menší index; rect kořene v (0, 0)
  (upřesněno při implementaci, viz krátký návrh; původně hlavní displej)
gap = gap_mm, je-li konečné a > 0, jinak 0
dokud existuje neumístěný displej sousedící s umístěným:
    vyber hranu (umístěný rodič P, neumístěné dítě C) s největším shared_pt;
    při shodě menší index C, pak menší index P
    kolmá osa: C přiložit ke straně P (Right: C.x = P.x + P.w + gap; Left: C.x = P.x - gap - C.w;
               Bottom: C.y = P.y + P.h + gap; Top: C.y = P.y - gap - C.h)
    osa podél hrany (pro Top/Bottom osa x, pro Left/Right osa y), v bodech s tolerancí 2:
        začátky shodné  → C.začátek = P.začátek
        konce shodné    → C.konec = P.konec
        středy shodné   → C.střed = P.střed
        jinak t = (střed C v bodech − začátek P v bodech) / délka P v bodech;
              C.střed = P.začátek + t · délka P v mm
zbylé neumístěné (nesousedí): postupně vpravo od dosavadního obrysu, + gap, y = 0
posunout vše, aby min x = min y = 0
```

- [ ] **Step 1: Write the failing tests** (tolerance 0,01 mm; velikosti z `physical_mm`
  ověřené sestavy: notebook 301,214×195,630, Dell 530,087×301,451):
  - `verified_setup_layout`: sestava z Tasku 2, mezera 0 → L `(0, 0)`, R `(530,087, 0)`,
    notebook `(288,949, 301,451)`; Delly zarovnané nahoře, notebook pod nimi, žádné
    překryvy.
  - `gap_separates_neighbours`: dva Delly vedle sebe `(0,0)` a `(1920,0)`, mezera 10 →
    R.x = 540,087, R.y = 0.
  - `centred_notebook_stays_centred`: Dell `(0,-1080,1920,1080)`, notebook `(204,0,1512,982)`
    → střed notebooku v mm = střed Dellu v mm.
  - `right_aligned_edges_stay_aligned`: notebook `(408,0,1512,982)` pod Dellem → pravé
    hrany se v mm shodují.
  - `ultrawide_next_to_portrait_bottom_aligned`: 32:9 5120×1440 px, 1196×336 mm v `(0,0,5120,1440)`
    a 9:16 1080×1920 px, 336×597 mm v `(5120,-480,1080,1920)` → dolní hrany v mm shodné,
    na výšku stojící vpravo s x = 1196.
  - `disconnected_display_goes_right_of_others`: dva sousední Delly a třetí displej
    `(10000,5000,…)` → třetí má x ≥ pravý okraj ostatních, nepřekrývá je.
  - `invalid_gap_is_zero`: mezera `-5.0` i `f64::NAN` → stejné rozložení jako mezera 0.
  - `grid_of_equal_monitors_has_no_overlap`: čtyři Delly v mřížce 2×2 → žádné dva obdélníky
    se nepřekrývají, rozložení 1060,174×602,901 mm.
  - `diagonal_override_changes_size`: Dell s `diagonals` 27,0 → šířka 597,726 mm.
  - `single_and_empty_setup`: jeden displej → `(0,0)`; prázdná sestava → prázdné rozložení.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core layout`
Expected: FAIL při překladu.

- [ ] **Step 3: Implement `RectMm`, `LayoutDisplay`, `PhysicalLayout`, `derive_layout`** podle
  algoritmu výše.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: PASS, bez varování.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/layout.rs crates/awp-core/src/lib.rs
git commit -m "feat(core): derive physical layout in mm from adjacency (#4)"
```

---

### Task 4: `awp-probe layout`

**Files:**
- Modify: `crates/awp-macos/examples/awp-probe.rs`
- Modify: `docs/macos-overeni.md` (seznam příkazů nástroje)

**Interfaces:**
- Consumes: `Setup::from_displays` (#3), `derive_layout`, `adjacencies` (Tasky 2, 3).
- Produces: `awp-probe layout [--mezera <mm>]` – JSON `{"layout": [{"system_id", "name",
  "rect"}], "adjacency": [...]}`.

- [ ] **Step 1: Přidat `Cmd::Layout { #[arg(long, default_value_t = 0.0)] mezera: f64 }`**
  s doc komentářem „Vypíše fyzické rozložení aktuální sestavy v mm a sousedství jako JSON.“

- [ ] **Step 2: Ověřit**

Run: `cargo xtask check`, pak `awp-probe layout` na připojené sestavě.
Expected: `všechny kontroly prošly`; u sestavy notebook + 2 Delly Delly vedle sebe nahoře
zarovnané, notebook pod nimi, rozměry v mm odpovídají `list`.

- [ ] **Step 3: Commit**

```bash
git add crates/awp-macos/examples/awp-probe.rs docs/macos-overeni.md
git commit -m "feat(probe): print physical layout of current setup (#4)"
```

Před pushem: závěrečná kontrola (review), oprava všech nálezů včetně drobností, commit
`(closes #4)`.
