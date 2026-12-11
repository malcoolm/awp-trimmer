# Základ projektu a ověření macOS vrstvy – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Postavit cargo workspace s procesem převzatým z pidtrackeru a ověřit nejrizikovější
část návrhu: z Rustu vypsat displeje, nastavit pozadí konkrétnímu displeji a zachytit změnu
sestavy, probuzení a přepnutí plochy.

**Architecture:** `awp-core` drží model displeje (čistý Rust, všechny OS). `awp-macos` je
jediná crate s povoleným `unsafe`; volá CoreGraphics a AppKit přes rodinu `objc2-*` a vrací
typy z `awp-core`. Ověřovací CLI `awp-probe` (example v `awp-macos`) zpřístupní každou funkci
z terminálu pro ruční zkoušku na skutečné sestavě. Výsledky ověření se zapíšou do
`docs/macos-overeni.md` a podle nich se případně upraví návrh.

**Tech Stack:** Rust 1.100.1 (edice 2024), `objc2` 0.6, `objc2-foundation` / `objc2-app-kit` /
`objc2-core-graphics` / `objc2-core-foundation` 0.3, `block2` 0.6, `serde`, `thiserror`, `clap`
(jen xtask a probe), `cargo-deny` 0.22.3.

**Spec:** `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (sekce 7.1, 7.2, 7.5, 7.6,
7.9, 7.10)

Tohle je první ze série plánů. Další plány (`awp-core` výpočty a řezy → Tauri kostra s lištou
→ knihovna → mockupy a editor → automatické přepínání → release) se píšou až po dokončení
tohoto, protože výsledky ověření (Task 6) mohou návrh změnit.

## Global Constraints

- Rust zafixovaný v `rust-toolchain.toml`: `channel = "1.100.1"`, komponenty `clippy`,
  `rustfmt`; edice `2024`; `resolver = "2"`.
- Ve workspace `unsafe_code = "forbid"`; jedinou výjimkou je `crates/awp-macos`, kde je
  `unsafe` povolené a každý `unsafe` blok má komentář `// SAFETY:`.
- Clippy: `unwrap_used`, `dbg_macro`, `todo`, `unimplemented` = `warn`, v CI `-D warnings`;
  testy smějí `unwrap` a `dbg!` (`clippy.toml`).
- `awp-core` a `xtask` se musí sestavit a projít testy na Linuxu, Windows i macOS; `awp-macos`
  se na jiných OS přeloží jako prázdná crate.
- Komunikace, dokumentace, texty v CLI a chybové hlášky česky; commit zprávy anglicky,
  conventional commits; práce přímo na `main`.
- Nejstarší podporovaný macOS: 14 Sonoma.
- AppleScript ani zápis do systémového úložiště pozadí se nepoužívají.
- Vývojové úlohy patří do `cargo xtask`, ne do shellových skriptů.

## Review Focus

- **Displej, který hlásí fyzickou velikost 0 mm** (projektor, některé redukce a docky): očekává
  se `physical_mm: None`, ne pád ani dělení nulou. → test `physical_size_zero_is_none` v Tasku 1.
- **Displej otočený na výšku**: rozlišení i fyzická velikost musí být v zobrazené orientaci
  (na výšku), i když systém hlásí nativní orientaci panelu. → testy `orient_*` v Tasku 1.
- **Displej odpojený mezi výpisem a nastavením pozadí** (zastaralé `system_id`): očekává se chyba
  `MacError::DisplayNotFound`, ne pád ani nastavení jinému displeji. → test
  `set_wallpaper_unknown_display_is_error` v Tasku 4.
- **Neexistující nebo nečitelný soubor obrázku**: chyba dřív, než se sáhne na pozadí. → test
  `set_wallpaper_missing_file_is_error` v Tasku 4.
- **Zrcadlené displeje**: výpis je musí označit (`mirror_of`), aby je další plány mohly sloučit.
  → ruční bod v Tasku 6 (automaticky nejde nasimulovat).

---

### Task 1: Workspace, kontroly a model displeje v `awp-core`

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `clippy.toml`, `deny.toml`,
  `.gitignore`, `.gitattributes`
- Create: `crates/awp-core/Cargo.toml`, `crates/awp-core/src/lib.rs`,
  `crates/awp-core/src/display.rs`
