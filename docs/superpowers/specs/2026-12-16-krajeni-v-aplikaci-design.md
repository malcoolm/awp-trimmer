# Krájení obrázku v aplikaci (story #17) – návrh

Část epicu #14. Podklad: návrh kap. 7.4 (výřez a řezání), 7.7 (uložená data), 7.8 (UI);
navazuje na kostru aplikace (#9) a přenastavení po změně sestavy (#10).

## Záměr

Kolega s aplikací ze zipu (#12) nemá zdrojáky ani Rust, a obrázek dnes nakrájí jen nástroj
`awp-probe slice`. Aplikace je pro něj proto nepoužitelná: okno ukazuje jen nápovědu
s příkazem `cargo run`. Story #17 přináší nejkratší cestu k použitelné aplikaci: vybrat
obrázek v okně nebo v menu v liště, aplikace ho nakrájí pro aktuální sestavu s výchozím
výřezem a nastaví pozadí. Od té chvíle se o sestavu stará sama (#10, #11).

## Cíle

- **Vybrat obrázek…** v okně i v menu v liště; obě cesty dělají totéž.
- Krájení pro **aktuální sestavu**: výchozí výřez (vystředěný, co největší, kap. 7.4), všechny
  displeje souvislé, mezera **15 mm** mezi všemi sousedy.
- Řezy se uloží (`state.json`, `rendered/`), pozadí se nastaví a starší řezy se uklidí,
  stejně jako dnes v `awp-probe slice`.
- Upozornění na nízké rozlišení u konkrétních displejů; srozumitelná chyba, když soubor nejde
  načíst, a dosavadní pozadí zůstane.
- Kopie obrázku v knihovně (`library/`), aby ho #18 mohla po změně mezer nakrájet znovu i po
  smazání originálu.

## Ne-cíle

- Doladění výřezu, náhled, editor (#19), vlastní pozadí pro jednotlivý displej.
- Nastavení mezer (#18); tady je mezera pevná.
- Knihovna jako UI (mřížka, mazání obrázků), přetažení souboru do okna.
- Krájení pro jinou než aktuální sestavu.
- HEIC (kap. 7.7: `image` ho neumí).

## Anti-cíle

- Lišta nebo okno zamrzne během krájení (velký obrázek trvá sekundy).
- Uživatel po výběru z menu neví, že se něco pokazilo.
- Rozbité pozadí: polovina displejů s novým a polovina se starým obrázkem kvůli chybě uprostřed
  zápisu, nebo `state.json` ukazující na neexistující řezy.
- Krájení v aplikaci se chová jinak než `awp-probe slice` (dvě implementace).

## Postup – zvažované varianty

**Výběr souboru:**

| Varianta | Pro | Proti |
|---|---|---|
| **`rfd`** (zvoleno při implementaci) | Synchronní `FileDialog::pick_file` z vedlejšího vlákna spustí samostatný modální `NSOpenPanel` (`runModal`) v hlavním vlákně přes GCD, tedy mimo obsluhu událostí tao; funguje bez okna. Žádný nový `unsafe`. | Další závislost; panika v bloku na hlavním vlákně ukončí aplikaci. |
| Plugin Tauri `dialog` (původní volba, opuštěná) | Oficiální, neblokující (zpětné volání). | Bez rodičovského okna otevřel panel jako sheet na skrytém okně; `app.show()` aplikaci „Accessory“ neaktivuje, takže panel nebyl vidět ani nepřijímal klávesnici. |
| Vlastní `NSOpenPanel` v `awp-macos` | Plná kontrola. | Víc kódu a `unsafe`; `run_on_main_thread` + `runModal` riskuje zanoření do zamčené obsluhy událostí tao (reentrance). |
| Jen přetažení souboru do okna | Bez dialogu. | Nepokryje menu; patří ke knihovně (#19). |

**Výsledek krájení z menu při zavřeném okně (rozhodnutí uživatele 2026-12-16: varianta A):**

| Varianta | Chování |
|---|---|
| **A** (zvoleno) | Úspěch je vidět na pozadí. Při chybě nebo upozornění na nízké rozlišení se otevře okno se zprávou. Během krájení je položka neaktivní „Krájím…“. |
| B | Systémová notifikace; potřebuje plugin a souhlas, bez souhlasu se zpráva ztratí. |
| C | Okno se otevře vždy, i při úspěchu. |

## Návrh

### Sdílené krájení v `awp-core`

Pipeline z `awp-probe slice` (rozložení → oblast → výřez → řezy → zápis → `state.json`) se
přesune do `awp-core` jako jedna funkce, kterou volá aplikace i `awp-probe`. Nenastavuje
pozadí (to je macOS); vrací, co se uložilo:

- vstup: úložiště, sestava (`Setup`), cesta k obrázku, mezera v mm;
- postup: načíst obrázek (`decode_image`, ověří formát podle obsahu) → zkopírovat originál do
  knihovny → rozložení s mezerou → `continuous_area` všech členů → `default_crop` → `slice` →
  zapsat PNG do `rendered/<klíč>/<běh>-<index>.png` → uložit záznam sestavy do `state.json`;
- výstup: id běhu (pro úklid), upozornění na nízké rozlišení (člen + název displeje
  + zvětšení);
- **vše, nebo nic** (jako dnes): když selže zápis kteréhokoli řezu nebo `state.json`, zapsané
  řezy se smažou a `state.json` se nezmění. Kopie v knihovně při selhání zůstat smí (je
  pojmenovaná obsahem, příště se použije znovu).

Výchozí mezera je konstanta v `awp-core` (15 mm); `awp-probe slice --mezera` ji umí přepsat
jako dnes (výchozí hodnota parametru se sjednotí na 15 mm).

### Knihovna

- `library/<hash>.<přípona>`: kopie originálu pojmenovaná obsahovým hashem (FNV-1a 64, který
  už `awp-core` používá pro klíč sestavy), přípona podle zjištěného formátu (`jpg`, `png`,
  `webp`). Stejný obrázek vybraný podruhé se nekopíruje znovu. Zápis přes dočasný soubor
  a přejmenování, aby nevznikla poloviční kopie.
- Záznam sestavy v `state.json` dostane nepovinné pole s relativní cestou ke kopii
  (`image`), které #18 použije k novému krájení. Chybějící pole = sestava nakrájená dřív;
  verze formátu zůstává 1 (starší `state.json` se načte, nová aplikace ho přepíše s polem).
- Kopie se nemažou (knihovna bez UI; mazání přijde s knihovnou). *(Volba návrhu.)*

### Aplikace: průběh krájení

1. **Výběr** – z menu i z okna (příkaz `vybrat_obrazek`) stejná funkce: aktivuje aplikaci
   (`awp_macos::activate_app`, jinak by panel nepřijímal klávesnici) a ve vedlejším vlákně
   otevře synchronní panel `rfd` s filtrem JPEG, PNG, WebP (`jpg`, `jpeg`, `png`, `webp`);
   `rfd` ho spustí jako modální `NSOpenPanel` v hlavním vlákně přes GCD, obsluha událostí tao
   (menu, okno) běží dál. Zrušení panelu nic nemění.
2. **Příprava v hlavním vlákně** – přečte displeje a sestavu (`awp_macos::displays` potřebuje
   hlavní vlákno).
3. **Krájení ve vedlejším vlákně** – volá sdílenou funkci z `awp-core`.
4. **Nastavení v hlavním vlákně** (`run_on_main_thread`) – zavolá existující `refresh`, který
   znovu přečte sestavu a nastaví její uložené řezy, přepíše menu a pošle oknu událost
   `sestava-zmenena`. Pak `prune` řezů nakrájené sestavy (ponechá nový běh). Když se sestava
   během krájení změnila, řezy zůstanou uložené pro sestavu, pro kterou se krájelo, a `refresh`
   nastaví to, co patří aktuální sestavě. *(Volba návrhu: jedna cesta nastavování pozadí.)*
5. **Jedno krájení najednou**: během krájení je položka v menu neaktivní s textem „Krájím…“
   a tlačítko v okně neaktivní; příkaz `vybrat_obrazek` během krájení nic neudělá.

### Stav krájení a zobrazení výsledku

Aplikace drží poslední stav krájení (ve stavu Tauri): *nic*, *krájí se*, *hotovo* (s
upozorněními na nízké rozlišení, i prázdnými), *chyba* (text). Okno ho čte příkazem
`stav_krajeni` při načtení a dostává událost `krajeni-zmeneno` při každé změně (okno se může
načíst až po události).

- **Okno:** tlačítko **Vybrat obrázek…** je vždy (známá i neznámá sestava). U neznámé sestavy
  nahradí nápovědu s `awp-probe` text „Pro tuto sestavu zatím nejsou řezy. Vyberte obrázek.“
  Pod tlačítkem stav: „Krájím…“; po úspěchu upozornění na nízké rozlišení („Obrázek je pro
  displej DELL P2419H malý, zvětší se 1,4×.“); chyba červeně („Obrázek nejde načíst:
  …“). Výsledek zůstane vidět do dalšího krájení.
- **Menu:** trvalá položka **Vybrat obrázek…** pod názvem sestavy; nahrazuje dnešní „Nová
  sestava – nastavit“ (ta jen otevírala okno). Během krájení „Krájím…“ (neaktivní).
- **Krájení z menu, varianta A:** když skončí chybou nebo s upozorněním na nízké rozlišení,
  otevře se okno (výsledek v něm je). Úspěch bez upozornění okno neotevírá. Krájení z okna okno
  jen aktualizuje.
- **Řezy uložené, ale pozadí nejde nastavit** (`set_wallpaper` selže u některého displeje
  nebo displeje po krájení nejde přečíst): výsledek je *hotovo* s problémem z `refresh`; okno
  ho ukáže jako chybu („Obrázek je nakrájený, ale pozadí nejde nastavit: …“) a z menu se otevře
  stejně jako u chyby. *(Volba návrhu: anti-cíl „uživatel neví, že se něco pokazilo“.)*
  Problém se převezme, jen když je po krájení připojená sestava, pro kterou se krájelo.
  Obecný řádek u sestavy („Pozadí nejde nastavit: …“) okno v tom případě skryje, když nese
  stejný problém jako výsledek krájení, aby nebyl v okně dvakrát; konkrétnější je řádek
  z výsledku krájení. *(Rozhodnutí z review.)*
- **Sestava se během krájení nebo po něm změnila:** výsledek nese název a stabilní klíč
  (`setup_key`) sestavy, pro kterou se krájelo; pohled na sestavu pro okno nese klíč také.
  Okno při každém vykreslení porovná klíč výsledku s aktuální sestavou (ne podle názvu, ten
  může být u různých sestav stejný), takže výsledek nezastará po změně sestavy. Když se klíče
  liší, okno místo upozornění řekne „Obrázek je nakrájený pro sestavu …; nastaví se, až ji
  znovu připojíte.“ a upozornění na nízké rozlišení ani problém s pozadím se neukazují (týkají
  se displejů, které nejsou vidět). Z menu se okno otevře podle sestavy připojené v okamžiku
  dokončení: pro jinou sestavu se neotevírá. *(Volba návrhu, upřesněno v review.)*
- Chyba se zapíše i na stderr (log), jako ostatní chyby aplikace.

### Chyby

| Situace | Výsledek |
|---|---|
| Soubor nejde přečíst, nepodporovaný formát (např. HEIC), poškozený, příliš velký | chyba s textem z `decode_image` (nebo čtení souboru); pozadí ani `state.json` se nemění |
| Zápis do knihovny, řezu nebo `state.json` selže (plný disk, práva) | chyba; zapsané řezy se smažou, pozadí se nemění |
| Nečitelný `state.json` | chyba (krájení nic nepřepíše) |
| Displeje nejde přečíst, sestava bez displejů | chyba |
| `set_wallpaper` selže u některého displeje | jako dnes po změně sestavy: menu a okno ukážou problém sestavy (`problem`) |

### Testy

- `awp-core` (běží na všech OS): sdílené krájení na syntetickém obrázku v dočasném úložišti –
  zapíše řezy všem členům, záznam s cestou ke kopii, opakovaný výběr stejného obrázku kopii
  nezdvojí, chyba zápisu nezmění `state.json` a smaže zapsané řezy, chybný soubor nic
  nezapíše, `state.json` bez pole `image` se načte.
- Aplikace: logika stavu krájení (co ukazuje menu a zda se otevře okno pro *hotovo* s/bez
  upozornění a pro *chybu*), stejně jako dnešní testy `login_menu`.
- Ručně (`docs/testing-sestavy.md`): výběr z okna i z menu, neznámá sestava, nízké rozlišení,
  nečitelný soubor (HEIC nebo přejmenovaný text), změna sestavy po krájení a návrat, aplikace
  z `cargo xtask dist`.

## Rizika k ověření při implementaci

- Aplikace běží jako „Accessory“ (bez Docku): panel otevřený z menu se musí objevit v popředí
  a přijmout klávesnici. Při implementaci se ukázalo, že bez aktivace ne; proto se aplikace
  aktivuje (`awp_macos::activate_app`) a panel je samostatný modální `rfd` (ne sheet pluginu
  `dialog` na skrytém okně). Zbývá ručně ověřit, že se po panelu z menu vrátí fokus
  předchozí aplikaci (`docs/testing-sestavy.md`).
- `rfd` (bez výchozích funkcí, tedy bez xdg-portal/wayland) musí projít `cargo deny`
  (licence); na Linuxu/Windows se aplikace nesestavuje, takže nevadí.

## Na stavitelovi

- Přesný tvar sdílené funkce a typů výsledku v `awp-core`, jak rozdělit chyby
  (`thiserror`), a jak `awp-probe` vypíše výsledek (JSON zůstane stejný).
- Kde žije stav krájení a jak se sdílí mezi menu, příkazy a vedlejším vláknem.
- Formát čísla zvětšení v textu upozornění.
- Obrázek se čte jednou: z týchž bajtů se počítá hash, dekóduje i zapisuje kopie.
- Položka v menu a tlačítko jsou neaktivní už od otevření panelu (ne až od začátku krájení).
- Co dělá „Vybrat obrázek…“, když sestavu nejde přečíst (např. neaktivní položka).
- `awp-probe slice` volá tutéž funkci, takže také ukládá kopii do knihovny; výchozí
  `--mezera` 15 mm platí pro `slice` i `layout`.
