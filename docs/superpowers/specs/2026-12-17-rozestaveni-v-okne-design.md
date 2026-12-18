# Rozestavění displejů v okně – návrh (story #28)

Datum: 2026-12-17. Navazuje na `2026-12-17-rozmisteni-displeju-design.md` (#18: uložené
rozmístění, `recut`) a doplňuje spec `2026-12-11-awp-trimmer-design.md` kap. 7.8.

## Záměr a proč

Standardní cesta, jak běžný uživatel nastaví skutečné rozmístění displejů (varianta B
z epicu #14): v okně vidí displeje aktuální sestavy ve skutečných proporcích s obrázkem pod
nimi, přetáhne je tak, jak stojí na stole, a potvrdí. Obrázek pak přes rámečky plynule
pokračuje. Má být ve vánočním vydání 0.5.0 (do 23. 12.).

## Rozhodnutí uživatele (2026-12-17)

- **Obrázek pod displeji** (varianta B): zmenšený obrázek sestavy pod displeji, mimo displeje
  ztlumený; náhled ukazuje přesně výsledek krájení.
- **Rozvržení okna A** (mockup `rozmisteni-layout.html`): shora název sestavy a „Vybrat
  obrázek…“, pod tím stůl s displeji, pod stolem poloha vybraného displeje a tlačítka
  „Podle systému“ a „Použít“.
- **Překryv: volné tažení** – překryv se ukáže červeně a „Použít“ je neaktivní s vysvětlením
  „Displeje se překrývají“; displej jde přetáhnout přes jiný.
- **Přichytávání**: hrana nebo střed taženého displeje se do 3 mm přichytí k hraně nebo
  středu jiného displeje (vodorovně i svisle zvlášť).
- **Vykreslení HTML prvky** (ne canvas); **náhled obrázku v knihovně**.

## Volby návrhu (Claude, uživatel je může změnit)

- Náhled se přepočítává při každém posunu stejně jako krájení (výchozí výřez: co největší,
  vystředěný přes obrys displejů); když displej odtáhnu, obrázek se zmenší nebo posune.
  Vlastní posun/zoom obrázku je #19.
- Sestava bez obrázku: displeje šedé a **nejdou táhnout**, „Použít“ neaktivní s nápovědou
  „Nejdřív vyberte obrázek“. Rozmístění se ukládá jen krájením a výběr obrázku krájí podle
  uloženého (jinak odvozeného) rozmístění; úpravy na zkoušku by se tím ztratily
  (upřesněno po kontrole návrhu).
- Tabulka displejů se schová pod rozbalovací „Podrobnosti“ pod stolem.
- Se stisknutým ⌥ se nepřichytává. Šipky nepřichytávají (jemné doladění u hrany souseda).
- Neuložené úpravy žijí mimo znovu načítaný pohled na sestavu a přežijí události okna.
  Zahodí se, jen když se změní sestava (jiný `key`) nebo se uložené rozmístění, ze kterého
  úpravy vyšly, mezitím změnilo (automatické znovunakrájení po přerovnání v Nastavení);
  okno pak ukáže nové.
- „Použít“ je aktivní, když se rozmístění liší od uloženého nebo ještě není uložené
  (`saved: false`, např. sestavy z 0.4: odvozené rozmístění jde potvrdit beze změny),
  nic se nepřekrývá, sestava má obrázek a nekrájí se.
- Stůl ukazuje **celý náhled obrázku** ztlumený, umístěný podle výchozího výřezu (část
  obrázku mimo výřez přesahuje obrys displejů jako v mockupu A); velikost a okraje stolu se
  počítají z obrysu displejů i obrázku.
- Měřítko stolu se během tažení nemění, aby displej „neutíkal“ pod kurzorem. Výřez stolu se
  spočítá při načtení; po puštění displeje, posunu šipkou nebo „Podle systému“ zůstává stejný,
  dokud se do něj displeje i obrázek vejdou, a přepočítá se, jen když něco vyjede ven. Displej,
  se kterým uživatel nepohnul, tak na stole stojí (upřesněno při ověření na sestavě: dřív se
  stůl přepočítal po každém posunu a nepohnutý displej se posouval opačným směrem).

## Cíle

1. Okno ukáže displeje aktuální sestavy ve skutečných proporcích v uloženém (jinak odvozeném)
   rozmístění; otočené displeje na výšku; pod nimi náhled obrázku podle výchozího výřezu.
2. Tažení myší, výběr kliknutím, šipky 1 mm / Shift 10 mm, přichytávání 3 mm při tažení
   (bez ⌥).
3. Překryv červeně, „Použít“ neaktivní s textem „Displeje se překrývají“.
4. „Použít“ uloží rozmístění, znovu nakrájí (`recut(Some(..))`) a nastaví pozadí; výsledek
   ukazuje existující stav krájení v okně.
5. „Podle systému“ vrátí rozmístění odvozené ze systémového uspořádání (zatím neuložené, jako
   každá jiná úprava).

## Ne-cíle

- Přesná čísla v mm a rámečky (#29), zkušební obrazec (#30), posun/zoom obrázku (#19).
- Upozornění v liště „Rozložení se změnilo – zkontrolovat“: zůstává mimo; po změně sousedství
  se rozmístění odvodí a nakrájí samo (#18) a okno ho ukáže.
- Vlastní pozadí jednotlivých displejů (všechny displeje jsou souvislé).

## Anti-cíle

- Náhled, který neodpovídá výsledku krájení (jiný výřez, jiné měřítko displejů).
- Ztráta rozmístění: uložené se nikdy nepřepíše bez „Použít“.
- Seknuté tažení u velkých obrázků (originál se do okna neposílá).

## Zvažované varianty (vykreslení stolu)

| Varianta | Pro | Proti |
|---|---|---|
| **a) HTML prvky** *(zvoleno)* | Málo kódu v Leptosu; výběr, popisky, červený překryv a světlý/tmavý režim jsou CSS | Ruční výpočet poloh v px |
| b) Canvas | Plná kontrola vykreslení | Tažení, výběr a popisky ručně; víc práce a riziko pro Vánoce |

## Návrh

### Jádro (`awp-core`, testované na všech OS)

- **Úpravy rozmístění** (nový modul `arrange`), čisté funkce nad `PhysicalLayout` v mm:
  - `overlaps(layout) -> BTreeSet<SetupMember>`: členové, kteří se s někým překrývají
    (dotyk hranou není překryv; tolerance 0,01 mm).
  - `snap(layout, index, proposed: RectMm, tolerance_mm) -> RectMm`: přichycení hran
    a středů k ostatním displejům, osy x a y nezávisle, nejbližší kandidát v toleranci.
  - `normalized(layout) -> PhysicalLayout`: posun tak, aby nejmenší x i y byly 0 (invariant
    `PhysicalLayout`).
- **Ověření v `recut`**: `validate_layout` navíc odmítne překryv (`CutError::InvalidLayout`)
  a rozmístění před uložením normalizuje.
- **Náhled obrázku**: `library::preview(store, image: &str) -> Result<PathBuf, ..>` vrátí
  `library/nahledy/<název kopie bez přípony>.jpg`, delší strana nejvýš 1600 px, JPEG kvalita
  85; když chybí, vytvoří ho z kopie (atomicky jako kopie). Krájení ho vytvoří rovnou
  z dekódovaného obrázku; selhání náhledu krájení nezastaví (jen se vypíše).
- **Pohled pro okno** (`view`): `LayoutView { key, displays: Vec<LayoutDisplayView { member,
  name, rect }>, system: PhysicalLayout, saved: bool, image: Option<PixelSize> }` – rozmístění
  z `layout_for` (uložené, nebo odvozené), odvozené ze systému pro „Podle systému“, zda je
  uložené, a rozměr originálu pro výřez (`None` bez obrázku).

### Aplikace (`crates/app`)

- Příkaz `rozmisteni_sestavy() -> Result<LayoutView, String>` pro právě připojenou sestavu.
- Příkaz `nahled_obrazku() -> tauri::ipc::Response` s bajty JPEG náhledu (async, mimo hlavní
  vlákno; náhled se případně vytvoří). Okno z nich udělá Blob URL.
- Příkaz `pouzit_rozmisteni(key: String, layout: PhysicalLayout) -> Result<(), String>`:
  když `key` není aktuální sestava, chyba „sestava se mezitím změnila“; jinak `try_begin`
  a krájení stejnou cestou jako z okna (`spawn_cut` s `recut(Some(layout))`, chyba jako
  `CutStatus::Failed`). Během krájení chyba „krájení už běží“.
- Po krájení okno dostane `krajeni-zmeneno` a `sestava-zmenena` jako dnes a znovu načte
  rozmístění.

### Okno (`crates/ui`, Leptos)

- Stav úprav (rozmístění, výběr, `key` a výchozí uložené rozmístění) je signál mimo
  komponentu znovu vytvářenou při načtení sestavy (jako dnešní `selhani`).
- Komponenta stolu: celý náhled obrázku ztlumený podle výřezu, displeje jako absolutně
  umístěné prvky s výřezem náhledu jako pozadím (`background-size`/`-position` z
  `default_crop` a `source_rect`), popisek jména, vybraný modře, překrývající se červeně.
- Tažení přes pointer události (`pointerdown`/`move`/`up` s `setPointerCapture`), převod px→mm
  pevným měřítkem; po každém posunu `snap` (bez ⌥). Šipky na vybraném displeji (stůl má
  fokus), Shift ×10.
- Pod stolem: „{jméno}: x {x} mm · y {y} mm“ vybraného displeje (zaokrouhleno na mm; od #29 na desetiny
  a vůči vztažnému, největšímu displeji, viz `2026-12-18-ramecky-a-polohy-v-mm-design.md`), „Podle
  systému“, „Použít“ a případně „Displeje se překrývají“ / „Nejdřív vyberte obrázek“.
- „Podrobnosti“ (`<details>`) s dnešní tabulkou displejů.

## Ponecháno na implementaci

- Přesné CSS (barvy, okraje stolu), pokud odpovídá mockupu A a světlému i tmavému režimu.
- Okraj stolu kolem obrysu displejů (místo pro odtažení), výpočet měřítka.
- Rozdělení komponent v `ui` a pomocných funkcí px↔mm.

## Ověření

- Testy jádra: `overlaps`, `snap` (hrana, střed, mimo toleranci, obě osy), `normalized`,
  `recut` odmítne překryv, náhled (velikost, kešování, chybějící kopie), `LayoutView`
  (uložené / odvozené / bez obrázku).
- Na domácí sestavě (notebook + iPad přes Sidecar, případně Apple TV): kritéria #28 a sekce
  v `docs/testing-sestavy.md`; po Novém roce na sestavě s Delly.

## Upřesnění při implementaci (2026-12-17)

- `LayoutView` nese `names` (v pořadí displejů) a `layout: PhysicalLayout` místo seznamu
  `LayoutDisplayView`; obsah je stejný.
- `nahled_obrazku(key)` hledá obrázek podle klíče sestavy v `state.json`, aby běžel mimo
  hlavní vlákno; `rozmisteni_sestavy` a `pouzit_rozmisteni` čtou displeje přímo (synchronní
  příkazy běží v hlavním vlákně), takže okno nikdy nepracuje se zastaralou sestavou.
- Pravidla neuložených úprav jsou v jádře (`LayoutEdit::continue_from`, `for_view`)
  s testy; stůl úpravu použije jen pro tutéž sestavu se stejným počtem displejů.
- Rozměr obrázku pro výřez bere v potaz orientaci z EXIF (jako krájení); náhled zachová
  barevný profil.
- `recut` odmítne i rozmístění, jehož rozměry displejů neodpovídají sestavě.
- Sestava se smazanou kopií obrázku se v okně chová jako sestava bez obrázku („Nejdřív
  vyberte obrázek“): nápravou je vybrat obrázek znovu, stejně jako radí hláška
  znovunakrájení.
