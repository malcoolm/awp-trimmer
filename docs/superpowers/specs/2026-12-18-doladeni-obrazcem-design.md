# Doladění rozmístění zkušebním obrazcem – návrh (story #30)

Datum: 2026-12-18. Navazuje na `2026-12-17-rozmisteni-displeju-design.md` (varianta C),
`2026-12-17-rozestaveni-v-okne-design.md` (stůl v okně, #28) a
`2026-12-18-ramecky-a-polohy-v-mm-design.md` (#29). Doplňuje spec
`2026-12-11-awp-trimmer-design.md` kap. 7.8.

## Záměr a proč

Kdo nechce nic měřit, doladí rozmístění od oka přímo na monitorech. Na všech displejích se
přes celou plochu zobrazí zkušební obrazec, který leží na „virtuálním stole“ v mm podle
aktuálního rozmístění: čáry pokračují za rámečky. Uživatel posouvá obrazec na vybraném
displeji šipkami, dokud čáry přes rámečky plynule nenavazují, a potvrdí. Rozmístění se
uloží, obrázek se znovu nakrájí a nastaví jako pozadí.

## Rozhodnutí uživatele (2026-12-18)

- **Displej se vybírá kliknutím** (varianta a). Zamítnuto b) Tab dokola a c) obojí.
- **Šipka posune obrazec na vybraném displeji** (varianta 1): ↑ posune čáry na displeji
  nahoru. V rozmístění se displej posune opačně (↑ = displej o krok dolů). Uživatel se dívá
  na čáry a táhne je tam, kam patří. Zamítnuto 2) šipka posune displej jako na stole v okně
  (čáry by šly opačně, než kam je chce dostat).
- **Stav doladění drží aplikace v Rustu** (varianta A, viz Zvažované varianty).
- Z kritérií story: šipka 1 mm, se Shiftem 10 mm; potvrzení rozmístění uloží, znovu nakrájí
  a nastaví pozadí; zrušení (Esc) nic nezmění.