- Create: `xtask/Cargo.toml`, `xtask/src/main.rs`

**Interfaces:**
- Produces (`awp_core::display`, vše `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`):
  - `pub struct DisplayIdentity { pub vendor: u32, pub model: u32, pub serial: u32 }` (+ `Eq, Hash, Ord, PartialOrd`)
  - `pub enum Rotation { R0, R90, R180, R270 }` + `impl Rotation { pub fn from_degrees(deg: f64) -> Option<Rotation> }`
  - `pub struct PixelSize { pub width: u32, pub height: u32 }`
  - `pub struct SizeMm { pub width: f64, pub height: f64 }`
  - `pub struct PointRect { pub x: f64, pub y: f64, pub width: f64, pub height: f64 }` – globální
    souřadnice macOS v bodech, počátek vlevo nahoře hlavního displeje, y roste dolů
  - `pub struct Display { pub system_id: u32, pub identity: DisplayIdentity, pub name: String, pub builtin: bool, pub pixel_size: PixelSize, pub frame: PointRect, pub rotation: Rotation, pub physical_mm: Option<SizeMm>, pub mirror_of: Option<u32> }`
    – `system_id` platí jen v aktuálním sezení (CGDirectDisplayID)
  - `pub fn orient_pixels(raw: PixelSize, frame: &PointRect) -> PixelSize` – prohodí šířku
    a výšku, pokud orientace `raw` (na šířku / na výšku) neodpovídá `frame`; čtverec nemění
  - `pub fn physical_size(raw_mm: SizeMm, frame: &PointRect) -> Option<SizeMm>` – `None`, když je
    kterýkoli rozměr ≤ 0; jinak orientovaný stejně jako `orient_pixels`
- Produces: `cargo xtask check` (clippy workspace, `cargo deny check`, testy workspace).

- [ ] **Step 1: Konfigurace workspace**

`Cargo.toml`: `members = ["crates/awp-core", "crates/awp-macos", "xtask"]` (adresář
`crates/awp-macos` vznikne v Tasku 3; do té doby ho z `members` vynech), `[workspace.package]`
`version = "0.1.0"`, `edition = "2024"`, `license = "MIT"`; `[workspace.lints]` a
`[profile.release]` převezmi z `../pidtracker/Cargo.toml`; `[workspace.dependencies]`: `serde`
(derive), `serde_json`, `thiserror = "2"`, `anyhow = "1"`, `clap = { version = "4", features = ["derive"] }`.
`rust-toolchain.toml` jako v pidtrackeru, ale bez `targets` (wasm přijde s Tauri plánem).
`.cargo/config.toml` s aliasem `xtask = "run -p xtask --"`. `clippy.toml` a `.gitattributes`
zkopíruj beze změny. `.gitignore`: `/target`, `.DS_Store`, `/.superpowers`. `deny.toml`
z pidtrackeru bez `ignore` advisories a bez `exceptions`.

