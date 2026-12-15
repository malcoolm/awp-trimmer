# Vydání na GitHub Releases – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo xtask dist` sestaví ad-hoc podepsanou `AWP Trimmer.app` (Apple Silicon) v zipu
a push anotovaného tagu `vX.Y.Z` ji po zelených kontrolách vydá na GitHub Releases (story #12).

**Architecture:** Nový modul `xtask/src/dist.rs` s čistými funkcemi (kroky příkazů, Info.plist,
název zipu, identita podpisu) testovanými na všech OS a funkcí `run` (jen macOS), která kroky
provede a `.app` složí. `Step` v `main.rs` přejde na vlastněné řetězce, aby nesl cesty a verzi.
Workflow `release.yml` zavolá `checks.yml` jako bránu a pak na macOS runneru `cargo xtask dist`
a `gh release create`.

**Tech Stack:** Rust 1.100.1 (edice 2024), `anyhow`, `clap`; macOS nástroje `sips`, `iconutil`,
`codesign`, `ditto`; GitHub Actions, `gh`.

**Spec:** `docs/superpowers/specs/2026-12-15-vydani-na-github-releases-design.md` (hlavní návrh
kap. 7.10). Story: https://github.com/malcoolm/awp-trimmer/issues/12

## Global Constraints

- `xtask` se sestaví a projde testy na Linuxu, Windows i macOS: čisté funkce `dist.rs` nesmí
  volat macOS nástroje; `cargo xtask dist` mimo macOS skončí chybou „cargo xtask dist je jen pro
  macOS“. Cesty přes `Path::join`.
- Jen `aarch64-apple-darwin`, `LSMinimumSystemVersion` `14.0`, identifikátor
  `cz.malcoolm.awp-trimmer`, název aplikace „AWP Trimmer“, binárka `awp-trimmer`, zip
  `AWP-Trimmer-<verze>-arm64.zip` v `target/dist/`, verze = `env!("CARGO_PKG_VERSION")`.
- Podpis je samostatný krok: identita z `AWP_SIGN_IDENTITY`, výchozí `-`.
- Zip vždy přes `ditto -c -k --keepParent` (zachová podpis).
- Clippy `-D warnings`, `cargo deny check`; `cargo xtask check` končí „všechny kontroly prošly“.
- Texty a dokumentace česky; commity anglicky s `(#12)`, poslední `(closes #12)`; práce na `main`;
  commit končí prázdným řádkem a `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Akce v workflow připnuté na SHA jako v `os-checks.yml` (stejné verze `rust-cache`,
  `install-action`, `trunk@0.22.2`); `permissions: {}` nahoře, `contents: write` jen u jobu vydání.

## Review Focus

1. Release build bez vloženého UI (chybějící `custom-protocol`) by okno ukázal prázdné – ruční bod
   „okno ukazuje UI“ ve spuštěné aplikaci ze zipu (Task 1 krok 5, Task 3).
2. Zip z běžného `zip` nebo podpis před doplněním souborů rozbije podpis – test pořadí kroků
   `dist_steps_order` a `codesign --verify --strict` jako krok (Task 1).
3. Starý obsah `target/dist` v zipu – `run` maže `target/dist` před složením; ruční kontrola
   obsahu zipu (`unzip -l`) v Tasku 1 krok 5.
4. Tag neodpovídá verzi, lehký tag nebo prázdný text – workflow skončí chybou před sestavením
   (Task 2; ověří se na prvním vydání a čtením skriptu v review).
5. Feature `custom-protocol` odkazující na závislost jen pro macOS nesmí rozbít `cargo` na
   Linuxu/Windows – `cargo xtask check` lokálně + workflow „Kontroly na všech OS“ po pushi.

---

### Task 1: `cargo xtask dist`

**Files:**
- Modify: `xtask/src/main.rs` (`Step` na vlastněné řetězce, příkaz `Dist`, `run_steps`)
- Create: `xtask/src/dist.rs`
- Modify: `crates/app/Cargo.toml` (`[features] custom-protocol = ["tauri/custom-protocol"]`)
- Modify: `rust-toolchain.toml` (`targets` + `"aarch64-apple-darwin"`)
- Modify: `README.md` (vývojářská část: `cargo xtask dist`)

**Interfaces:**
- `Step { program: String, args: Vec<String>, dir: PathBuf }` (dir relativní ke kořeni, prázdná
  = kořen) s konstruktorem `Step::new(program: &str, args: &[&str], dir: &str)`; existující
  testy `check_steps_*`, `dev_steps_*` upravit jen na nový konstruktor, obsah kroků beze změny.
- `dist.rs` (vše `pub(crate)`):
  - `const TARGET: &str = "aarch64-apple-darwin"`, `const APP_NAME: &str = "AWP Trimmer"`,
    `const BINARY: &str = "awp-trimmer"`, `const BUNDLE_ID: &str = "cz.malcoolm.awp-trimmer"`.
  - `fn build_steps() -> Vec<Step>`: `trunk build --release --locked` v `crates/ui`;
    `cargo build --release --locked --target aarch64-apple-darwin -p awp-trimmer --features
    custom-protocol` v kořeni.
  - `fn icon_steps(png: &Path, iconset: &Path, icns: &Path) -> Vec<Step>`: pro velikosti
    16, 32, 128, 256, 512 `sips -z N N <png> --out <iconset>/icon_NxN.png` a pro @2x (16→32,
    32→64, 128→256, 256→512) `icon_NxN@2x.png`; pak `iconutil -c icns <iconset> -o <icns>`.
  - `fn sign_steps(app: &Path, identity: &str) -> Vec<Step>`: `codesign --force --sign
    <identity> --timestamp=none <app>`, pak `codesign --verify --strict --verbose=2 <app>`.
  - `fn zip_step(dist_dir: &Path, zip: &str) -> Step`: `ditto -c -k --keepParent "AWP
    Trimmer.app" <zip>` v `dist_dir`.
  - `fn sign_identity(var: Option<String>) -> String`: `None` nebo prázdná → `"-"`.
  - `fn zip_name(version: &str) -> String` → `AWP-Trimmer-{version}-arm64.zip`.
  - `fn info_plist(version: &str) -> String`: XML plist (hlavička `<?xml …?>` + DOCTYPE
    Apple) s klíči ze specu: `CFBundleName`, `CFBundleDisplayName`, `CFBundleIdentifier`,
    `CFBundleExecutable`, `CFBundleIconFile` (`AppIcon`), `CFBundlePackageType` (`APPL`),
    `CFBundleShortVersionString`, `CFBundleVersion`, `CFBundleInfoDictionaryVersion` (`6.0`),
    `LSMinimumSystemVersion` (`14.0`), `LSUIElement` (`<true/>`), `NSHighResolutionCapable`
    (`<true/>`).
  - `fn run() -> anyhow::Result<()>` (jen macOS): `build_steps` → smazat a vytvořit
    `target/dist/AWP Trimmer.app/Contents/{MacOS,Resources}` → zkopírovat
    `target/aarch64-apple-darwin/release/awp-trimmer` → zapsat Info.plist → `icon_steps`
    (iconset v `target/dist/AppIcon.iconset`, smazat po převodu) → `sign_steps` s
    `sign_identity(env::var("AWP_SIGN_IDENTITY").ok())` → `zip_step` → vypsat
    „hotovo: target/dist/<zip>“.
- `main.rs`: `Cmd::Dist` s doc komentářem „Zip s ad-hoc podepsanou aplikací pro GitHub Release
  (jen macOS, Apple Silicon).“; mimo macOS `bail!("cargo xtask dist je jen pro macOS")`.

- [ ] **Step 1: Napiš padající testy** v `dist.rs`:
  - `zip_name_has_version_and_arch`: `zip_name("0.2.0") == "AWP-Trimmer-0.2.0-arm64.zip"`.
  - `sign_identity_defaults_to_adhoc`: `None` → `"-"`, `Some("")` → `"-"`,
    `Some("Developer ID Application: X")` → totéž.
  - `info_plist_keys`: obsahuje `<key>CFBundleIdentifier</key>\n\t<string>cz.malcoolm.awp-trimmer</string>`
    (nebo ekvivalent bez závislosti na odsazení – test hledá dvojici klíč/hodnota po odstranění
    bílých znaků mezi tagy), verzi `0.2.0` u `CFBundleShortVersionString` i `CFBundleVersion`,
    `LSUIElement` + `<true/>`, `LSMinimumSystemVersion` + `14.0`, `CFBundleExecutable` +
    `awp-trimmer`, začíná `<?xml`.
  - `build_steps_release_arm64`: přesně dva kroky dle Interfaces (program, argumenty, dir).
  - `icon_steps_sizes`: 9 kroků `sips` (5 základních + 4 @2x) s názvy souborů dle Interfaces
    a poslední `iconutil -c icns`.
  - `sign_steps_sign_then_verify`: dva kroky, identita přesně předaná.
  - `dist_steps_order`: helper `fn command_order() -> Vec<&'static str>` v `dist.rs` vrací
    pořadí fází `["build", "assemble", "icon", "sign", "zip"]`, které `run` skutečně používá
    (run iteruje přes tento seznam) – test ověří, že `sign` je po `icon` a `assemble` a před `zip`.
- [ ] **Step 2: Ověř, že padají** – `cargo test -p xtask` → chyba překladu (modul/funkce chybí).
- [ ] **Step 3: Implementuj** podle Interfaces; `Step` na vlastněné řetězce; feature
  `custom-protocol` v `crates/app/Cargo.toml` (komentář česky: vloží UI do binárky, používá ji
  `cargo xtask dist`); cíl v `rust-toolchain.toml`; README vývojářská část.
- [ ] **Step 4: Ověř testy** – `cargo test -p xtask` zelené; `cargo xtask check` → „všechny
  kontroly prošly“.
- [ ] **Step 5: Ověř sestavení na Macu** – `cargo xtask dist` doběhne a vypíše zip;
  `codesign -dv "target/dist/AWP Trimmer.app"` hlásí `Signature=adhoc`; `unzip -l` zipu obsahuje
  jen `AWP Trimmer.app/...` (MacOS/awp-trimmer, Info.plist, Resources/AppIcon.icns,
  _CodeSignature); `plutil -lint` Info.plist OK. Zip rozbal do dočasné složky, aplikaci spusť
  `open`, ověř proces a ukonči ho podle PID (aplikace nastaví pozadí známé sestavy – to je
  v pořádku). Do reportu zapiš, zda log neobsahuje chyby. Okno vizuálně neověříš – uveď to
  jako bod pro ruční ověření.
- [ ] **Step 6: Commit** `feat(xtask): dist command building ad-hoc signed app zip (#12)`

### Task 2: Workflow vydání a dokumentace

**Files:**
- Create: `.github/workflows/release.yml`
- Modify: `README.md` (sekce „Instalace“ nahoře místo „zatím není co instalovat“)
- Modify: `docs/proces.md` (kap. 5 Konec sprintu, krok 3)
- Modify: `docs/testing-sestavy.md` (nová sekce „Vydání (story #12)“)

**Interfaces:**
- Consumes: `cargo xtask dist`, `target/dist/AWP-Trimmer-<verze>-arm64.zip` (Task 1);
  `checks.yml` (`workflow_call`, vstup `ref`).
- `release.yml`:
  - `name: Vydání`; `on: push: tags: ["v*"]`; `permissions: {}`.
  - Job `checks`: `uses: ./.github/workflows/checks.yml`, `with: ref: ${{ github.ref }}`,
    `permissions: contents: read`.
  - Job `release`: `needs: checks`, `runs-on: macos-latest`, `permissions: contents: write`.
    Kroky: checkout; `git fetch --force --tags`; krok „Tag a verze“ (bash, `set -euo
    pipefail`): `TAG=${GITHUB_REF_NAME}`; `git cat-file -t "$TAG"` musí být `tag` (jinak
    `::error::` „tag musí být anotovaný“ a exit 1); verze z `cargo metadata --no-deps
    --format-version 1` (`awp-trimmer` → `version`) a `TAG == v$VERSION` (jinak chyba s oběma
    hodnotami); text `git tag -l --format='%(contents)' "$TAG"` do `$RUNNER_TEMP/notes.md`,
    prázdný (jen bílé znaky) → chyba; `VERSION` do `$GITHUB_ENV`. Pak Rust
    (`rustup toolchain install`), `rust-cache`, `install-action` s `trunk@0.22.2`,
    `cargo xtask dist`, a `gh release create "$GITHUB_REF_NAME"
    "target/dist/AWP-Trimmer-${VERSION}-arm64.zip" --title "AWP Trimmer ${VERSION}"
    --notes-file "$RUNNER_TEMP/notes.md"` s `GH_TOKEN: ${{ github.token }}`.
  - Komentář nahoře česky: co workflow dělá a že podpis Developer ID se doplní nastavením
    `AWP_SIGN_IDENTITY` (+ notarizace) v kroku dist.
- README „Instalace“: stažení zipu z https://github.com/malcoolm/awp-trimmer/releases, rozbalení,
  přesun „AWP Trimmer“ do Aplikace, první spuštění → zablokování → Nastavení systému → Soukromí
  a zabezpečení → „Přesto otevřít“ (od macOS 15 jediná cesta), potvrdit heslem; aplikace je
  v liště (bez ikony v Docku). Co verze umí a že řezy zatím vznikají jen `awp-probe` ze zdrojů.
  „Známá omezení“: nepodepsaná (ad-hoc) aplikace, jen Apple Silicon, macOS 14+, firemně
  spravované Macy ji mohou blokovat – nahlásit jako issue. Řádek „Stav“ upravit.
- `docs/proces.md` kap. 5 krok 3 rozepsat: commit se zvýšenou `version` v `[workspace.package]`
  pushnout a počkat na zelené kontroly; `git tag -a vX.Y.Z -m "<poznámky>"` (nebo editor),
  `git push origin vX.Y.Z`; workflow „Vydání“ znovu spustí kontroly, sestaví zip a vytvoří
  Release; tag musí být anotovaný s neprázdným textem a odpovídat verzi; zkontrolovat Release
  (zip, poznámky) a zip stáhnout.
- `docs/testing-sestavy.md` sekce „Vydání (story #12)“ (sloupec Výsledek prázdný):
  1. `cargo xtask dist` → zip v `target/dist/`, `codesign -dv` hlásí adhoc;
  2. push anotovaného tagu → workflow „Vydání“ projde, Release má zip a poznámky z tagu;
  3. stažení zipu prohlížečem na jiném Macu (nebo pod jiným uživatelem), rozbalení, přesun do
     Aplikace, spuštění → macOS zablokuje;
  4. povolení v Soukromí a zabezpečení → „Přesto otevřít“ → aplikace je v liště, ikona
     v Docku není;
  5. Otevřít AWP Trimmer → okno ukazuje sestavu (UI vložené v binárce);
  6. další spuštění už bez dotazu.

- [ ] **Step 1: Napiš `release.yml`** podle Interfaces; ověř syntaxi YAML
  (`python3 -c 'import yaml,sys; yaml.safe_load(open(sys.argv[1]))' .github/workflows/release.yml`
  pokud je PyYAML, jinak `ruby -ryaml -e 'YAML.load_file(ARGV[0])'`) a pokud je k dispozici
  `actionlint`, i jím. Skript kroku „Tag a verze“ vyzkoušej lokálně: v dočasném klonu repozitáře
  vytvoř lehký tag, anotovaný s prázdným textem, anotovaný se špatnou verzí a správný
  `v0.1.0` – první tři skončí chybou, poslední ne (výstup do reportu; tagy nepushuj).
- [ ] **Step 2: README, `docs/proces.md`, `docs/testing-sestavy.md`** podle Interfaces.
- [ ] **Step 3: Ověř** – `cargo xtask check` → „všechny kontroly prošly“.
- [ ] **Step 4: Commit** `ci: release workflow publishing app zip on version tags (#12)`

### Task 3: Vydání v0.2.0 a ověření

- [ ] Commit `chore: bump version to 0.2.0 (#12)` (`[workspace.package] version`, `Cargo.lock`),
  push, zelené kontroly – **push a tag jen se souhlasem uživatele**.
- [ ] Anotovaný tag `v0.2.0` s poznámkami ze story #9–#12, push tagu; workflow „Vydání“ projde.
- [ ] Uživatel projde body sekce „Vydání (story #12)“; výsledky zapsat, commit
  `docs: release verified on another Mac (closes #12)`.