- Ověření ze spiku (komentář v #30): okno bez rámečku přes `frame` displeje, nad ostatními
  okny, pokryje celý displej a dostává klávesy. Okna musí jít ukončit z klávesnice.

## Volby návrhu (Claude, uživatel je může změnit)

- Doladění se spouští tlačítkem **„Doladit obrazcem“** v řádku ovládání pod stolem (vedle
  „Podle systému“ a „Použít“). Je aktivní za stejných podmínek jako tažení: sestava má
  obrázek a nekrájí se.
- Doladění **začíná z rozmístění, které právě ukazuje stůl**, včetně neuložené úpravy.
- **Enter potvrdí, Esc zruší**, v kterémkoli okně doladění.
- **Překryv**: překrývající se displeje mají obrazec s červeným nádechem a u nápovědy text
  „Displeje se překrývají“. Enter pak nic neuloží, doladění pokračuje.
- Na začátku **není vybraný žádný displej**. Šipky bez výběru nic nedělají a nápověda říká
  „Klikněte na displej, který chcete posunout“.
- Na každém displeji je malý panel s jeho názvem a ovládáním: „Klikněte na displej ·
  šipky posunou obrazec (Shift po 10 mm) · Enter uloží · Esc zruší“. Na vybraném displeji
  panel ukazuje posun od začátku doladění, např. „posunuto o x +3 mm, y −1 mm“ (ve smyslu
  obrazce). Vybraný displej má výrazný modrý okraj podél hrany obrazovky.
- **Obrazec je pevně spojený se stolem.** Posun displeje mění jen to, co ukazuje tento
  displej; obrazec na ostatních displejích se nehne. Proto se během doladění rozmístění
  **nenormalizuje** (souřadnice stolu z začátku doladění platí po celou dobu) a normalizuje
  se až při potvrzení.
- **Podoba obrazce** (vše v mm na stole, vykreslené na `<canvas>`):
  - jemná mřížka po 50 mm,
  - výrazné úhlopříčky „X“ přes obrys displejů na začátku doladění,
  - soustředné kružnice po 100 mm se středem uprostřed tohoto obrysu.
  Mřížka je periodická a sama by nerozlišila posun o celou periodu; úhlopříčky a kružnice
  jsou neperiodické, takže posun o 50 nebo 100 mm je vidět.
- Když se během doladění změní sestava (jiný klíč) nebo `frame` některého displeje (změna
  rozlišení či uspořádání), aplikace doladění **sama zruší** (okna zavře, nic neuloží).
  Okna by jinak neseděla na displejích.
- Když potvrzení selže (např. mezitím začalo krájení z menu), okna zůstanou otevřená a
  panel ukáže chybu; Esc pak doladění ukončí.
- Po otevření dostane fokus okno na displeji, kde je hlavní okno, takže Esc a Enter fungují
  hned bez kliknutí (upřesněno po kontrole návrhu).
- Doladění jde zahájit i z rozmístění, které se překrývá; Enter je blokovaný, dokud
  překryv trvá. Šipky posouvají přesně o 1 / 10 mm, bez přichytávání. Enter beze změny
  nakrájí stejně jako „Použít“ (upřesněno po kontrole návrhu).

## Cíle

1. „Doladit obrazcem“ otevře na každém displeji sestavy okno přes celou plochu se
   zkušebním obrazcem vykresleným podle aktuálního rozmístění.
2. Kliknutím se vybere displej; šipka posune obrazec na něm o 1 mm (Shift 10 mm) a obrazec
   se hned překreslí.
3. Enter (bez překryvu) okna zavře, rozmístění uloží, nakrájí a nastaví pozadí stejnou
   cestou jako „Použít“ (`start_recut`). Esc okna zavře a nic nezmění.
4. Změna sestavy během doladění doladění zruší.

## Ne-cíle

- Oprava fyzické velikosti displeje. Obrazec ukáže chybu polohy, ne velikosti: když monitor
  hlásí špatnou velikost v mm, čáry nebudou navazovat v žádné poloze. Zadání úhlopříčky je
  jiná story.
- Výběr displeje Tabem, ovládání myší (tažení obrazce).
- Otáčení displeje a změna jeho velikosti v doladění.
- Posun/zoom obrázku (#19); obrazec místo obrázku nelze přepnout na náhled pozadí.

## Anti-cíle

- Okna doladění, která nejde zavřít z klávesnice, nebo zůstanou viset po změně sestavy.
- Uložení rozmístění bez Enteru; Esc nebo zrušení změnou sestavy cokoli změní.
- Obrazec, který neodpovídá krájení: displej v okně doladění musí ukazovat přesně svůj
  obdélník v mm z rozmístění, které se potvrzením uloží.
- Posun jednoho displeje pohne obrazcem na ostatních.

## Zvažované varianty

| Varianta | Pro | Proti |
|---|---|---|
| **A) Stav doladění v Rustu** *(zvoleno)* | Jeden zdroj pravdy; logika posunu a výběru jako čisté funkce v `awp-core` s testy; aplikace ruší doladění při změně sestavy tam, kde ji zjišťuje (`watch::refresh`) | Nové příkazy a událost v `crates/app` |
| B) Stav drží hlavní okno | Méně kódu v Rustu | Hlavní okno musí žít; logika v předávání událostí mezi webovými okny se hůř testuje; změnu sestavy uprostřed doladění nezachytí spolehlivě |
| C) Nativní okna kreslená v `awp-macos` | Bez webview | Hodně nového `unsafe`; spike ukázal, že Tauri okna stačí |

## Návrh

### Jádro (`awp-core`, testované na všech OS)

Nový modul (např. `tuning`), čisté funkce a typy:

- `Tuning { key: String, layout: PhysicalLayout, start: PhysicalLayout, selected:
  Option<usize> }`: sestava, rozmístění během doladění (nenormalizované), rozmístění na
  začátku (pro posun od začátku a pevné prvky obrazce) a vybraný displej.
- `Tuning::select(index)`: vybere displej (mimo rozsah nic).
- `Tuning::nudge_pattern(dx, dy)`: posune **obrazec** na vybraném displeji o `(dx, dy)` mm
  (x doprava, y dolů), tedy displej v rozmístění o `(-dx, -dy)`. Bez výběru nic.
- `Tuning::offset(index) -> (f64, f64)`: posun obrazce od začátku doladění (pro panel).
- `Tuning::confirmable() -> Result<PhysicalLayout, ..>`: normalizované rozmístění, nebo
  chyba při překryvu (`arrange::overlaps`).
- `TuningView` (serializovatelný pohled pro okna): klíč, názvy, rozmístění, výběr,
  překrývající se displeje, posun od začátku pro každý displej, obrys na začátku doladění
  (pro úhlopříčky a kružnice), případná chyba potvrzení.
- Geometrie obrazce: pro obdélník displeje v mm vrátí čáry mřížky, úhlopříčky a kružnice,
  které ho protínají (v mm na stole). Okno je jen převede na px. Přesné rozhraní (úsečky
  oříznuté na displej, nebo nekonečné čáry a oříznutí canvasem) je na implementaci.

### Aplikace (`crates/app`)

