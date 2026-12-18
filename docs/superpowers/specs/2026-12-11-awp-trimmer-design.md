# AWP Trimmer – návrh

Datum: 2026-12-11
Stav: návrh ke schválení

## 1. Záměr a proč

Utilita pro macOS, která nakrájí širokoúhlý wallpaper na části pro jednotlivé monitory tak,
aby obrázek přes všechny monitory plynule navazoval, a nakrájené části sama nastaví jako
pozadí správných monitorů.

Vznikla pro autorovu sestavu (dva 24" FullHD monitory vedle sebe nahoře, pod nimi občas
otevřený displej notebooku), ale má sloužit i kolegům s jinými sestavami, například
32:9 monitor vedle FullHD monitoru otočeného na výšku (9:16). Žádná konkrétní sestava není
výchozí ani privilegovaná.

Wallpapery se střídají občas, proto aplikace drží knihovnu obrázků. Sestava se mění během
dne (notebook otevřený / zavřený), proto aplikace změnu sama pozná a pozadí přenastaví.
Aplikace má být jednoduchá a graficky atraktivní.

## 2. Cíle

- **Libovolná sestava**: libovolný počet monitorů, rozlišení, poměry stran, hustoty pixelů
  (Retina i ne-Retina), otočení (0°, 90°, 180°, 270°) a vzájemné rozmístění.
- **Plynulé navázání**: v souvislém režimu se řeže podle fyzické velikosti displejů
  (milimetry), ne podle pixelů, takže obrázek sedí i přes hranu monitorů s různou hustotou.
  Mezery za rámečky jdou nastavit, aby obrázek „pokračoval za rámečkem“.
- **Volba pro každý displej**: displej je buď součástí souvislého obrázku, nebo má vlastní
  pozadí (vlastní obrázek z knihovny s vlastním výřezem).
- **Sestavy**: aplikace si každou kombinaci monitorů pamatuje jako samostatnou sestavu se
  svým rozložením, volbami a výřezy.
- **Automatické přepnutí**: při změně sestavy (připojení/odpojení monitoru, otevření/zavření
  notebooku, probuzení) aplikace nastaví pozadí uložená pro novou sestavu. Pro neznámou
  sestavu nabídne nastavení.
- **Knihovna**: obrázky přidané přetažením nebo výběrem souboru se zkopírují do aplikace;
  mřížka náhledů; výřez (posun + zoom) se pamatuje pro každou dvojici obrázek × sestava.
  Pro novou dvojici aplikace navrhne výřez sama (vystředěný, co největší).
- **Upozornění na nízké rozlišení**, když by obrázek byl na některém displeji zvětšený.
- **Běh v horní liště** (menu bar), bez ikony v Docku, se spouštěním po přihlášení.
- **Distribuce kolegům** jako nepodepsaná aplikace přes GitHub Releases.

### Úspěch znamená

Kolega s libovolnou sestavou stáhne aplikaci, jednou ji povolí, přetáhne do ní obrázek,
v náhledu vidí, jak padne na jeho monitory, klikne na Použít a do minuty má hotovo. Když
zavře nebo otevře notebook, pozadí se přenastaví samo bez jeho zásahu.

## 3. Ne-cíle (první verze)

- Automatické střídání wallpaperů v čase (slideshow). Stačí položka „Náhodný obrázek
  z knihovny“ v menu lišty.
- Stahování obrázků z internetu, online zdroje, synchronizace knihovny mezi počítači.
- Úpravy obrázků (barvy, filtry, retuš).
- Video a dynamické (HEIC s denní dobou) wallpapery.
- Windows a Linux jako cílové platformy aplikace.
- Podepsání a notarizace Applem (připravit tak, aby šlo doplnit později).
- Různá pozadí na různých plochách (Spaces); všechny plochy mají pozadí aktuální sestavy.

## 4. Anti-cíle (neúspěch, i kdyby to „fungovalo“)

