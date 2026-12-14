# Ověření macOS vrstvy

Ověření nejrizikovější části návrhu (spec 7.9) na skutečné sestavě: dva 24" FullHD monitory
nahoře, pod nimi displej notebooku.

Nástroj: `cargo run -p awp-macos --example awp-probe -- <příkaz>` (dál jen `awp-probe`).

- `awp-probe list` – displeje jako JSON
- `awp-probe current` – aktuální pozadí každého displeje (před zkouškami si výpis ulož, ať
  jde pozadí vrátit v Nastavení → Tapeta)
- `awp-probe set <system_id> <obrázek>` – pozadí jednoho displeje
- `awp-probe watch` – vypisuje události s časem (UTC), ukončení Ctrl+C

## Body ověření

| # | Postup | Očekávání | Skutečnost | Dopad na návrh |
|---|---|---|---|---|
| 1 | `list` se všemi třemi displeji | identity vyplněné, `builtin: true` jen u notebooku, 24" FullHD ≈ 531×299 mm | Notebook otevřený: 3 displeje, identity vyplněné a různé, `builtin: true` jen u Built-in Retina Display (3024×1964 px, `frame` 1512×982 bodů, 301×196 mm). Oba Delly 1920×1080, 530×301 mm (úhlopříčka 24,0"). Se zavřeným notebookem `list` vrací jen oba Delly. Počátek souřadnic (0,0) je vždy na hlavním displeji, takže se po zavření a otevření notebooku `frame` všech displejů posune. | Monitory rozlišovat podle `identity`, ne podle `frame`. U Retiny se liší body a pixely: obrázek pro displej připravovat v `pixel_size`. |
| 2 | Jeden 24" otočit na výšku (Nastavení → Monitory → Otočení), `list` | `rotation` R90 nebo R270, `pixel_size` 1080×1920, `physical_mm` na výšku | DELL P2417H otočený o 90°: `rotation` R90, `pixel_size` 1080×1920, `frame` 1080×1920, `physical_mm` 301×530. Ostatní displeje beze změny, jen se posunuly jejich `frame`. | Bez dopadu: rozměry otočeného displeje se hlásí už prohozené, aplikace je nemusí přepočítávat podle `rotation`. |
| 3 | Zapnout zrcadlení dvou displejů, `list` | `mirror_of` vyplněné u zrcadleného; `cargo test -p awp-macos` projde i se zapnutým zrcadlením | DELL P2417H zrcadlí DELL P2419H: u P2417H `mirror_of: 3`, stejný `frame` jako P2419H, identita zůstala správná. Jméno se nenačetlo (náhradní „Displej 2“), protože zrcadlený displej nemá vlastní `NSScreen`; `current` u něj hlásí „displej 2 není připojený“. `physical_mm` zrcadleného je chybné: 508×280 mm místo 530×301. `cargo test -p awp-macos` prošel. | Skupinu zrcadlených displejů brát jako jeden displej: pozadí nastavovat jen tomu, který nic nezrcadlí. U zrcadleného nepoužívat `physical_mm` ani jméno. |
| 4 | `set` na každý displej zvlášť jiný obrázek | mění se jen zvolený displej, `current` ukáže novou cestu | Ověřeno na vestavěném displeji: obrázek ostrý přes celou obrazovku. `current` hned po `set` hlásil ještě staré pozadí, novou cestu až o chvíli později (macOS přepíná asynchronně). Tři displeje (notebook červená, P2417H zelená, P2419H modrá): každý displej dostal jen svůj obrázek, `current` opět hlásil novou cestu se zpožděním. Obrázek 1920×1080 se na notebooku (3024×1964 px) zobrazil jen jako box uprostřed: `set` nastavuje bez škálování, 1 px obrázku = 1 px displeje. Obrázek v nativním rozlišení 3024×1964 vyplnil celou obrazovku. | Kontrola „odpovídá pozadí sestavě?“ (spec 7.5) nesmí číst `current` hned po `set`; porovnává se s tím, co aplikace naposledy nastavila. Řez musí mít přesně `pixel_size` displeje (spec 7.4), jinak zůstanou okraje. |
| 5 | Po `set` přepnout na jinou plochu (Ctrl+→) | Má jiná plocha nové pozadí? A plocha na druhém monitoru? Platí to i se zapnutým „Zobrazovat na všech plochách“ v Nastavení → Tapeta? | Vestavěný displej, 2 plochy, „Zobrazovat na všech plochách“ **vypnuté**. 1. `set` (Batman → přechod): změnily se **obě** plochy. 2. `set` (přechod → Batman) z jiné plochy: změnila se **jen aktuální**, na druhé zůstal přechod. Chování tedy není spolehlivé; pravděpodobně se první nastavení propsalo do společného výchozího pozadí ploch, které ještě neměly vlastní. **Tři displeje**, „Monitory mají samostatné plochy“ zapnuté, pravý Dell s Plochou 4 a 5. Volba **vypnutá**: `set` žluté na Ploše 4 změnil jen Plochu 4, Plocha 5 zůstala modrá, ostatní displeje beze změny. Po přepnutí na Plochu 5 (Ctrl+→) hlásil `current` u Dellu dál žlutou; modrou až po kliknutí na plochu Dellu (fokus). Volba **zapnutá**: samotné zapnutí nastavilo pozadí notebooku (červená) na všechny plochy všech displejů. `set` oranžové pak změnil obě plochy pravého Dellu, ostatní displeje zůstaly červené. Tímto `set` se volba v Nastavení → Tapeta sama vypnula. | Platí rozhodnutí uživatele: pozadí se znovu nastaví při každém přepnutí plochy (spec 7.5). Nespoléhat na to, že `set` změní všechny plochy. `current` vrací pozadí **aktuální plochy** (na druhé ploše hlásil přechod, na první Batmana), ale na externím displeji se po přepnutí plochy aktualizuje až s fokusem. `SpaceChanged` navíc neříká, na kterém displeji se plocha přepnula. Aplikace proto po každém `SpaceChanged` znovu nastaví pozadí **všem** displejům a na `current` se nespoléhá. Se zapnutou volbou „Zobrazovat na všech plochách“ stačí jedno `set` na displej, ale její zapnutí přepíše pozadí všech displejů jedním obrázkem; aplikace pak musí sestavu nastavit znovu. |
| 6 | Při běžícím `watch` přepnout plochu, hned `set` | `SpaceChanged`; nastavení proběhne bez potíží; jak moc bliká staré pozadí | Každé přepnutí plochy = jeden `SpaceChanged` (3 přepnutí → 3 události). Po odemčení po probuzení přijde další `SpaceChanged`. Blikání nebylo potřeba, pozadí už na plochách bylo. | Bez dopadu. |
| 7 | Při běžícím `watch` zavřít a otevřít notebook | Kolik `DisplaysChanged` přijde a za jak dlouho od první do poslední (podklad pro 2 s ustálení, spec 7.6) | Dvakrát zavřeno a otevřeno. Zavření: 3× `DisplaysChanged` během 1 ms. Otevření: `SpaceChanged` a za 7–9 ms 3× `DisplaysChanged` během 1 ms. Žádné další události ani po desítkách sekund. Pozadí: poprvé se pravý Dell vrátil z oranžové (nastavené se zapnutou volbou „Zobrazovat na všech plochách“, která se tím vypnula) na červenou na obou plochách. Podruhé (oranžová nastavená jen na Plochu 4 s vypnutou volbou) oranžová zůstala. | Události přijdou v jedné dávce, 2 s ustálení (spec 7.6) má velkou rezervu. Změna sestavy může pozadí jednotlivého displeje zahodit, po ustálení je proto potřeba pozadí nastavit znovu. |
| 7b | Hned po posledním `DisplaysChanged` z bodu 7 spustit `list` a `current` | Seznam už odpovídá nové sestavě; jinak je potřeba delší ustálení než 2 s | Skript zachytil `list` a `current` hned po dávce a po 0,5, 1, 2 a 4 s. Už v prvním snímku odpovídal seznam nové sestavě (po zavření jen oba Delly, po otevření tři displeje) a dál se neměnil. `current` byl stejný ve všech snímcích. | Bez dopadu: po dávce `DisplaysChanged` jsou displeje hned čitelné. |
| 8 | Při běžícím `watch` uspat a probudit Mac | `Woke`; pozadí zůstane | `DisplaysChanged` a za 90 ms `Woke`; pozadí po probuzení zůstalo. | Probuzení vyvolá i `DisplaysChanged`, ustálení sestavy (spec 7.6) ho pokryje; `Woke` je navíc jen pojistka. |
| 9 | Odpojit a znovu připojit monitor | Vrátí macOS výchozí pozadí? | Datový kabel pravého Dellu odpojen na 30 s. Odpojení: 3× `DisplaysChanged` během 1 ms, `list` hned jen notebook a levý Dell. Připojení: `SpaceChanged` a za 7 ms 3× `DisplaysChanged`, `list` hned zase tři displeje se stejnou identitou a `system_id` 3. Obě plochy Dellu zůstaly (Plocha 4 oranžová, Plocha 5 červená), `current` hlásil oranžovou. | Bez dopadu: macOS si pozadí i plochy monitoru pamatuje. Nastavení po ustálení (spec 7.6) zůstává pojistkou. |
| 10 | `set` souboru, přepsat jeho obsah jiným obrázkem, `set` znovu | Zobrazí macOS nový obsah? (spec 7.5 předpokládá, že ne) | Po přepsání obsahu a novém `set` se stejnou cestou zůstal **starý** obrázek. | Potvrzuje spec 7.5: každé nastavení musí mít nový název souboru. |