- Stav `TuningState(Mutex<Option<Tuning>>)`.
- `zahajit_doladeni(key, layout)`: v hlavním vlákně přečte displeje, ověří klíč
  (`apply_check`), že nekrájí (`CutState`) a že doladění už neběží; uloží `Tuning` a pro
  každý displej sestavy (v pořadí `setup.displays`, stejné jako `layout.displays`) otevře
  okno `doladeni-{i}` bez rámečku, bez stínu, neměnné velikosti, nad ostatními okny, přes
  `frame` displeje (jako spike). Zrcadlená skupina je jeden člen sestavy, okno se otevře
  přes `frame` jejího displeje.
- Vedle `Tuning` si aplikace pamatuje `frame` displejů při zahájení, aby je
  `watch::refresh` mohl porovnat.
- `stav_doladeni() -> Option<TuningView>`, `doladeni_vybrat(index)`,
  `doladeni_posun(dx, dy)` (krok už v mm, Shift počítá okno), `doladeni_potvrdit()`,
  `doladeni_zrusit()`. Každá změna pošle všem oknům událost `doladeni-zmeneno`.
- `doladeni_potvrdit`: když `confirmable` vrátí chybu, nic neuloží a doladění pokračuje.
  Jinak ověří klíč proti právě připojené sestavě a zavolá `start_recut` s normalizovaným
  rozmístěním. Při úspěchu stav vyprázdní a okna zavře (`destroy`). Chyba se uloží do
  `TuningView` a okna ji ukážou.
- `doladeni_zrusit` i zrušení po změně sestavy: stav vyprázdní a okna zavře.
- `watch::refresh`: když doladění běží a klíč sestavy nebo `frame` některého displeje se
  liší od stavu při zahájení, doladění zruší.
- Obsluha `CloseRequested` v `run` dnes skrývá **každé** okno; musí se omezit na hlavní
  okno (`main`), okna doladění se zavírají doopravdy.
- Oprávnění (`capabilities`): okna `doladeni-*` potřebují `core:default` (příkazy
  a události) jako `main`.

### Okno doladění (`crates/ui`, Leptos)

- Stejný balík jako hlavní okno; podle označení okna (`doladeni-{i}`, z Tauri) nebo
  parametru v adrese se připojí komponenta doladění místo `App` (volba na implementaci).
- Načte `stav_doladeni`, poslouchá `doladeni-zmeneno` a překreslí `<canvas>` přes celé
  okno: měřítko px/mm zvlášť pro x a y z velikosti okna a obdélníku displeje v mm
  (`innerWidth / rect.width`), vykreslení v rozlišení `devicePixelRatio`.
- Kliknutí → `doladeni_vybrat(i)`. Šipky (s `preventDefault`) → `doladeni_posun` s krokem
  1 mm, Shift 10 mm, ve směru šipky. Enter → `doladeni_potvrdit`, Esc → `doladeni_zrusit`.
- Panel s nápovědou, název displeje, posun od začátku, „Displeje se překrývají“, chyba
  potvrzení. Modrý okraj vybraného displeje, červený nádech u překryvu.

### Hlavní okno

- Tlačítko „Doladit obrazcem“ volá `zahajit_doladeni(key, normalized(layout()))`; chybu
  ukáže jako dnes chybu „Použít“.
- Po potvrzení přijde `krajeni-zmeneno` a `sestava-zmenena` jako po „Použít“; neuložená
  úprava se zahodí, protože se změnilo uložené rozmístění (`LayoutEdit::continue_from`).
  Po zrušení zůstane úprava v okně, jaká byla.

### Hlavní spec a testování

- Kap. 7.8: doladění obrazcem (tlačítko, ovládání, okna přes displeje).
- `docs/testing-sestavy.md`: sekce „Doladění zkušebním obrazcem (story #30)“ s kroky podle
  kritérií; ověření na domácí sestavě (notebook + iPad přes Sidecar) a po Novém roce na
  sestavě 2× 24" + notebook, kterou kritérium jmenuje. Do té doby story zůstává rozpracovaná.

## Rizika

- Okno nad ostatními nemusí překrýt horní lištu systému. Poloha obrazce tím netrpí (okno
  leží přes celý `frame`), jen horní pruh obrazce není vidět. Ověří se na sestavě.
- Fokus u aplikace bez ikony v Docku (`Accessory`): kliknutí do okna doladění musí dát
  oknu klávesy. Spike to potvrdil; ověří se i po otevření z hlavního okna.

## Ponecháno na implementaci

- Přesné rozhraní geometrie obrazce a jeho barvy (čitelné na světlém i tmavém, doporučeno
  tmavé pozadí se světlými čarami).
- Jak se v `ui` rozliší okno doladění od hlavního okna.
- Rozdělení kódu mezi `crates/app/src/mac` (nový modul pro doladění) a `awp-core`.
