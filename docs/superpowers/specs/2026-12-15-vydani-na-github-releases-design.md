# Vydání na GitHub Releases (story #12) – návrh

Podklad: hlavní návrh kap. 7.10 (Release, riziko firemní správy Maců), `docs/proces.md` kap. 5
(Konec sprintu). Navazuje na aplikaci v liště (#9) a přenastavování pozadí (#10, #11).

## Záměr

Kolega si stáhne AWP Trimmer z GitHub Releases, jednou ho povolí a spustí, bez Rustu
a sestavování ze zdrojů. Vydání musí být pro autora jeden opakovatelný krok (anotovaný tag),
aby šlo vydávat i během sprintu (`docs/proces.md`). Podpis Developer ID a notarizace se mají dát
doplnit později bez přestavby (rozhodnutí uživatele: začít nepodepsaně).

## Cíle, hranice, anti-cíle

- `cargo xtask dist` sestaví `AWP Trimmer.app` s ad-hoc podpisem v zipu.
- Push anotovaného tagu `vX.Y.Z` → workflow na macOS runneru sestaví zip a připojí ho ke GitHub
  Release s poznámkami z textu tagu.
- README: stažení, jednorázové povolení, známá omezení. `docs/proces.md` odpovídá workflow.
- **Jen Apple Silicon** (`aarch64-apple-darwin`), macOS 14+ (rozhodnutí uživatele 2026-12-15:
  kolegové nemají Macy s Intelem).
- Mimo rozsah: DMG, automatické aktualizace, Developer ID podpis a notarizace (jen příprava),
  spouštění po přihlášení (#13).
- Anti-cíl: vydání, které jde ze zdrojů sestavit jen ručně nebo jinak než v CI; zip, ve kterém
  je podpis rozbitý (aplikace by na Apple Silicon nešla spustit vůbec).

## Přístupy

1. **Bundler Tauri** (`cargo tauri build --bundles app`): oficiální, Info.plist, ikona
   i notarizace hotové; ale nový nástroj `tauri-cli` (instalace v CI i lokálně) a podpis
   uvnitř sestavení, který by se kvůli oddělenému kroku musel vypínat.
2. **`cargo xtask dist` složí `.app` sám** – **zvoleno (uživatel 2026-12-15)**: žádný nový
   nástroj, odpovídá `cargo xtask dev` (přímo `cargo`, bez Tauri CLI), kroky jsou testovatelné
   jako seznam příkazů (stejně jako `check` a `dev`), podpis je samostatný krok. Cena: vlastní
   Info.plist a převod ikony (pár desítek řádků).

## Návrh (odsouhlaseno 2026-12-15)

### `cargo xtask dist` (jen macOS, jinde skončí chybou jako `dev`)

1. **UI:** `trunk build --release --locked` v `crates/ui`.
2. **Aplikace:** `cargo build --release --locked --target aarch64-apple-darwin -p awp-trimmer
   --features custom-protocol`. Crate `crates/app` dostane feature
   `custom-protocol = ["tauri/custom-protocol"]` (konvence Tauri 2: bez ní běží aplikace ve
   vývojovém režimu). Cíl `aarch64-apple-darwin` se přidá do `rust-toolchain.toml`.
3. **Složení `target/dist/AWP Trimmer.app`:**
   - `Contents/MacOS/awp-trimmer` (binárka z kroku 2),
   - `Contents/Resources/AppIcon.icns` z `crates/app/icons/icon.png` (512 px) přes `sips`
     a `iconutil` (sada 16–512 px včetně @2x do 512),
   - `Contents/Info.plist`: `CFBundleName`/`CFBundleDisplayName` „AWP Trimmer“,
     `CFBundleIdentifier` `cz.malcoolm.awp-trimmer` (jako `tauri.conf.json`),
     `CFBundleExecutable` `awp-trimmer`, `CFBundleIconFile` `AppIcon`,
     `CFBundleShortVersionString` a `CFBundleVersion` = verze workspace, `CFBundlePackageType`
     `APPL`, `LSMinimumSystemVersion` `14.0`, `LSUIElement` `true` (bez ikony v Docku už od
     spuštění; aplikace si navíc nastavuje Accessory sama), `NSHighResolutionCapable` `true`.
   - Před složením se starý `target/dist` smaže, aby v zipu nezůstaly zbytky.
4. **Podpis (samostatný krok):** `codesign --force --sign <identita> --timestamp=none
   "AWP Trimmer.app"`, identita z proměnné prostředí `AWP_SIGN_IDENTITY`, výchozí `-` (ad-hoc).
   Pak `codesign --verify --strict` jako kontrola. Developer ID později = nastavit proměnnou
   (+ `--options runtime --timestamp`) a přidat krok notarizace před balením.
5. **Balení:** `ditto -c -k --keepParent "AWP Trimmer.app" AWP-Trimmer-<verze>-arm64.zip`
   v `target/dist/` (`ditto` zachová podpis a atributy; běžný `zip` je smí rozbít).
6. Na konci vypíše cestu k zipu.

Verze: `env!("CARGO_PKG_VERSION")` v xtasku (xtask i aplikace mají `version.workspace`).
Zvýšení verze na 0.2.0 je samostatný krok vydání (`docs/proces.md`), ne součást kódu story.

### Workflow `.github/workflows/release.yml`

- Spouštěč: push tagu `v*`; `permissions: contents: write` jen pro tento job; `macos-latest`
  (Apple Silicon runner).
- Kroky jobu vydání: checkout; `git fetch --force --tags` (checkout jinak nemusí mít objekt anotovaného
  tagu); kontrola, že tag je anotovaný, má neprázdný text a že `vX.Y.Z` = `v` + verze workspace (jinak chyba);
  Rust z `rust-toolchain.toml`; `trunk@0.22.2` přes stejnou akci jako kontroly;
  `cargo xtask dist`; poznámky k vydání z textu tagu
  (`git tag -l --format='%(contents)' "$TAG"`) do souboru; `gh release create "$TAG" <zip>
  --title "AWP Trimmer X.Y.Z" --notes-file <soubor>`.
- **Brána kontrol** *(volba návrhu, po kontrole stavitelem)*: první job zavolá `checks.yml`
  (`workflow_call` s `ref` = tag; pro to už je připravený), job se zipem a Release na něm
  závisí (`needs`). Špatně umístěný tag tak nevydá nezkontrolované sestavení.
- **Prázdné poznámky** *(volba návrhu)*: lehký tag nebo anotovaný tag s prázdným textem
  workflow ukončí chybou před sestavením; Release bez poznámek nevznikne.

### README

Sekce „Instalace“ nahoře (místo „zatím není co instalovat“): stažení zipu z Releases, rozbalení,
přesun do Aplikace, první spuštění → macOS ho zablokuje → Nastavení systému → Soukromí
a zabezpečení → „Přesto otevřít“ (od macOS 15 jediná cesta; Ctrl+klik → Otevřít už nestačí).
Co verze umí (lišta, sestava, automatické pozadí) a že řezy zatím vznikají jen nástrojem
`awp-probe` ze zdrojů (knihovna a editor přijdou později). Známá omezení: nepodepsaná aplikace,
jen Apple Silicon a macOS 14+, firemně spravované Macy ji mohou blokovat (pak hlásit).
Vývojářská část nově zmíní `cargo xtask dist`.

### `docs/proces.md`, kap. 5

Postup vydání podle workflow: zvýšit `version` v `[workspace.package]`, commit, push, zelené
kontroly; `git tag -a vX.Y.Z` s poznámkami (příkaz), `git push origin vX.Y.Z`; zkontrolovat
Release (zip, poznámky) a stáhnout ho.

### Testy a ověření

- Jednotkové testy xtasku: seznam kroků `dist` (pořadí, argumenty, výchozí identita `-`
  a identita z proměnné), obsah Info.plist (verze, identifikátor, `LSUIElement`,
  `LSMinimumSystemVersion`), název zipu. Testy běží na všech OS (jen generují data).
- Ruční ověření (`docs/testing-sestavy.md`, nová sekce): `cargo xtask dist` lokálně
  (`codesign --verify`, spuštění zipu po rozbalení); vydání **v0.2.0** (minor: lišta
  a automatické pozadí jsou nové funkce); stažení z Release na jiném Macu nebo aspoň pod jiným
  uživatelem, povolení podle README, aplikace v liště, okno ukazuje UI (vložené v binárce).
  Vytvoření tagu a Release je veřejný krok – před ním souhlas uživatele.

## Na stavitelovi

Struktura kódu v xtasku (modul `dist`, generování Info.plist), přesná podoba kroku převodu
ikony, jak testovat `AWP_SIGN_IDENTITY` bez sahání na globální prostředí (parametr funkce),
zda mít `release.yml` i s `workflow_dispatch` pro zkušební sestavení bez Release (artefakt).