## Doplňkové ověření

Body, které vyplynuly z ověření výše (story #2). Stejná sestava; před zkouškami uložit
`current`. Testovací obrázky: jednobarevná PNG v přesném `pixel_size` displeje, každé
nastavení s novým názvem souboru.

| # | Postup | Očekávání | Skutečnost | Dopad na návrh |
|---|---|---|---|---|
| 11 | Při běžícím `watch` přepínat plochy a po každém `SpaceChanged` nastavit znovu všechny tři displeje (skript, měří čas `set` po displejích) | Jak dlouho trvá nastavení všech displejů; je vidět bliknutí, když plocha už má správné pozadí? | 32 přepnutí plochy, po každém skript nastavil všechny tři displeje, vše bez chyby. Jedno `set` (včetně spuštění `awp-probe`, samo asi 25 ms) trvalo 40–70 ms, všechny tři displeje 200–250 ms. Žádný displej při přepínání neblikal, ani když plocha už správné pozadí měla. | Opakované nastavení všem displejům po přepnutí plochy (spec 7.5) je bez viditelného dopadu; v aplikaci bez spouštění procesu vyjde zhruba pod 100 ms. |
| 12 | Nastavit na Plochu 4 soubor A, přepnout na Plochu 5 (jiné pozadí) a nastavit tam **stejný** soubor A (stejná cesta, nezměněný obsah) | Plocha 5 převezme A | Pravý Dell (Plocha 3 a 4, obě Batman): po přepnutí na Plochu 4 dostala modrou (soubor A), po návratu na Plochu 3 dostala tentýž soubor A a Batman zmizel. | Potvrzuje spec 7.5: hotové řezy lze nastavovat na další plochy opakovaně bez nového názvu; nový název je potřeba jen při změně obsahu (bod 10). |
| 13 | Notebook přepnout na škálované rozlišení („Více místa“ v Nastavení → Monitory), `list`, pak `set` obrázku přesně v hlášeném `pixel_size` | `pixel_size` odpovídá skutečným pixelům, obrázek vyplní obrazovku bez okrajů a ostře | Režim 1800 × 1169 bodů: `pixel_size` 3600×2338 (panel má fyzicky 3024×1964, macOS kreslí do většího obrazu a zmenšuje). Obrázek 3600×2338 s rámečkem 20 px vyplnil obrazovku přesně, rámeček na všech okrajích. Návrat na výchozí 1512 × 982: jedna dávka 3× `DisplaysChanged`, `pixel_size` zase 3024×1964. Obrázek 3600×2338 (nastavený znovu i pod novým názvem, okraje 150 px v různých barvách) se **zmenšil** na celou obrazovku, všechny okraje vidět, nic se neořízlo. | Řez renderovat v `pixel_size` z `list` (pixely režimu, ne fyzické pixely panelu); změna měřítka přijde jako `DisplaysChanged` a řezy se znovu vyrenderují (spec 7.3). Bez škálování se tedy menší obrázek vycentruje s okraji (bod 4), větší macOS zmenší, aby se vešel. Změna rozlišení notebooku přerovnala displeje: pravý Dell začínal až za pravým okrajem notebooku, přestali spolu sousedit a kurzor se na Dell nedostal; uživatel uspořádání opravil ručně. Spec 7.3 proto kontroluje sousedství po každé změně sestavy. |
| 14 | Nastavit soubor na Plochu 4, přepnout na Plochu 5, soubor smazat, vrátit se na Plochu 4 (i po zavření a otevření notebooku) | Co macOS ukáže místo smazaného obrázku? | Pravý Dell: žlutý soubor na Plochu 3, přepnutí na Plochu 4, soubor smazán. Po návratu na Plochu 3 dál žlutá, i po zavření a otevření notebooku (dávka `DisplaysChanged`); `current` hlásil dál cestu ke smazanému souboru. Po odhlášení nebo restartu neověřeno. | macOS drží načtené pozadí v paměti, předčasné smazání je méně rizikové, než spec předpokládal. Ponechání jedné předchozí generace (spec 7.5) zůstává jako levná pojistka pro odhlášení a restart. |
| 15 | Jeden Dell otočit na výšku, `set` obrázku 1080×1920 | Obrázek vyplní obrazovku, není otočený ani oříznutý | | |
| 16 | Opakovat bod 7 (zavřít a otevřít notebook) několikrát s pozadím nastaveným jen na jednu plochu | Ztratí se pozadí někdy? (v bodě 7 jednou ano) | | Spec 7.6 |
| 17 | Vypnout „Monitory mají samostatné plochy“ (Nastavení → Plocha a Dock, vyžaduje odhlášení), `set` na každý displej, přepnout plochu | Chová se `set` a `SpaceChanged` stejně jako se samostatnými plochami? | | |
| 18 | S připojenými monitory při běžícím `watch` uspat a probudit Mac | Události jako v bodě 8, pozadí na všech displejích zůstane | | |

## Shrnutí dopadů

- **Identita a rozměry** (body 1–3): monitory rozlišovat podle `identity`, ne podle `frame`
  (počátek se mění s hlavním displejem). Rozměry otočeného displeje se hlásí už prohozené.
  Zrcadlený displej nemá vlastní obrazovku, jméno ani správné `physical_mm`: skupinu
  zrcadlených displejů brát jako jeden displej, pozadí nastavovat jen tomu, který nic
  nezrcadlí.
- **Nastavení pozadí** (body 4, 10): bez škálování, řez musí mít přesně `pixel_size`
  displeje. Každé nastavení potřebuje nový název souboru. `current` se mění se zpožděním,
  stav se proto porovnává s tím, co aplikace naposledy nastavila.
- **Plochy** (body 5, 6): `set` mění jen aktuální plochu displeje. `current` na externím
  displeji sleduje plochu až s fokusem a `SpaceChanged` neříká, kterého displeje se týká.
  Po každém `SpaceChanged` je proto potřeba nastavit pozadí znovu všem displejům bez
  kontroly přes `current`.
- **Změny sestavy** (body 7–9): události chodí v jedné dávce během milisekund a displeje
  jsou hned čitelné; 2 s ustálení stačí s rezervou. Změna sestavy může pozadí displeje
  zahodit (bod 7), po ustálení se proto nastavuje znovu.
- **Spec 7.5 upraven** (rozhodnutí uživatele 2026-12-14): po přepnutí plochy se pozadí
  nastaví znovu všem displejům bez kontroly; staré soubory sestavy se nemažou hned, nechává
  se jedna předchozí generace.