- Obrázek na hraně monitorů viditelně nesedí (posun, skok v měřítku).
- Aplikace po změně sestavy nastaví špatné pozadí, nebo se zacyklí v přenastavování.
- Aplikace na pozadí znatelně zatěžuje CPU nebo baterii.
- Originál obrázku se ztratí nebo změní.
- Nastavení je pro kolegu složité: musí ručně zadávat rozměry, rozlišení nebo pořadí monitorů,
  které systém zná.

## 5. Postup – zvažované varianty

| Varianta | Pro | Proti |
|---|---|---|
| **A) Rust + Tauri, frontend v Leptosu** *(zvoleno)* | Grafika v HTML/CSS a Leptosu je snadná a známá z pidtrackeru; proces, `xtask`, clippy, `cargo deny` se převezmou; výpočet řezů je čistá testovatelná knihovna | Aplikace ~10–15 MB, uvnitř WebView; macOS API z Rustu vyžaduje `unsafe` |
| B) Rust s nativním GUI (egui / iced / Slint) | Jeden binární soubor bez webu | Atraktivní vzhled je výrazně pracnější, výsledek obvykle nepůsobí jako Mac aplikace |
| C) Swift + SwiftUI | Nejnativnější, nejmenší, nejjednodušší přístup k systému | Opouští Rust a celý proces z pidtrackeru; vyžaduje plné Xcode |

Hybrid (UI ve Swiftu, výpočty v Rustu) byl vyřazen: složitost obou světů bez jasného zisku.

Uživatel zvolil **A**. Swift ani Xcode nejsou potřeba.

## 6. Rozhodnutí uživatele

- Rust + Tauri + Leptos (2026-12-11).
- Souvislý obrázek / vlastní pozadí volitelně pro každý displej.
- Automatické rozpoznání změny sestavy a přenastavení pozadí.
- Knihovna obrázků; automatické střídání se nedělá.
- Libovolné sestavy, nástroj pro kolegy.
- Distribuce: nepodepsaná verze na GitHub Releases.
- Víc ploch (Spaces): pozadí se znovu nastaví při přepnutí plochy.
- Proces vývoje převzatý z projektu pidtracker (`../pidtracker/docs/proces.md`).

## 7. Návrh

### 7.1 Struktura (cargo workspace)

| Crate | Obsah | Platforma |
|---|---|---|
| `crates/awp-core` | Model displejů a sestav, fyzické rozložení (mm), výpočet výřezů a řezů, identita sestavy. Bez I/O kromě práce s obrázky. | Všechny OS, plně testovaný |
| `crates/awp-macos` | Seznam displejů a jejich vlastnosti, hlídání změn sestavy, nastavení pozadí pro konkrétní displej. **Jediné místo, kde je povolené `unsafe`.** | Jen macOS (na jiných OS se nepřekládá nebo je prázdný) |
| `crates/app` | Tauri aplikace: ikona v liště, okno, příkazy pro frontend, ukládání stavu, knihovna | macOS |
| `crates/ui` | Frontend v Leptosu (CSR), sestavení přes Trunk | WASM |
| `xtask` | `check`, `dev`, `dist` (zip `.app` pro Release) | Všechny OS |

Společná pravidla z pidtrackeru: `unsafe_code = "forbid"` ve workspace (výjimka jen
`awp-macos`, kde je každý `unsafe` blok s komentářem `// SAFETY:`), clippy `unwrap_used`,
`todo`, `dbg_macro`, `cargo deny`, zafixovaný toolchain v `rust-toolchain.toml`.

### 7.2 Model displeje

Pro každý aktivní displej aplikace zjistí ze systému:

- **identitu**: výrobce, model, sériové číslo (pro rozpoznání téhož monitoru po
  odpojení a připojení); příznak vestavěného displeje (notebook); jméno pro UI,
