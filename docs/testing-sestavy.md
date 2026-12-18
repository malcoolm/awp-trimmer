# Ověření na skutečné sestavě monitorů

Kontrolní body pro Definition of Done (`docs/proces.md`). Každý bod je ve tvaru
*Když … pak …* a ověřuje se na skutečné sestavě s více monitory.

## Sestavy

- **Autor**: dva 24" FullHD monitory vedle sebe nahoře, pod nimi displej notebooku (občas
  zavřený).
- **Autor doma**: notebook (Built-in Retina Display) a iPad přes Sidecar jako rozšířený
  displej (hlásí sériové číslo a fyzickou velikost 262,8 × 197 mm), případně Apple TV přes
  AirPlay jako třetí displej. Používá se, když sestava s Delly není k dispozici (svátky
  2026); kontrolní body ověřené jen doma se po návratu k Dellům projdou znovu.
- Ostatní sestavy hlásí kolegové v issue (pole „Sestava monitorů“).

## Kontrolní body

### Aplikace v liště (story #9)

Spuštění: `cargo xtask dev`. Ověřeno 2026-12-14 na sestavě autora (2× 24" + notebook).

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | spustím aplikaci | je v horní liště ikona AWP Trimmeru, v Docku ikona není (ani krátce neblikne) a aplikace v popředí nepřijde o fokus | OK (2026-12-14) |
| 2 | přepnu světlý a tmavý režim | ikona v liště je dobře vidět v obou (šablonová ikona) | OK (2026-12-14) |
| 3 | otevřu menu v liště | vidím název aktuální sestavy (neaktivní), Otevřít AWP Trimmer a Ukončit | OK (2026-12-14) |
| 4 | zvolím Otevřít AWP Trimmer | otevře se okno „AWP Trimmer“ s názvem sestavy a tabulkou displejů (název, rozlišení, otočení, velikost v mm, vestavěný) | OK (2026-12-14) |
| 5 | zavřu notebook (monitory zůstanou) | do ~2 s se v menu i v otevřeném okně změní název na sestavu bez notebooku | OK (2026-12-14) |
| 6 | notebook znovu otevřu | do ~2 s se vrátí název sestavy s notebookem | OK (2026-12-14) |
| 7 | odpojím jeden monitor a znovu ho připojím | název se změní a pak vrátí | OK (2026-12-14) |
| 8 | Mac uspím a probudím | název v menu odpovídá aktuální sestavě | OK (2026-12-14) |
| 9 | zavřu okno, změním sestavu a okno znovu otevřu | okno ukazuje novou sestavu | OK (2026-12-14) |
| 10 | okno zminimalizuji a zvolím Otevřít AWP Trimmer | okno se obnoví a dostane fokus | OK (2026-12-14) |
| 11 | zavřu okno | aplikace dál běží v liště | OK (2026-12-14) |
| 12 | zvolím Ukončit | aplikace skončí a ikona z lišty zmizí | OK (2026-12-14) |

### Pozadí po změně sestavy (story #10)

Příprava: `awp-probe slice <obrázek>` (release build) jednou se sestavou s notebookem a jednou
se zavřeným notebookem, nejlépe s různými obrázky, ať je změna vidět. Pak `cargo xtask dev`.
Řezy a `state.json` jsou v `~/Library/Application Support/awp-trimmer/`.
Ověřeno 2026-12-15 na sestavě autora (2× 24" + notebook).

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | spustím `awp-probe slice` pro aktuální sestavu | v úložišti je `state.json` se sestavou a `rendered/<klíč>/` s řezy, pozadí se nastaví | OK (2026-12-15) |
| 2 | spustím aplikaci | pozadí aktuální (známé) sestavy se nastaví hned; v logu jeden řádek o nastavení | OK (2026-12-15) |
| 3 | zavřu notebook (monitory zůstanou) | do ~2 s mají monitory řezy sestavy bez notebooku | OK (2026-12-15) |
| 4 | notebook znovu otevřu | do ~2 s mají všechny displeje řezy sestavy s notebookem | OK (2026-12-15) |
| 5 | odpojím jeden monitor a znovu ho připojím | po připojení se vrátí řezy původní sestavy | OK (2026-12-15) |
| 6 | Mac uspím a probudím | pozadí odpovídá aktuální sestavě | OK (2026-12-15) |
| 7 | po nastavení pozadí chvíli počkám | v logu nepřibude další obnovení (žádné zacyklení) | OK (2026-12-15) |
| 8 | vznikne neznámá sestava (např. jen jeden monitor nebo monitor otočený na výšku) | pozadí se nezmění; v menu je pod názvem „Nová sestava – nastavit“ | OK (2026-12-15) |
| 9 | zvolím „Nová sestava – nastavit“ | otevře se okno s nápovědou „Pro tuto sestavu zatím nejsou řezy…“ | OK (2026-12-15) |
| 10 | vrátím se ke známé sestavě | položka „Nová sestava – nastavit“ z menu zmizí, nápověda v okně také | OK (2026-12-15) |
| 11 | smažu jeden řez známé sestavy (konkrétní soubor podle `state.json`, ne nejnovější složku) a změním sestavu na ni | aplikace pozadí nenastaví: v logu chyba o chybějícím řezu, v menu „… – pozadí nejde nastavit“ a v okně důvod, aplikace běží; co zůstane vidět, určuje macOS podle plochy (viz poznámka) | OK (2026-12-15) |
| 12 | u neznámé sestavy s běžící aplikací spustím `awp-probe slice` a pak v menu zvolím Otevřít AWP Trimmer | okno i menu už sestavu berou jako známou (bez nápovědy a bez „Nová sestava – nastavit“) | OK (2026-12-15) |

Poznámka k bodu 11: macOS si pamatuje pozadí zvlášť pro každou plochu (Space) na každém
displeji a při zavření notebooku přesune jeho plochy na monitory. Když aplikace nic nenastaví,
ukáže každý displej obrázek, který měla jeho aktivní plocha naposledy – i různé obrázky
na různých monitorech. Nastavování na všech plochách řeší story #11.

## Pozadí na všech plochách (story #11)

Příprava: v Nastavení systému mají „Monitory samostatné plochy“ zapnuté, na každém Dellu jsou
aspoň 2 plochy, řezy obou sestav (s notebookem i bez) jsou nakrájené, běží `cargo xtask dev`.
Ověřeno 2026-12-15 na sestavě autora (2× 24" + notebook, každý Dell 2 plochy, notebook 2 plochy).

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | změním sestavu (zavřu notebook), pak přepnu na jinou plochu Dellu (Ctrl+→) | chvíli po přepnutí má plocha řezy aktuální sestavy, krátké bliknutí je přijatelné | OK (2026-12-15) |
| 2 | totéž udělám na druhém Dellu | stejný výsledek | OK (2026-12-15) |
| 3 | otevřu notebook a projdu plochy všech displejů | všude jsou řezy sestavy s notebookem | OK (2026-12-15) |
| 4 | otevřu aplikaci na celou obrazovku a zavřu ji | plocha pod ní má řezy aktuální sestavy | OK (2026-12-15) |
| 5 | přepínám plochy sem a tam | v logu nepřibývají řádky (úspěch se nevypisuje) | OK (2026-12-15) |
| 6 | vznikne neznámá sestava (odpojený Dell) a přepnu plochu | pozadí se nemění, log beze změny | OK (2026-12-15) |
| 7 | smažu řez známé sestavy (konkrétní soubor podle `state.json`), přepnu do ní a pak několikrát přepnu plochu | v logu je chyba jen jednou | OK (2026-12-15) |
| 8 | po bodu 7 obnovím řezy `awp-probe slice` a přepnu plochu | pozadí se nastaví | OK (2026-12-15) |
| 9 | zavřu a otevřu notebook (řezy obou sestav mají viditelně jiné obrázky) | po otevření na Dellech neblikne řez sestavy se zavřeným notebookem, v logu není řádek „pozadí displeje … nejde nastavit“ a je jen jeden řádek „pozadí sestavy … nastaveno“ (přepnutí plochy během ustálení se neprojeví) | OK (2026-12-15) |

Poznámky k ověření: v bodě 3 na plochách, kam se od změny sestavy ještě nepřepnulo, chvíli
zůstal starý obrázek a po přepnutí se vyměnil (přijatelné bliknutí). V bodě 6 je potřeba
odpojit Dell tak, aby zbylá sestava neměla řezy; známá sestava (notebook + druhý Dell) dostane
po přepnutí plochy svůj řez a log zůstane beze změny. V bodě 7 ukazují plochy po zavření víka
to, co si pamatuje macOS (viz poznámka u #10), aplikace nic nenastaví.

## Vydání (story #12)

Příprava: macOS s Apple Silicon, nainstalovaný Trunk, zvýšená `version`, zelené kontroly.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | spustím `cargo xtask dist` | v `target/dist/` je zip a `codesign -dv` na aplikaci hlásí adhoc | OK (2026-12-15) |
| 2 | pushnu anotovaný tag `vX.Y.Z` | workflow „Vydání“ projde, Release má zip a poznámky z tagu | OK (2026-12-15), v0.2.0 |
| 3 | stáhnu zip prohlížečem na jiném Macu (nebo pod jiným uživatelem), rozbalím, přesunu do Aplikací a spustím | macOS aplikaci zablokuje (do Výsledku zapsat, který případ a jaká verze macOS; nejlépe macOS 15+, kde je „Přesto otevřít“ jediná cesta) | OK (2026-12-15): macOS 27.3, druhý standardní uživatel na stejném Macu, Safari; zablokováno jako neověřená aplikace. Přesun do Aplikací vyžaduje heslo správce, bez něj aplikace běží i ze Stažených |
| 4 | povolím ji v Soukromí a zabezpečení → „Přesto otevřít“ | aplikace je v liště, ikona v Docku není | OK (2026-12-15): „Přesto otevřít“ vyžaduje heslo správce |
| 5 | v menu zvolím Otevřít AWP Trimmer | okno ukazuje sestavu | OK (2026-12-15): nový uživatel bez řezů, okno ukazuje nápovědu „Pro tuto sestavu zatím nejsou řezy“ |
| 6 | aplikaci ukončím a spustím znovu | spustí se bez dotazu | OK (2026-12-15) |

## Spouštění po přihlášení (story #13)

Příprava: aplikace z `cargo xtask dist` (zip rozbalený, aplikace přesunutá do Aplikací
a povolená). Spuštěná z Aplikací.
Ověřeno 2026-12-15 na Macu autora (macOS 27.3, účet správce), aplikace z `cargo xtask dist` 0.2.0.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | v menu zaškrtnu Spouštět po přihlášení | v Nastavení → Obecné → Přihlašovací položky (od macOS 15 „Přihlašovací položky a rozšíření“) → Otevřít po přihlášení je AWP Trimmer | OK (2026-12-15) |
| 2 | odhlásím se a přihlásím (nebo restartuji) | aplikace je sama v liště, pozadí sestavy je nastavené | OK (2026-12-15) |
| 3 | v Nastavení AWP Trimmer odeberu a pak najedu na ikonu v liště a otevřu menu | položka není zaškrtnutá | OK (2026-12-15) |
| 4 | volbu v menu odškrtnu, odhlásím se a přihlásím | aplikace se nespustí | OK (2026-12-15) |
| 5 | rozbalím zip ve Stažených, označím ho jako stažený (`xattr -w com.apple.quarantine '0081;00000000;Safari;' "AWP Trimmer.app"`), povolím a spustím bez přesunu; `ps -o comm= -p $(pgrep awp-trimmer)` musí obsahovat `AppTranslocation`, jinak je bod neprůkazný | položka je neaktivní „Spouštět po přihlášení (nejdřív přesuňte do Aplikací)“ | OK (2026-12-15): `ps` ukázal cestu v `AppTranslocation`; Gatekeeper nezablokoval, stejná aplikace už byla povolená dřív |
| 6 | spustím `cargo xtask dev` | položka je neaktivní „Spouštět po přihlášení (jen v sestavené aplikaci)“ | OK (2026-12-15) |

## Krájení v aplikaci (story #17)

Příprava: aplikace z `cargo xtask dist` (zip rozbalený a povolený). Úložiště aplikace
`~/Library/Application Support/awp-trimmer` (podadresáře `library/`, `rendered/`, soubor
`state.json`) nemažte, přejmenujte ho na `awp-trimmer.bak` (aplikace předtím neběží), aby
aktuální sestava A neměla řezy; po ověření aplikaci ukončete, nové úložiště smažte a `.bak`
vraťte. Potřeba jsou aspoň dva displeje (kvůli mezeře 15 mm), ideálně sestava autora 2× 24" +
notebook. Sestava A je aktuální sestava, sestava B je ta po zavření notebooku (nebo odpojení
monitoru). K dispozici: velký obrázek (aspoň ~6000 px na šířku, ideálně 12000 px a víc pro
bod 13), po jednom JPEG, PNG a WebP, malý obrázek (např. 800×600), soubor HEIC a textový
soubor přejmenovaný na `.jpg`.
Ověřeno 2026-12-16 na sestavě autora (DELL P2417H + DELL P2419H, notebook se zavřeným i otevřeným
víkem), macOS 27.3, aplikace z `cargo xtask dist` 0.3.0 (verze z `main` po story #17).

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | otevřu okno u sestavy A bez řezů | okno ukazuje „Pro tuto sestavu zatím nejsou řezy. Vyberte obrázek.“ a tlačítko „Vybrat obrázek…“ || OK (2026-12-16); tlačítko je malé a nevýrazné (podnět do backlogu) |
| 2 | v okně zvolím „Vybrat obrázek…“ a vyberu velký JPEG | tlačítko je během krájení neaktivní „Krájím…“, pak se pozadí nastaví na všech displejích a okno ukáže výsledek bez chyby a bez upozornění || OK (2026-12-16) |
| 3 | prohlédnu si pozadí na všech displejích | obraz plynule pokračuje přes rámečky monitorů s mezerou 15 mm, výřez je vystředěný a co největší (nezměněný poměr stran, žádné deformace) || OK (2026-12-16) |
| 4 | totéž zopakuji s PNG a s WebP | obojí se nakrájí a nastaví stejně jako JPEG v bodech 2 a 3 || OK (2026-12-16) (PNG; WebP neověřen – nebyl k dispozici soubor) |
| 5 | vyberu stejný obrázek podruhé | v `library/` je pořád jedna kopie tohoto obrázku (ne dvě) || OK (2026-12-16) |
| 6 | zavřu okno, v menu v liště zvolím „Vybrat obrázek…“ a vyberu jiný velký obrázek | okno zůstane zavřené, pozadí se změní na nový obrázek || OK (2026-12-16) |
| 7 | zavřu okno, z menu vyberu malý obrázek | pozadí se nastaví a okno se samo otevře s textem „Obrázek je pro displej {název} malý, zvětší se {x,y}×.“ || OK (2026-12-16) (oba Delly, zvětšení 4,9×) |
| 8 | v okně vyberu malý obrázek | pozadí se nastaví a okno zůstane otevřené a ukáže stejné upozornění || OK (2026-12-16) |
| 9 | vyberu soubor HEIC nebo textový soubor přejmenovaný na `.jpg` (z okna, pak z menu se zavřeným oknem) | okno ukáže (z menu se otevře) „Obrázek nejde nakrájet: {chyba}“, dosavadní pozadí zůstane a v `library/` ani `rendered/` nepřibude nic nového (vše nebo nic) || OK (2026-12-16): HEIC nejde v panelu vybrat (filtr jen JPEG/PNG/WebP); `text.jpg` → „Obrázek nejde nakrájet: nepodporovaný formát …“, úložiště beze změny |
| 10 | otevřu panel z okna a zruším ho | nic se nezmění, pozadí zůstane a tlačítko v okně je zase „Vybrat obrázek…“ || OK (2026-12-16) |
| 11 | totéž z menu | položka v menu je po zrušení zase aktivní „Vybrat obrázek…“ a okno se neotevře || OK (2026-12-16) |
| 12 | je v popředí jiná aplikace a v menu zvolím „Vybrat obrázek…“ | panel je navrchu před ostatními okny, je klíčové okno (titulek je aktivní) a psaní cesty nebo ⌘⇧G funguje (kurzor je v poli); aplikace se aktivuje (vpředu je panel, ne původní aplikace) || OK (2026-12-16) |
| 13 | je panel otevřený (z menu i z okna) a rozbalím menu v liště | menu reaguje, položka je neaktivní „Krájím…“, druhý klik na ni nic neotevře; i tlačítko v otevřeném okně je neaktivní „Krájím…“ || OK (2026-12-16) |
| 14 | nejdřív v sestavě A nakrájím jeden obrázek, pak zavřu notebook (sestava B) a v ní nakrájím jiný obrázek, nakonec notebook otevřu a znovu zavřu | po každé změně se pozadí přepne na řezy aktuální sestavy; totéž při odpojení a připojení monitoru || OK (2026-12-16) (zavření/otevření víka; odpojení monitoru přeskočeno) |
| 15 | smažu původní obrázek z disku a podívám se do `library/` | kopie obrázku v `library/` existuje a po změně sestavy a návratu se řezy znovu nastaví || OK (2026-12-16) |
| 16 | otevřu panel z menu, při otevřeném panelu změním sestavu (zavřu notebook) a vyberu obrázek | displeje se čtou až po výběru, takže se krájí pro novou sestavu B; okno bez upozornění, pozadí je nové || OK (2026-12-16) (s malým obrázkem: krájelo se pro sestavu A, okno s upozorněním) |
| 17 | vyberu co největší obrázek (12000 px a víc) a hned po potvrzení výběru odpojím monitor, aby se změnila sestava | (závod, může vyjít až po několika pokusech) okno ukáže „Obrázek je nakrájený pro sestavu …; nastaví se, až ji znovu připojíte.“ a po opětovném připojení se pozadí nastaví || OK (2026-12-16) (závod vyšel napoprvé s 45 MB PNG) |
| 18 | z vývojového stromu spustím `awp-probe slice <obrázek>` | pozadí se nastaví a v `library/` vznikne kopie obrázku || OK (2026-12-16) (nový obrázek → nová kopie v `library/`; obrázek už v knihovně se nekopíruje) |
| 19 | píšu v jiné aplikaci, okno AWP Trimmer je zavřené, z menu zvolím „Vybrat obrázek…“ a obrázek vyberu (bez upozornění), pak totéž a panel zruším | fokus se vrátí aplikaci, která byla v popředí předtím (psaní pokračuje v ní) || OK (2026-12-16) (po výběru i po zrušení) |

Poznámka: stav „Obrázek je nakrájený, ale pozadí nejde nastavit: {problém}“ jde ručně
vyvolat jen v krátkém okně mezi krájením a nastavením pozadí (smazání řezu, odpojení displeje
při nastavování), proto je ručně neověřitelný. Pokrývají ho testy v `crates/app/src/mac/cut.rs`
(`done_carries_problem_of_current_setup`, `done_when_displays_unreadable_reports_problem`,
`opens_window_on_problem`) a chybu nastavení pozadí v `awp-macos`/`awp-core`.

## Rozmístění displejů (story #18)

Příprava: aplikace 0.4.0 s nakrájenou sestavou autora (2× 24" + notebook), pak aplikace
z `cargo xtask dist` z `main` po story #18. Úložiště `~/Library/Application Support/awp-trimmer`
nechte, bod 1 ověřuje přechod ze 0.4.0. Log aplikace: spustit
`AWP Trimmer.app/Contents/MacOS/awp-trimmer` z Terminálu. Kritérium „změna rozmístění se
projeví“ ověří okno pro rozestavení (#28).
Ověřeno 2026-12-17 na domácí sestavě autora (notebook + iPad přes Sidecar; „Dell“ v bodech
nahradil iPad), macOS 27.3, aplikace z `cargo xtask dist` z `main` po story #18. Na sestavě
s Delly se body projdou znovu po Novém roce.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | spustím novou verzi nad úložištěm z 0.4.0 | každá známá sestava má pozadí, v logu není „obrázek se znovu nakrájí“ a `state.json` se načetl (žádná chyba v okně) || OK (2026-12-17): sestava notebook + iPad známá z 0.4.0, pozadí nastaveno bez znovunakrájení |
| 2 | v nové verzi nakrájím obrázek | záznam sestavy v `state.json` má pole `layout` (polohy displejů v mm a sousedství) || OK (2026-12-17): `layout` uložen, iPad 0–262,8 mm, notebook od 277,8 mm (mezera 15 mm) |
| 3 | v Nastavení → Monitory změním rozlišení jednoho Dellu | po ustálení log „změnilo se rozlišení, obrázek se znovu nakrájí“, okno krátce ukazuje „Krájím…“, pak je pozadí nastavené bez problému; `layout` v `state.json` je beze změny || OK (2026-12-17) po opravě: dřív se v logu a krátce v okně ukazovala chyba starých řezů, teď se během znovunakrájení nehlásí |
| 4 | při běžící aplikaci přesunu v Nastavení → Monitory notebook zpod Dellů vedle Dellů a pak zpátky | po každém přesunu log „změnilo se sousedství displejů, obrázek se znovu nakrájí“ a nové pozadí; krájení proběhne jen jednou na přesun || OK (2026-12-17): iPad vlevo → nad notebook → vlevo, jedno znovunakrájení na přesun |
| 5 | totéž přerovnání udělám při ukončené aplikaci a aplikaci spustím | po spuštění se obrázek znovu nakrájí a pozadí sedí || OK (2026-12-17): po spuštění „změnilo se sousedství displejů“ a nové pozadí |
| 6 | zavřu notebook (sestava jen s Delly) a otevřu ho zpět | každá sestava má své pozadí a svůj `layout`; po návratu se nic znovu nekrájí || OK (2026-12-17): odpojení a připojení Sidecar, bez znovunakrájení |
| 7 | smažu původní soubor obrázku a zopakuji bod 3 | znovunakrájení funguje z kopie v `library/` || OK (2026-12-17): znovunakrájení z `library/` u notebooku i iPadu |
| 8 | v okně vyberu velký obrázek (12000 px a víc) a během krájení změním rozlišení Dellu | po dokončení krájení log „sestava se zkontroluje znovu po jeho skončení“, pak „změnilo se rozlišení, obrázek se znovu nakrájí“ a pozadí sedí bez problému v okně || OK (2026-12-17): obrázek 14000 × 9000 px, několik změn rozlišení během krájení, po skončení „sestava se zkontroluje znovu“ a řezy sedí |
| 9 | smažu soubor kopie obrázku v `library/` a změním rozlišení | okno ukáže jen „Obrázek se po změně displejů nepodařilo znovu nakrájet: sestava nemá obrázek v knihovně, vyberte obrázek znovu“ (bez „Pozadí nejde nastavit“); po výběru obrázku je vše v pořádku || OK (2026-12-17) po opravě: dřív dvě hlášky (problém řezů + zdvojený úvod), teď jediná |

## Rozestavění displejů v okně (story #28)

Příprava: aplikace z `cargo xtask dist` z `main` po story #28, nakrájená sestava notebook +
iPad přes Sidecar. Log aplikace: spustit `AWP Trimmer.app/Contents/MacOS/awp-trimmer`
z Terminálu. Na sestavě s Delly se body projdou znovu po Novém roce.
Ověřeno 2026-12-18 na domácí sestavě autora (notebook + iPad přes Sidecar), macOS 27.3,
aplikace z `cargo xtask dist` z `main` po opravě výřezu stolu. Bod 7 se ověří po Novém roce
na sestavě s Delly (doma není sestava bez obrázku).

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | otevřu okno | displeje ve skutečných proporcích v uloženém rozmístění, pod nimi náhled obrázku, mimo displeje ztlumený; tabulka displejů je pod „Podrobnosti“ || OK (2026-12-18) |
| 2 | přetáhnu iPad | posouvá se za kurzorem, pod stolem se mění „iPad: x … mm · y … mm“; u hrany nebo středu notebooku se přichytí, s ⌥ ne || OK (2026-12-18) |
| 3 | kliknu na displej a posouvám ho šipkami | 1 mm na stisk, se Shiftem 10 mm, bez přichytávání; druhý displej na stole stojí, dokud iPad nevyjede ze stolu (pak se stůl jednou přepočítá) || OK (2026-12-18) po opravě: dřív se stůl přepočítal po každém posunu a notebook se posouval opačně než iPad, teď stojí |
| 4 | přetáhnu iPad přes notebook | oba displeje červeně, „Použít“ neaktivní, „Displeje se překrývají“ || OK (2026-12-18) |
| 5 | upravím rozmístění a dám „Použít“ | tlačítko ukáže „Krájím…“, pak pozadí odpovídá náhledu (obraz přes mezeru navazuje), `layout` v `state.json` je nový; „Použít“ je zase neaktivní || OK (2026-12-18): `layout` uložen, iPad 0–262,8 mm, notebook od 425,3 mm |
| 6 | dám „Podle systému“ | rozmístění odvozené ze systému, „Použít“ aktivní, když se liší od uloženého || OK (2026-12-18) |
| 7 | připojím sestavu bez obrázku (např. s Apple TV) | displeje šedé, nejdou táhnout, „Nejdřív vyberte obrázek“, „Použít“ neaktivní || odloženo na sestavu s Delly |
| 8 | během neuložených úprav odpojím iPad a znovu připojím | okno ukáže novou sestavu, úpravy jsou zahozené; po připojení uložené rozmístění || OK (2026-12-18): odpojení a připojení Sidecar, bez znovunakrájení |
| 9 | v Nastavení → Monitory přesunu iPad nad notebook | stůl ho po znovunakrájení ukazuje nad notebookem || OK (2026-12-18): jedno znovunakrájení |
| 10 | zavřu a znovu otevřu okno uprostřed úprav | neuložené úpravy zůstanou (sestava se nezměnila) || OK (2026-12-18) |

## Rámečky a polohy v mm (story #29)

Příprava: aplikace z `cargo xtask dist` z `main` po story #29, nakrájená sestava (doma
notebook + iPad přes Sidecar, po Novém roce 2× 24" + notebook). Log aplikace: spustit
`AWP Trimmer.app/Contents/MacOS/awp-trimmer` z Terminálu. Tabulka je pod „Podrobnosti“.
Ověřeno 2026-12-18 na domácí sestavě autora (notebook + iPad přes Sidecar), macOS 27.3,
aplikace z `cargo xtask dist` z `main`. Body 3, 5 a 8 (stejný monitor v jiné sestavě, nový
monitor, otočení) se ověří po Novém roce na sestavě s Delly.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | otevřu „Podrobnosti“ | u každého displeje x, y (mm) a rámečky (nezadaný má kurzívou „7,5“, nevypadá jako neaktivní; po najetí „Nezadáno: počítá se 7,5 mm“); největší displej má x 0, y 0 a jeho x, y nejdou měnit; popisek pod stolem u vybraného displeje ukazuje stejná čísla || OK (2026-12-18) |
| 2 | zadám u druhého displeje x (třeba o 50 mm víc) a Enter | displej se na stole posune, čísla ostatních se nezmění, „Použít“ je aktivní a uloží; pozadí odpovídá || OK (2026-12-18): iPad 328,5 mm vlevo od notebooku, pozadí nastaveno |
| 3 | zadám rámečky monitoru, zavřu a otevřu okno | rámečky jsou tam; platí i v jiné sestavě se stejným monitorem (Dell bez notebooku) || odloženo na sestavu s Delly |
| 4 | zadám rámeček (Enter) | stůl hned ukáže rozmístění podle systému s novou mezerou = součet přilehlých rámečků (z popisku polohy), „Použít“ je aktivní, nakrájí a obraz přes rámečky navazuje; bez „Použít“ zůstane uložené rozmístění || OK (2026-12-18) po úpravě: rámeček dřív měnil stůl až po „Podle systému“, teď hned (rozhodnutí uživatele, varianta b) |
| 5 | připojím monitor, který aplikace ještě nezná, ale má zadané rámečky (nebo sestavu bez rozmístění) | výchozí rozmístění počítá s rámečky || odloženo na sestavu s Delly |
| 6 | do rámečku zadám `-1`, `1001`, `abc`; do polohy `abc` a `20000` | pod tabulkou „Rámeček musí být číslo od 0 do 1000 mm“, „Poloha musí být číslo v mm“, „Poloha musí být nejvýš 10 000 mm od vztažného displeje“; políčko se vrátí, nic se neuloží || OK (2026-12-18) |
| 7 | smažu hodnotu rámečku | políčko je prázdné s „7,5“, stůl hned počítá s 7,5 mm || OK (2026-12-18) |
| 8 | Dell otočím na výšku a podívám se na rámečky zadané na šířku | strany odpovídají (dolní rámeček panelu je teď vlevo nebo vpravo podle směru otočení); ověří směr otočení v macOS || odloženo na sestavu s Delly |
| 9 | do polohy zadám číslo s desetinnou čárkou i tečkou | obojí platí || OK (2026-12-18) |

## Doladění zkušebním obrazcem (story #30)

Příprava: aplikace z `cargo xtask dist` z `main` po story #30, nakrájená sestava (doma
notebook + iPad přes Sidecar, po Novém roce 2× 24" + notebook). Log aplikace: spustit
`AWP Trimmer.app/Contents/MacOS/awp-trimmer` z Terminálu.
Ověřeno 2026-12-18 na domácí sestavě autora (notebook + iPad přes Sidecar), macOS 27.3,
aplikace z `cargo xtask dev` z `main`. Celé kritérium story (sestava 2× 24" + notebook) se
ověří po Novém roce.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | kliknu „Doladit obrazcem“ | na všech displejích obrazec přes celou plochu, čáry navazují podle aktuálního rozmístění; Esc hned (bez kliknutí) vše zavře, nic se nezmění || OK (2026-12-18) |
| 2 | kliknu na displej | modrý okraj, panel ukazuje posun 0 || OK (2026-12-18) |
| 3 | šipka / Shift+šipka | obrazec na displeji se hned posune o 1 / 10 mm směrem šipky, ostatní displeje se nehnou, panel ukazuje posun || OK (2026-12-18) |
| 4 | doladím, až čáry navazují, Enter | okna zmizí, krájí se, pozadí přes rámečky navazuje, stůl v okně ukazuje nové uložené rozmístění || OK (2026-12-18) |
| 5 | posunu do překryvu a Enter | červený nádech, „Rozmístění nejde uložit: Displeje se překrývají“, nic se neuloží || OK (2026-12-18) |
| 6 | během doladění zavřu notebook (nebo změním rozlišení) | okna zmizí, nic se neuloží || OK (2026-12-18): odpojení iPadu (Sidecar) během doladění, v logu „doladění zrušeno: sestava se změnila“ |
| 7 | podívám se na horní lištu systému | zda zakrývá horní pruh obrazce (jen poznamenat) a v logu aplikace není řádek ‚doladění: okno … leží … místo …‘ (okno nepokrývá přesně displej) || OK (2026-12-18): bez připomínek, v logu žádná hláška o poloze okna |

## O aplikaci a hlášení (story #31)

Ověřeno 2026-12-18 na notebooku autora, macOS 27.3, aplikace z `cargo xtask dev` z `main`.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | v menu v liště zvolím „O aplikaci AWP Trimmer“ | systémové okno navrchu (ne za ostatními okny) se jménem AWP Trimmer, verzí a „© 2026 Miroslav Beneš“ || OK (2026-12-18): dřív se okno otevíralo za ostatními, teď aplikace před otevřením přejde do popředí |
| 2 | zvolím „Nahlásit chybu nebo nápad…“ | v prohlížeči se otevře výběr formuláře (Chyba / Nápad) v Issues projektu || OK (2026-12-18) |