- [ ] **Step 2: Napiš padající testy v `crates/awp-core/src/display.rs`**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    fn rect(w: f64, h: f64) -> PointRect { PointRect { x: 0.0, y: 0.0, width: w, height: h } }

    #[test]
    fn orient_keeps_landscape_for_landscape_frame() {
        assert_eq!(orient_pixels(PixelSize { width: 1920, height: 1080 }, &rect(1920.0, 1080.0)),
                   PixelSize { width: 1920, height: 1080 });
    }
    #[test]
    fn orient_swaps_for_portrait_frame() {
        assert_eq!(orient_pixels(PixelSize { width: 1920, height: 1080 }, &rect(1080.0, 1920.0)),
                   PixelSize { width: 1080, height: 1920 });
    }
    #[test]
    fn orient_keeps_already_portrait_pixels() {
        assert_eq!(orient_pixels(PixelSize { width: 1080, height: 1920 }, &rect(1080.0, 1920.0)),
                   PixelSize { width: 1080, height: 1920 });
    }
    #[test]
    fn orient_retina_frame_in_points() {
        // Retina: frame v bodech je poloviční, orientace se řídí poměrem, ne velikostí.
        assert_eq!(orient_pixels(PixelSize { width: 3024, height: 1964 }, &rect(1512.0, 982.0)),
                   PixelSize { width: 3024, height: 1964 });
    }
    #[test]
    fn physical_size_zero_is_none() {
        assert_eq!(physical_size(SizeMm { width: 0.0, height: 0.0 }, &rect(1920.0, 1080.0)), None);
        assert_eq!(physical_size(SizeMm { width: 531.0, height: 0.0 }, &rect(1920.0, 1080.0)), None);
    }
    #[test]
    fn physical_size_follows_portrait_frame() {
        assert_eq!(physical_size(SizeMm { width: 531.0, height: 299.0 }, &rect(1080.0, 1920.0)),
                   Some(SizeMm { width: 299.0, height: 531.0 }));
    }
    #[test]
    fn rotation_from_degrees() {
        assert_eq!(Rotation::from_degrees(0.0), Some(Rotation::R0));
        assert_eq!(Rotation::from_degrees(90.0), Some(Rotation::R90));
        assert_eq!(Rotation::from_degrees(270.0), Some(Rotation::R270));
        assert_eq!(Rotation::from_degrees(45.0), None);
    }
    #[test]
    fn display_roundtrips_through_json() {
        let d = Display {
            system_id: 1, identity: DisplayIdentity { vendor: 1552, model: 41_000, serial: 0 },
            name: "Vestavěný displej".into(), builtin: true,
            pixel_size: PixelSize { width: 3024, height: 1964 }, frame: rect(1512.0, 982.0),
            rotation: Rotation::R0, physical_mm: Some(SizeMm { width: 302.0, height: 196.0 }),
            mirror_of: None,
        };
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Display>(&json).unwrap(), d);
    }
}
```

`serde_json` přidej do `awp-core` jako `[dev-dependencies]`.

- [ ] **Step 3: Spusť testy, musí selhat**

Run: `cargo test -p awp-core`
Expected: chyba překladu (typy a funkce neexistují).

- [ ] **Step 4: Implementuj typy a funkce z Interfaces v `crates/awp-core/src/display.rs`**

`lib.rs` obsahuje `pub mod display;`. `Rotation::from_degrees` přijme jen hodnoty v toleranci
±0,5° od 0/90/180/270.

- [ ] **Step 5: Spusť testy, musí projít**

Run: `cargo test -p awp-core`
Expected: 8 passed.

- [ ] **Step 6: `cargo xtask check`**

`xtask/src/main.rs` s `clap` podpříkazem `check`; `check_steps()` vrací
`clippy --workspace --all-targets --locked -- -D warnings`, `deny check`,
`test --workspace --locked`; spouštění a výstup (`▶ cargo …`, `všechny kontroly prošly`) jako
v pidtrackeru. Test `check_runs_clippy_deny_and_tests` ověří přesně tyto tři kroky v tomto pořadí.

Run: `cargo xtask check`
Expected: `všechny kontroly prošly`.

- [ ] **Step 7: Commit**

```bash
git add -A && git commit -m "build: workspace, xtask check and display model in awp-core"
```

---

### Task 2: Proces, dokumentace a CI

**Files:**
- Create: `CLAUDE.md`, `README.md`, `docs/proces.md`, `docs/testing-sestavy.md`, `LICENSE`
- Create: `.github/workflows/checks.yml`, `.github/workflows/os-checks.yml`,
  `.github/ISSUE_TEMPLATE/{config.yml,chyba.yml,napad.yml}`, `.github/dependabot.yml`

**Interfaces:**
- Consumes: `cargo xtask check` (Task 1).

- [ ] **Step 1: Převezmi a uprav dokumenty z `../pidtracker`**

- `CLAUDE.md` a `docs/proces.md`: zkopíruj, přejmenuj „PID Tracker“ → „AWP Trimmer“ a uprav:
  - Definition of Done: „ověřená na iPhonu“ → „ověřená na skutečné sestavě s více monitory
    podle `docs/testing-sestavy.md`“,
  - „nasazená“ → „vydaná nebo připravená k vydání“,
  - sprint bez vazby na jízdní řády PID (2 týdny zůstávají),
  - pravidlo „nevázat se na OS“: `awp-core` a `xtask` na všech OS, aplikace a `awp-macos`
    jen macOS,
  - odkaz na GitHub Project vynech, dokud nebude založený (Task 7).
- `docs/testing-sestavy.md`: kontrolní body ve tvaru *Když … pak …*; zatím jen nadpis,
  popis sestav autora (2× 24" FullHD nahoře, notebook pod nimi) a prázdná sekce
  „Kontrolní body“.
- `README.md`: co to je (jedna věta ze spec, sekce 1), stav „ve vývoji“, vývoj
  (`cargo xtask check`, `cargo run -p awp-macos --example awp-probe -- list`).
- `LICENSE`: MIT jako v pidtrackeru.
- Issue šablony zkopíruj; v textech nahraď telefon/jízdy za monitory/pozadí, z „Něco
  nefunguje“ přidej pole „Sestava monitorů (počet, rozlišení, otočení)“.

- [ ] **Step 2: Workflow**

- `checks.yml`: `ubuntu-latest`, kroky jako v pidtrackeru bez wasm clippy; testy
  `cargo test --workspace --locked`.
- `os-checks.yml`: matrix `windows-latest`, `macos-latest`, `cargo xtask check`.
- `dependabot.yml`: zkopíruj.

- [ ] **Step 3: Ověř syntaxi workflow**

Run: `for f in .github/workflows/*.yml .github/ISSUE_TEMPLATE/*.yml .github/dependabot.yml; do ruby -ryaml -e 'YAML.load_file(ARGV[0])' "$f" || echo "CHYBA $f"; done`
Expected: žádný řádek `CHYBA`.

- [ ] **Step 4: Commit**

```bash
git add -A && git commit -m "docs: development process, checklist and CI adopted from pidtracker"
```

---

### Task 3: `awp-macos` – výpis displejů

**Files:**
- Create: `crates/awp-macos/Cargo.toml`, `crates/awp-macos/src/lib.rs`,
  `crates/awp-macos/src/displays.rs`, `crates/awp-macos/src/error.rs`,
  `crates/awp-macos/examples/awp-probe.rs`, `crates/awp-macos/tests/displays.rs`
- Modify: `Cargo.toml` (přidat `crates/awp-macos` do `members`)

**Interfaces:**
- Consumes: `awp_core::display::{Display, DisplayIdentity, Rotation, PixelSize, SizeMm, PointRect, orient_pixels, physical_size}`.
- Produces (jen `#[cfg(target_os = "macos")]`):
  - `pub use objc2::MainThreadMarker;`
  - `pub enum MacError { DisplayNotFound(u32), FileNotReadable(PathBuf), Api(String) }`
    (`thiserror`, české hlášky)
  - `pub fn displays(mtm: MainThreadMarker) -> Result<Vec<Display>, MacError>` – všechny aktivní
    displeje včetně zrcadlených

- [ ] **Step 1: `Cargo.toml` crate**

Závislosti jen pod `[target.'cfg(target_os = "macos")'.dependencies]`: `objc2 = "0.6"`,
`objc2-foundation = "0.3"`, `objc2-app-kit = "0.3"`, `objc2-core-graphics = "0.3"`,
`objc2-core-foundation = "0.3"`, `block2 = "0.6"`; feature flagy podle toho, co si vyžádá
překladač. Obecně `awp-core`, `thiserror`; `[dev-dependencies]` `clap`, `serde_json`.
Místo `[lints] workspace = true` vlastní `[lints]`: zkopíruj clippy pravidla workspace,
`rust.unsafe_code = "allow"`, `rust.unsafe_op_in_unsafe_fn = "deny"`,
`clippy.undocumented_unsafe_blocks = "deny"`. `lib.rs`: moduly za
`#[cfg(target_os = "macos")]`, na ostatních OS je crate prázdná.

- [ ] **Step 2: Napiš padající integrační test `crates/awp-macos/tests/displays.rs`**

```rust
#[cfg(target_os = "macos")]
fn lists_displays_in_displayed_orientation(mtm: awp_macos::MainThreadMarker) {
    let list = awp_macos::displays(mtm).unwrap();
    assert!(!list.is_empty());
    for d in &list {
        assert!(d.pixel_size.width > 0 && d.pixel_size.height > 0);
        let px_portrait = d.pixel_size.height > d.pixel_size.width;
        let frame_portrait = d.frame.height > d.frame.width;
        assert_eq!(px_portrait, frame_portrait, "{}: pixely a frame mají různou orientaci", d.name);
        assert!(!d.name.is_empty());
    }
    let ids: std::collections::HashSet<_> = list.iter().map(|d| d.system_id).collect();
    assert_eq!(ids.len(), list.len(), "system_id se nesmí opakovat");
}

#[cfg(target_os = "macos")]
fn main() {
    let mtm = awp_macos::MainThreadMarker::new().expect("hlavní vlákno");
    lists_displays_in_displayed_orientation(mtm);
    println!("ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
```

AppKit vyžaduje hlavní vlákno, proto v `Cargo.toml` crate `[[test]] name = "displays"`,
`harness = false` (stejně `wallpaper` v Tasku 4). Na jiném OS je `main` prázdné, aby
`cargo test --workspace` prošel i na Linuxu a Windows.

- [ ] **Step 3: Spusť test, musí selhat**

Run: `cargo test -p awp-macos --test displays`
Expected: chyba překladu (`displays` neexistuje).

- [ ] **Step 4: Implementuj `displays` v `crates/awp-macos/src/displays.rs`**

Zdroj každé položky `Display`:

| Pole | API |
|---|---|
| seznam | `CGGetOnlineDisplayList` (aktivní i zrcadlené) |
| `identity` | `CGDisplayVendorNumber`, `CGDisplayModelNumber`, `CGDisplaySerialNumber` |
| `builtin` | `CGDisplayIsBuiltin` |
| `frame` | `CGDisplayBounds` |
| `pixel_size` | `CGDisplayCopyDisplayMode` → `pixel_width`/`pixel_height`, pak `orient_pixels` |
| `rotation` | `CGDisplayRotation` → `Rotation::from_degrees` (jinak `MacError::Api`) |
| `physical_mm` | `CGDisplayScreenSize`, pak `physical_size` |
| `mirror_of` | `CGDisplayMirrorsDisplay` (`kCGNullDirectDisplay` → `None`) |
| `name` | `NSScreen::screens(mtm)` → `localizedName`, spárované přes `deviceDescription["NSScreenNumber"]`; zrcadlený displej bez `NSScreen` dostane „Displej {system_id}“ |

- [ ] **Step 5: Spusť test, musí projít**

Run: `cargo test -p awp-macos --test displays`
Expected: `ok`.

- [ ] **Step 6: `awp-probe list`**

`examples/awp-probe.rs` s `clap`: podpříkaz `list` vypíše `serde_json::to_string_pretty`
výsledku `displays`. Na jiném OS `main` vypíše `awp-probe běží jen na macOS` a skončí kódem 1.

Run: `cargo run -p awp-macos --example awp-probe -- list`
Expected: JSON pole se všemi připojenými displeji.

- [ ] **Step 7: Kontroly a commit**

Run: `cargo xtask check` → `všechny kontroly prošly`.

```bash
git add -A && git commit -m "feat(macos): list displays with identity, rotation and physical size"
```

---

### Task 4: `awp-macos` – nastavení a čtení pozadí

**Files:**
- Create: `crates/awp-macos/src/wallpaper.rs`, `crates/awp-macos/tests/wallpaper.rs`
- Modify: `crates/awp-macos/src/lib.rs`, `crates/awp-macos/examples/awp-probe.rs`

**Interfaces:**
- Consumes: `MacError`, `MainThreadMarker` (Task 3).
- Produces:
  - `pub fn set_wallpaper(mtm: MainThreadMarker, system_id: u32, image: &Path) -> Result<(), MacError>`
    – bez změny měřítka (`NSWorkspaceDesktopImageScalingKey` = `NSImageScaleNone`,
    `NSWorkspaceDesktopImageAllowClippingKey` = `false`)
  - `pub fn current_wallpaper(mtm: MainThreadMarker, system_id: u32) -> Result<Option<PathBuf>, MacError>`

- [ ] **Step 1: Napiš padající testy `crates/awp-macos/tests/wallpaper.rs`** (`harness = false`, celý obsah za `#[cfg(target_os = "macos")]` a prázdné `main` pro jiné OS, jako v Tasku 3)

```rust
fn set_wallpaper_missing_file_is_error(mtm: MainThreadMarker) {
    let id = displays(mtm).unwrap()[0].system_id;
    let err = set_wallpaper(mtm, id, Path::new("/neexistuje/obrazek.png")).unwrap_err();
    assert!(matches!(err, MacError::FileNotReadable(_)));
}
fn set_wallpaper_unknown_display_is_error(mtm: MainThreadMarker) {
    let img = std::env::temp_dir().join("awp-test.png");
    std::fs::write(&img, include_bytes!("fixtures/1x1.png")).unwrap();
    let err = set_wallpaper(mtm, 0xFFFF_FFF0, &img).unwrap_err();
    assert!(matches!(err, MacError::DisplayNotFound(0xFFFF_FFF0)));
}
fn current_wallpaper_reads_every_display(mtm: MainThreadMarker) {
    for d in displays(mtm).unwrap() {
        current_wallpaper(mtm, d.system_id).unwrap();
    }
}
fn main() {
    let mtm = MainThreadMarker::new().expect("hlavní vlákno");
    set_wallpaper_missing_file_is_error(mtm);
    set_wallpaper_unknown_display_is_error(mtm);
    current_wallpaper_reads_every_display(mtm);
    println!("ok");
}
```

`tests/fixtures/1x1.png`: platný PNG 1×1 (vygeneruj jednou, commitni). Testy pozadí nemění;
skutečné nastavení se ověřuje ručně přes probe (Step 5), aby `cargo test` neměnil pozadí
vývojáři ani CI.

- [ ] **Step 2: Spusť testy, musí selhat**

Run: `cargo test -p awp-macos --test wallpaper`
Expected: chyba překladu.

- [ ] **Step 3: Implementuj v `crates/awp-macos/src/wallpaper.rs`**

Pořadí kontrol: soubor (`std::fs::File::open` musí uspět, jinak `FileNotReadable`) → `NSScreen`
podle `NSScreenNumber` (jinak `DisplayNotFound`) →
`NSWorkspace::sharedWorkspace().setDesktopImageURL_forScreen_options_error` (chyba →
`MacError::Api` s `localizedDescription`). `current_wallpaper` přes `desktopImageURLForScreen`.

- [ ] **Step 4: Spusť testy, musí projít**

Run: `cargo test -p awp-macos --test wallpaper`
Expected: `ok`.

- [ ] **Step 5: `awp-probe set` a `awp-probe current`**

`set <system_id> <soubor>` a `current` (vypíše `system_id`, jméno a cestu pozadí každého displeje).

Run: `cargo run -p awp-macos --example awp-probe -- current`, pak `set` libovolného obrázku na
jeden displej a znovu `current`.
Expected: změní se pozadí jen zvoleného displeje a `current` ukáže novou cestu.

- [ ] **Step 6: Kontroly a commit**

Run: `cargo xtask check` → `všechny kontroly prošly`.

```bash
git add -A && git commit -m "feat(macos): set and read wallpaper of a single display"
```

---

### Task 5: `awp-macos` – hlídání událostí systému

**Files:**
- Create: `crates/awp-macos/src/events.rs`
- Modify: `crates/awp-macos/src/lib.rs`, `crates/awp-macos/examples/awp-probe.rs`

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SystemEvent { DisplaysChanged, SpaceChanged, Woke }`
  - `pub struct Watcher` – drží registrace; `Drop` je zruší
  - `pub fn watch(mtm: MainThreadMarker, handler: impl Fn(SystemEvent) + 'static) -> Watcher`
  - `pub fn run_main_loop(mtm: MainThreadMarker) -> !` – jen pro probe; aplikace bude mít
    vlastní smyčku Tauri

Zdroje událostí: `DisplaysChanged` z `CGDisplayRegisterReconfigurationCallback` (jedna událost
za každé volání s příznakem jiným než `kCGDisplayBeginConfigurationFlag`; slučování událostí do
ustálené sestavy řeší až plán automatického přepínání), `SpaceChanged` z
`NSWorkspaceActiveSpaceDidChangeNotification`, `Woke` z `NSWorkspaceDidWakeNotification`
(obojí přes `NSWorkspace::sharedWorkspace().notificationCenter()`).

- [ ] **Step 1: Implementuj `watch`, `Watcher` a `run_main_loop`**

Automatický test není možný (události vyvolává člověk); ověření je Step 3 a Task 6.
`run_main_loop`: `NSApplication::sharedApplication(mtm)` s politikou `Accessory` a `run()`, aby
se doručovaly notifikace `NSWorkspace` stejně jako později v aplikaci.

- [ ] **Step 2: `awp-probe watch`**

Vypisuje řádky `HH:MM:SS.mmm <Událost>` (např. `14:03:12.418 DisplaysChanged`) do ukončení Ctrl+C.

- [ ] **Step 3: Ruční ověření**

Run: `cargo run -p awp-macos --example awp-probe -- watch`, pak přepni plochu (Ctrl+→),
v Nastavení → Monitory změň rozlišení jednoho monitoru a vrať ho.
Expected: řádky `SpaceChanged` a nejméně jeden `DisplaysChanged`.

- [ ] **Step 4: Kontroly a commit**

Run: `cargo xtask check` → `všechny kontroly prošly`.

```bash
git add -A && git commit -m "feat(macos): watch display changes, space switches and wake"
```

---

### Task 6: Ověření na skutečné sestavě a zápis výsledků

Vyžaduje autora u počítače: zavírání notebooku, otáčení monitoru, víc ploch. Implementátor
připraví postup, autor ho provede a nahlásí výsledky.

**Files:**
- Create: `docs/macos-overeni.md`
- Modify: `docs/testing-sestavy.md`, případně `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`

- [ ] **Step 1: Připrav `docs/macos-overeni.md`** s tabulkou bodů (Postup / Očekávání /
Skutečnost / Dopad na návrh):

1. `list` se všemi třemi displeji: identity, `builtin` u notebooku, rozumné `physical_mm`
   (24" FullHD ≈ 531×299 mm).
2. Jeden 24" otočený na výšku v Nastavení: `rotation` = R90 nebo R270, `pixel_size` 1080×1920,
   `physical_mm` na výšku.
3. Zrcadlení dvou displejů: `mirror_of` vyplněné u zrcadleného.
4. `set` na každý displej zvlášť: mění se jen zvolený.
5. **Plochy**: po `set` přepnout na jinou plochu – má jiná plocha nové pozadí? Má ho jiná plocha
   na druhém monitoru? Platí to i s „Zobrazovat na všech plochách“ v Nastavení → Tapeta?
6. **Opakované nastavení po přepnutí plochy**: při běžícím `watch` přepnout plochu a hned
   `set` – trvá to bez viditelného problému, kolik bliká?
7. Zavření a otevření notebooku s běžícím `watch`: kolik `DisplaysChanged` přijde a jak
   dlouho trvá, než je sestava ustálená (podklad pro 2 s ustálení ze spec 7.6).
8. Uspání a probuzení: přijde `Woke`, nezmizí pozadí?
9. Odpojení a připojení monitoru: vrátí macOS výchozí pozadí?
10. Stejný soubor nastavený podruhé po přepsání obsahu: zobrazí macOS nový obsah? (spec 7.5
    předpokládá, že ne.)

- [ ] **Step 2: Autor provede body a výsledky se zapíšou do tabulky**

- [ ] **Step 3: Dopady do návrhu**

Pro každý bod, kde skutečnost neodpovídá spec (7.2, 7.5, 7.6), uprav spec a uveď to v sekci
„Dopad na návrh“. Body, které půjdou opakovat při každém vydání, přenes do
`docs/testing-sestavy.md` jako kontrolní body *Když … pak …*.

- [ ] **Step 4: Commit**

```bash
git add -A && git commit -m "docs: macOS layer verification results"
```

---

### Task 7: GitHub repozitář a nástěnka

**Před každým krokem se zeptej autora** – zakládá veřejné věci pod jeho účtem.

- [ ] **Step 1:** Navrhni `gh repo create malcoolm/awp-trimmer --public --source . --push`
(veřejný, aby kolegové stahovali Releases bez přihlášení) a po souhlasu proveď.
- [ ] **Step 2:** Po souhlasu založ GitHub Project „AWP Trimmer“ se stavy a poli jako
v pidtrackeru (`docs/proces.md`) a štítky z tabulky Štítky; doplň odkaz do `docs/proces.md`.
- [ ] **Step 3:** Ověř, že na GitHubu proběhl workflow Kontroly na všech OS (`gh run list`) a je zelený.
- [ ] **Step 4:** Commit odkazu na nástěnku a push.

```bash
git add docs/proces.md && git commit -m "docs: link GitHub Project board" && git push
```