- **rozlišení v nativních pixelech** v aktuální orientaci (pro velikost výsledného obrázku),
- **polohu a velikost v systémovém uspořádání** (body, jak je to v Nastavení → Monitory),
- **otočení** (0/90/180/270°),
- **fyzickou velikost v mm**.

Fyzická velikost hlášená monitorem (EDID) bývá občas nesmyslná nebo nulová. V tom případě
ji aplikace odvodí z rozlišení a typické hustoty a uživatel ji může opravit zadáním
úhlopříčky v palcích.

### 7.3 Sestava a fyzické rozložení

- **Identita sestavy** = seřazená množina identit displejů **včetně otočení** každého
  displeje. Otočení mění poměr stran, takže uložené výřezy by nedávaly smysl; otočený
  monitor je proto jiná sestava. Dva stejné monitory bez sériového čísla se rozliší podle
  polohy v systémovém uspořádání. *(Volba návrhu.)*
- **Změny, které sestavu nemění** *(volba návrhu)*:
  - změna rozlišení nebo měřítka: fyzické rozložení v mm platí dál, řezy se jen znovu
    vyrenderují v novém nativním rozlišení,
  - přesunutí displejů v Nastavení → Monitory: pokud se změnilo, kdo s kým sousedí, aplikace
    fyzické rozložení znovu odvodí, pozadí znovu nastaví a v liště upozorní „Rozložení se
    změnilo – zkontrolovat“; drobný posun bez změny sousedství uložené rozložení nemění.
    Sousedství se kontroluje po každé změně sestavy, nejen po ručním přesunutí: macOS při
    změně rozlišení nebo měřítka umí displeje sám přerovnat tak, že spolu přestanou
    sousedit (`docs/macos-overeni.md` bod 13). **Rozhodnutí uživatele (2026-12-14).**
  - zrcadlení: zrcadlené displeje se berou jako jeden displej (ten, který systém hlásí jako
    hlavní ze zrcadlené skupiny).
- **Fyzické rozložení („virtuální stůl“ v mm)**: systémové uspořádání je v bodech a u
  displejů s různou hustotou neodpovídá fyzické realitě. Aplikace proto z něj odvodí
  výchozí fyzické rozložení: zachová, kdo s kým sousedí a jak jsou zarovnané, ale velikosti
  bere v mm. Mezera mezi sousedy je součet jejich přilehlých rámečků zadaných u monitoru;
  nezadaný rámeček je 7,5 mm, bez zadaných rámečků je tedy mezera 15 mm (#29,
  `2026-12-18-ramecky-a-polohy-v-mm-design.md`).
