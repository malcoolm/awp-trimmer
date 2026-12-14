# Nakrájení na skutečné sestavě – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `awp-probe slice <obrázek>` nakrájí obrázek pro aktuální sestavu s výchozím výřezem
a nastaví řezy na displeje; `cargo xtask testovaci-obrazec` vyrobí kontrolní obrazec pro
danou sestavu; obojí se ověří na sestavě 2× 24" + notebook (story #7).

**Architecture:** Příkaz `slice` v `crates/awp-macos/examples/awp-probe.rs` jen skládá hotové
části: `awp_macos::displays` → `Setup` (#3) → `derive_layout` (#4) → `continuous_area`,
`default_crop`, `low_resolution` (#5) → `load_image`, `slice`, `save_png` (#6) →
`awp_macos::set_wallpaper`. Generátor obrazce v `xtask` čte JSON z `awp-probe layout`, takže
se sestaví i na Linuxu a Windows.

**Tech Stack:** Rust 1.100.1 (edice 2024), `clap`, `serde_json`, `image` (PNG) v `xtask`.

**Spec:** `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (7.4, 7.5). Story:
https://github.com/malcoolm/awp-trimmer/issues/7

## Global Constraints

- `xtask` se sestaví a projde testy na Linuxu, Windows i macOS; `unsafe` jen v `awp-macos`
  (tento plán žádný nepřidává); clippy `-D warnings`; `cargo deny` projde.
- Texty a dokumentace česky; commity anglicky, `(#7)`, poslední `(closes #7)`; `main`.
- Každý řez má nový název souboru (spec 7.5); zrcadlená skupina dostane jeden řez na všechny
  své displeje.
- Řezy se nastaví bez změny měřítka (`set_wallpaper` z #1).
- *(Volba návrhu:)* řezy probe se ukládají do `~/Library/Caches/awp-trimmer/probe/` jako
  `<běh>-<system_id>.png` (běh = čas v ms). Ponechá se jedna předchozí generace jako ve
  spec 7.5, starší soubory probe se smažou. Aplikace bude mít vlastní adresář `rendered/`.
- *(Volba návrhu:)* generátor obrazce patří do `cargo xtask` (vývojová úloha, CLAUDE.md):
  `awp-probe layout [--mezera <mm>] | cargo xtask testovaci-obrazec <výstup.png> [--px-na-mm <n>]`,
  výchozí hustota 10,5 px/mm (víc než Retina notebook, nikde se nezvětšuje).
- Probe se pro velké obrázky spouští s `--release` (debug převzorkování 10800×5025 trvá
  desítky sekund).

## Review Focus

- **Zrcadlené displeje**: oba dostanou stejný soubor. → ověření bod 25 v Tasku 3.
- **Zavřený notebook**: řezy jen pro monitory, oblast jen z nich. → ověření bod 24 v Tasku 3.
- **Malý obrázek**: výpis upozornění s názvem displeje a zvětšením. → ověření bod 23
  v Tasku 3.
- **Úklid starých řezů**: po třech bězích zůstanou soubory jen ze dvou posledních. →
  ověření bod 21 v Tasku 3.
- **Neplatný JSON na vstupu generátoru**: srozumitelná chyba, žádný pád. → test
  `invalid_layout_json_is_error` v Tasku 2.

---

### Task 1: `awp-probe slice`

**Files:**
- Modify: `crates/awp-macos/examples/awp-probe.rs`
- Modify: `docs/macos-overeni.md` (seznam příkazů probe)

**Interfaces:**
- Consumes: `awp_core::{setup::Setup, layout::derive_layout, crop::{continuous_area,
  default_crop, low_resolution}, slice::{load_image, slice, save_png}}`,
  `awp_macos::{displays, set_wallpaper}`.
- Produces: příkaz `Slice { image: PathBuf, #[arg(long, default_value_t = 0.0)] mezera: f64 }`.
  Výstup JSON:

```json
{ "slices": [ { "system_ids": [2], "name": "DELL P2417H", "path": "…/1765720000000-2.png" } ],
  "low_resolution": [ { "name": "Built-in Retina Display", "magnification": 1.39 } ] }
```

Členy sestavy jsou všechny souvislé (`members` = všichni). Displeje zrcadlené skupiny se najdou
podle identit člena mezi `displays(mtm)`; `set_wallpaper` se volá pro každý z nich.

- [ ] **Step 1: Implement `Cmd::Slice`**, úklid adresáře (smazat soubory `*.png`, jejichž
  běh není mezi dvěma nejnovějšími včetně právě vytvořeného) a doplnit příkaz do seznamu
  v `docs/macos-overeni.md`.

- [ ] **Step 2: Verify build**

Run: `cargo xtask check && cargo build --release -p awp-macos --example awp-probe`
Expected: `všechny kontroly prošly`, build bez chyb.

- [ ] **Step 3: Commit**

```bash
git add crates/awp-macos/examples/awp-probe.rs docs/macos-overeni.md
git commit -m "feat(macos): awp-probe slice sets sliced image on all displays (#7)"
```

---

### Task 2: `cargo xtask testovaci-obrazec`

**Files:**
- Modify: `xtask/Cargo.toml` (`image` z workspace, `serde`, `serde_json`), `xtask/src/main.rs`
- Create: `xtask/src/obrazec.rs`

**Interfaces:**
- Produces:

```rust
/// Obdélník displeje ve výstupu `awp-probe layout` (mm).
#[derive(Deserialize)] struct LayoutRect { x: f64, y: f64, width: f64, height: f64 }

/// Obrazec pro rozložení: mřížka 1/5/10 cm, úhlopříčky po 5 cm, kružnice po 5 cm se středem
/// v těžišti oblasti, rámeček 4 mm uvnitř každého displeje v barvě podle pořadí,
/// pozadí s barevným přechodem zleva doprava. Rozměr = obrys displejů × `px_per_mm`.
fn render(rects: &[LayoutRect], px_per_mm: f64) -> RgbImage;

/// Načte `{"layout": [{"rect": …}, …]}` ze vstupu.
fn parse_layout(json: &str) -> anyhow::Result<Vec<LayoutRect>>;
```

Vzor je ten z obrázku vyrobeného 2026-12-14 (`~/Pictures/awp-trimmer/testovaci-obrazec.png`);
střed kružnic je těžiště obrysu, aby obrazec nebyl vázaný na konkrétní sestavu.

- [ ] **Step 1: Write the failing tests** (v `xtask/src/obrazec.rs`):
  - `parses_probe_layout_json`: JSON se třemi displeji ve tvaru výstupu `awp-probe layout`
    → tři obdélníky se správnými hodnotami.
  - `invalid_layout_json_is_error`: `"nesmysl"` a `{"layout": []}` → `Err` (prázdné
    rozložení nejde vykreslit).
  - `image_covers_layout_outline`: dva displeje 100×50 mm vedle sebe, 2 px/mm → 400×100 px.
  - `frame_marks_display_edges`: pixel 1 mm uvnitř levého okraje prvního displeje má barvu
    rámečku prvního displeje, pixel 1 mm uvnitř druhého displeje barvu druhého.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p xtask`
Expected: FAIL při překladu.

- [ ] **Step 3: Implement `parse_layout`, `render` and the `testovaci-obrazec <vystup>
  [--px-na-mm <n>]` subcommand** (JSON ze stdin, výpis rozměru a hustoty).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo xtask check`
Expected: `všechny kontroly prošly`.

- [ ] **Step 5: Commit**

```bash
git add Cargo.lock xtask
git commit -m "feat(xtask): test pattern image for a physical layout (#7)"
```

---

### Task 3: Ověření na sestavě

**Files:**
- Modify: `docs/macos-overeni.md` (sekce „Nakrájení (story #7)“, body 21–25)

Spolu s uživatelem, výsledky do tabulky:

- [ ] **21** obrazec z `cargo xtask testovaci-obrazec`, `awp-probe slice` bez mezery:
  rámečky na okrajích obrazovek, čáry, úhlopříčky a kružnice přes hrany bez posunu a skoku
  v měřítku; po třetím běhu v adresáři probe soubory jen ze dvou posledních běhů.
- [ ] **22** `--mezera` podle změřených rámečků monitorů (obrazec vyrobený se stejnou
  mezerou): úhlopříčky přes hranu Dellů pokračují, jako by obraz běžel pod rámečky.
- [ ] **23** malý obrázek (např. 1920×1080): výpis upozornění u dotčených displejů.
- [ ] **24** zavřený notebook, `slice` znovu: řezy jen pro oba Delly.
- [ ] **25** zrcadlení dvou displejů, `slice`: zrcadlená skupina má jeden řez na obou.

- [ ] **Commit** (po závěrečné kontrole a opravě nálezů)

```bash
git add docs/macos-overeni.md
git commit -m "docs: slicing verified on real setup (closes #7)"
```