- **Rozmístění sestavy** = polohy svítících ploch displejů v mm; ukládá se u sestavy
  s uloženým sousedstvím, ze kterého vzniklo, a krájí se podle něj. **Rozhodnutí uživatele
  (2026-12-17):** zadává se třemi způsoby – tažením displejů v okně (standardní postup, #28),
  doladěním od oka podle zkušebního obrazce na monitorech (#30) a přesnými čísly v mm
  (expertní volba, #29). Rámečky se ukládají u monitoru (platí v každé sestavě, kde monitor
  je, v orientaci panelu; podle otočení se převádějí) a slouží k výchozímu rozmístění nové
  sestavy i „Podle systému“; uložené rozmístění nemění a krájení je nepotřebuje.
- Když se změní sousedství (i když aplikace neběžela), rozmístění se odvodí znovu a obrázek
  se sám znovu nakrájí z kopie v knihovně; po změně rozlišení nebo měřítka platí rozmístění
  dál a obrázek se sám znovu nakrájí v novém rozlišení. Detail:
  `2026-12-17-rozmisteni-displeju-design.md`.
- Každý displej v sestavě má režim **souvislý obrázek** nebo **vlastní pozadí**.
- Sestava se ukládá s rozložením, režimy, přiřazeným obrázkem a výřezy.

### 7.4 Výřez a řezání

- **Souvislý režim**: obrázek leží na virtuálním stole s měřítkem a posunem (výřez). Pro
  každý souvislý displej se jeho obdélník v mm převede na obdélník ve zdrojových pixelech
  obrázku a ten se převzorkuje na nativní rozlišení displeje v aktuální orientaci (displej
  na výšku dostane obrázek na výšku). Mezery mezi displeji se z obrázku „vynechají“.
- **Vlastní pozadí**: obrázek se výřezem (posun + zoom) vyplní displej bez deformace.
- **Výchozí výřez**: co největší, vystředěný, celá souvislá oblast pokrytá obrázkem.
  Prázdné místo (obrázek nepokrývá displej) se nepovoluje.
- **Upozornění na rozlišení**: pokud by na některém displeji zdrojový pixel vycházel větší
  než pixel displeje (zvětšení), editor to u displeje vyznačí.
- Výřez se ukládá relativně k obrázku, aby nezávisel na rozlišení náhledu.
- Řezání v plném rozlišení běží v Rustu (`image`); UI pracuje se zmenšeným náhledem.

### 7.5 Nastavení pozadí

- Výsledné obrázky se ukládají do
  `~/Library/Application Support/awp-trimmer/rendered/<sestava>/`.
- Každé použití má nový název souboru (macOS si pozadí se stejnou cestou cachuje).
  Staré soubory téže sestavy se nemažou hned po nastavení, protože na ně dál odkazují
  plochy, kam se od změny ještě nepřepnulo. Vždy se nechá jedna předchozí generace; starší
  se smažou při dalším nastavení sestavy. **Rozhodnutí uživatele (2026-12-14)** podle
  ověření macOS vrstvy (`docs/macos-overeni.md`).
- Pozadí se nastaví pro každý displej zvlášť systémovým API se změnou měřítka vypnutou
  (obrázek už má přesně rozlišení displeje).
- **Plochy (Spaces)**: macOS nastavuje pozadí jen pro aktuální plochu displeje (ověřeno,
  `docs/macos-overeni.md` bod 5). Čtení aktuálního pozadí na externím displeji ukazuje
  novou plochu až s fokusem a notifikace o přepnutí plochy neříká, kterého displeje se
  týká, takže kontrolu „odpovídá pozadí sestavě?“ nejde udělat spolehlivě.
  **Rozhodnutí uživatele (2026-12-11, upřesněno 2026-12-14):** aplikace proto po každém
  přepnutí plochy nastaví hotové řezy znovu **všem** displejům, bez kontroly. Reaguje jen
  na systémovou notifikaci o přepnutí plochy (žádné dotazování), nic nerenderuje, jen
  nastavuje existující soubory. Krátké
  bliknutí starého pozadí na ploše, kam se od změny sestavy ještě nepřepnulo, je
  přijatelné. AppleScript ani zápis do systémového úložiště pozadí se nepoužívají.

### 7.6 Hlídání změny sestavy

- Aplikace naslouchá systémové notifikaci o změně konfigurace displejů a o probuzení.
- Po změně počká, než se sestava ustálí (zhruba 2 s bez dalších změn), pak určí identitu
  sestavy:
  - **známá sestava** → nastaví uložená pozadí (z hotových souborů, pokud existují,
    jinak je znovu vyrenderuje),
  - **neznámá sestava** → notifikace / položka v liště „Nová sestava – nastavit“; pozadí
    nemění.
- Po nastavení se aplikace nenechá znovu spustit vlastní změnou (žádné zacyklení).
- Pokud macOS po změně sestavy pozadí displeje zahodí (při ověření se to stalo jednou po
  zavření a otevření notebooku), tímto mechanismem se opraví. Události o změně přicházejí
  v jedné dávce během milisekund a displeje jsou hned čitelné, 2 s ustálení stačí s rezervou.
- V klidu aplikace nic nedělá (žádné periodické dotazování).

### 7.7 Knihovna a uložená data

- `~/Library/Application Support/awp-trimmer/`:
  - `library/` – kopie originálů (pojmenované obsahovým hashem, duplicity se nepřidají)
    a náhledy,
  - `state.json` – knihovna (metadata), sestavy s rozmístěním, rámečky monitorů
    (`monitors`, #29), výřezy, nastavení; zápis
    atomicky (dočasný soubor + přejmenování) a jen přes jednoho zapisovatele
    (`Store::update`: načti–uprav–ulož pod zámkem), aby se souběžné zápisy neztratily,
  - `rendered/` – výsledné řezy.
- Formáty vstupu: JPEG, PNG, WebP. HEIC později (nepodporuje ho Rust knihovna `image`).
- Smazání obrázku z knihovny smaže jeho kopii a výřezy; pokud je použitý v aktuální
  sestavě, aplikace se zeptá.

### 7.8 Uživatelské rozhraní

**Ikona v liště** (menu): název aktuální sestavy, Otevřít AWP Trimmer, Náhodný obrázek
z knihovny, Spouštět po přihlášení (zaškrtávací), O aplikaci AWP Trimmer (systémové okno se
jménem, verzí a autorem), Nahlásit chybu nebo nápad… (výběr formuláře v GitHub Issues
v prohlížeči; #31), Ukončit.

**Hlavní okno**:

```
┌───────────────┬─────────────────────────────────────────────┐
│ Knihovna      │  Sestava: 2× 24" + notebook        [Použít] │
│ ┌───┐ ┌───┐   │  ┌───────────────────────────────────────┐  │
│ │   │ │   │   │  │   ┌──────────┬──────────┐             │  │
│ └───┘ └───┘   │  │   │  24" L   │  24" P   │  ← obrázek  │  │
│ ┌───┐ ┌───┐   │  │   └────┬─────┴────┬─────┘    posun,   │  │
│ │   │ │ + │   │  │        │ notebook │          zoom     │  │
│ └───┘ └───┘   │  │        └──────────┘                   │  │
│               │  └───────────────────────────────────────┘  │
│               │  Displej: notebook  ◉ souvislý ○ vlastní    │
│               │  Rozmístění: tažením · obrazec · v mm       │
└───────────────┴─────────────────────────────────────────────┘
```

- Knihovna: mřížka náhledů, přetažení souborů do okna přidá obrázky.
- Editor: virtuální stůl v reálných proporcích, obrázek pod displeji, posun tažením a zoom
  kolečkem/gestem, displeje jdou přetáhnout (doladění fyzického rozložení), mimo displeje
  ztlumený obrázek. Výběr displeje ukáže jeho volby.
- **Rozmístění** displejů: tažení v okně (#28), doladění zkušebním obrazcem přes celé
  displeje (#30) a přesná čísla v mm včetně rámečků monitoru (#29); detail v jejich návrzích.
  Okno z #28 (mockup A, `2026-12-17-rozestaveni-v-okne-design.md`): stůl s displeji nad
  ovládáním, pod stolem poloha vybraného displeje, „Podle systému“ a „Použít“, tabulka
  displejů pod „Podrobnosti“; knihovna a posun/zoom obrázku přijdou s #19.
  Přesná čísla (#29): tabulka pod „Podrobnosti“ má u displeje polohu x, y v mm vůči
  vztažnému (největšímu) displeji, který je na 0, 0, a rámečky vlevo, vpravo, nahoře, dole.
  Poloha se chová jako tažení (uloží ji „Použít“), rámečky se uloží hned u monitoru.
  Doladění obrazcem (#30, `2026-12-18-doladeni-obrazcem-design.md`): tlačítko „Doladit
  obrazcem“ pod stolem otevře okna přes celé displeje se zkušebním obrazcem v mm. Displej se
  vybere kliknutím, šipka posune jeho obrazec o 1 mm (se Shiftem o 10 mm), Enter rozmístění
  uloží, nakrájí a nastaví pozadí, Esc doladění zruší. Změna sestavy doladění zruší.
- **Použít** vyrenderuje a nastaví pozadí.
- **Vizuální styl** (barvy, typografie, světlý/tmavý režim, animace) schvaluje autor nad
  mockupy. Plán má před implementací editoru a knihovny kontrolní bod „schválení mockupů“;
  `awp-core`, macOS vrstva a kostra aplikace na něm nezávisí a běží dřív.
- Jazyk UI a dokumentace: čeština (stejně jako pidtracker). *(Volba návrhu.)*

### 7.9 Rizika a pořadí

Nejvyšší riziko je macOS vrstva z Rustu. **První story je ověření (spike)** v `awp-macos`:

1. výpis displejů se všemi vlastnostmi z 7.2 včetně displeje otočeného na výšku a vestavěného
   displeje,
2. nastavení pozadí pro jeden konkrétní displej,
3. zachycení změny sestavy (zavření/otevření notebooku, odpojení monitoru),
4. chování nastavení pozadí vůči plochám (Spaces) a zachycení přepnutí plochy.

Další pořadí (volba návrhu): `awp-core` (model, rozložení, řezání s testy) → Tauri kostra
s lištou → knihovna → editor → automatické přepínání → release.

### 7.10 Proces a distribuce

- **Nejstarší podporovaný macOS: 14 Sonoma** *(volba návrhu)*. Od Sonomy se změnila
  správa pozadí, takže starší verze by znamenaly dvě cesty v nejrizikovější části. Spouštění
  po přihlášení přes `SMAppService` (macOS 13+).
- **Riziko firemní správy Maců (MDM)**: pokud kolegové mají Macy, které nepodepsané nebo
  ad-hoc podepsané aplikace blokují, nepodepsaná distribuce u nich selže. Rozhodnutí
  uživatele je začít nepodepsaně; pokud se to potvrdí, Developer ID podpis a notarizace se
  přesunou do nejbližšího vydání.

- Převzetí z pidtrackeru: `docs/proces.md` (GitHub issues + GitHub Project, sprinty, story
  s kritérii přijetí, Definition of Ready/Done), `CLAUDE.md`, `cargo xtask check`
  (clippy, `cargo deny`, testy), workflow pro kontroly, práce na `main`, commit zprávy
  anglicky (conventional commits s `(#n)`), dokumentace česky.
- Úprava pravidla „nevázat se na OS“: `awp-core` a `xtask` se kontrolují na všech OS;
  aplikace a `awp-macos` jen na macOS.
- Definition of Done místo „ověřeno na iPhonu“: ověřeno na reálné sestavě s víc monitory
  podle kontrolního seznamu `docs/testing-sestavy.md` (sestavy autora, kolegové hlásí
  ostatní).
- **Release**: tag `vX.Y.Z` → GitHub Actions na macOS runneru sestaví `.app`, podepíše ad-hoc
  (bez certifikátu, nutné pro spuštění na Apple Silicon), zabalí do zipu a připojí ke GitHub
  Release. README popíše jednorázové povolení v Nastavení → Soukromí a zabezpečení.
- Build připravený na pozdější doplnění Developer ID podpisu a notarizace (podepisování jako
  samostatný krok workflow).

## 8. Ponecháno na implementaci

- Konkrétní Rust crates pro macOS API (např. rodina `objc2-*`, `core-graphics`).
- Formát výsledných řezů (PNG vs. JPEG ve vysoké kvalitě) podle velikosti a kvality.
- Architektura sestavení (Apple Silicon / universal binary).
- Mechanismus spouštění po přihlášení (Tauri plugin autostart nebo systémové API).
- Přesné rozhraní mezi Tauri příkazy a Leptos frontendem.
- Výpočet výchozího fyzického rozložení ze systémového uspořádání (algoritmus sousedství a
  zarovnání), pokud splní cíl „bez ručního zadávání“ pro běžné sestavy.
