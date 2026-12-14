# Pozadí se po změně sestavy přenastaví samo – návrh (story #10)

Datum: 2026-12-14
Stav: schváleno uživatelem (2026-12-14)
Navazuje na: [`2026-12-11-awp-trimmer-design.md`](2026-12-11-awp-trimmer-design.md) (kap. 7.5,
7.6, 7.7) a [`2026-12-14-kostra-aplikace-design.md`](2026-12-14-kostra-aplikace-design.md) (#9)

## Záměr

Když se změní sestava (zavření/otevření notebooku, připojení/odpojení monitoru, probuzení),
aplikace sama nastaví řezy, které uživatel pro tuto sestavu použil naposledy. Uživatel na
nic nesahá. Neznámá sestava pozadí nemění, jen v menu nabídne nastavení.

Knihovna a editor zatím nejsou. Řezy pro sestavu proto zatím vytváří `awp-probe slice`,
který je uloží do úložiště aplikace a zapíše sestavu jako známou.

## Cíle

- Úložiště aplikace v `~/Library/Application Support/awp-trimmer/`: `state.json` se známými
  sestavami a jejich řezy, řezy v `rendered/<klíč sestavy>/` (kap. 7.5 a 7.7 hlavního návrhu).
- `awp-probe slice` ukládá řezy do úložiště aplikace a zapíše sestavu do `state.json`.
- Aplikace po ustálení sestavy (2 s, mechanismus z #9) a při startu nastaví uložené řezy
  známé sestavy. U neznámé sestavy pozadí nemění a v menu ukáže „Nová sestava – nastavit“.
- Chybějící nebo nečitelné řezy: pozadí se nemění, aplikace nespadne, chyba do logu.
- Žádné zacyklení a žádné dotazování v klidu.

## Ne-cíle

- Nové vyrenderování chybějících řezů (kap. 7.6 hlavního návrhu: „jinak je znovu
  vyrenderuje“). Potřebuje uložený originál a výřez, přinese ho knihovna. Do té doby chybějící
  řezy znamenají „pozadí se nemění“ (kritérium přijetí #10).
- Nové vyrenderování po změně rozlišení nebo měřítka (kap. 7.3). Do té doby řez s jiným
  rozlišením, než má displej, platí jako chybějící.
- Reakce na přepnutí plochy (#11), knihovna, editor, uložené výřezy a fyzické rozložení
  v `state.json` (formát je na to připravený verzí, ne obsahem).
- Kontrola změny sousedství („Rozložení se změnilo – zkontrolovat“, kap. 7.3).

## Omezení

- Logika úložiště (cesty, formát, atomický zápis, úklid generací, hledání řezů pro sestavu)
  je v `awp-core`, testovaná na Linuxu, Windows i macOS. `awp-macos` a aplikace jen
  dodávají cestu k adresáři a volají systémová API.
- `system_id` displeje platí jen v jednom sezení. Řezy se proto váží na člena sestavy
  (`SetupMember`), ne na `system_id`.
- AppKit jen v hlavním vlákně (jako v #9).
- `unsafe` jen v `awp-macos`; tato story žádné nepřidává.

## Varianty

### Kde je logika úložiště

| Varianta | Výhody | Nevýhody |
|---|---|---|
| **A. Modul `store` v `awp-core`** | Jeden kód pro probe i aplikaci, testy na všech OS, připravené pro knihovnu | `awp-core` dostane I/O se soubory (už ho má pro obrázky) |
| B. V aplikaci, probe ho duplikuje | Jádro bez I/O | Dvojí kód, který se musí shodovat ve formátu |
| C. Probe volá aplikaci (IPC) | Jeden zapisovatel | Složité, aplikace musí běžet |

**Zvoleno A** (volba návrhu, schváleno s návrhem).

### Název adresáře sestavy

| Varianta | Výhody | Nevýhody |
|---|---|---|
| **A. Stabilní hash identity sestavy (FNV-1a 64 bit z kanonického JSON `SetupId`, hex)** | Deterministický, bez dalšího stavu, stejný v probe i aplikaci | Při změně serializace `SetupId` se změní klíč (pak se sestava bere jako neznámá) |
| B. Pořadové číslo uložené v `state.json` | Krátké názvy | Musí se přidělovat, další stav |

**Zvoleno A** (volba návrhu). `std::hash::DefaultHasher` se nepoužije, jeho výstup není mezi
verzemi Rustu zaručený.

## Návrh

### Úložiště (`awp-core::store`)

```
~/Library/Application Support/awp-trimmer/
  state.json
  rendered/<klíč sestavy>/<běh>-<pořadí člena>.png
```

- `state.json` (zápis atomicky: dočasný soubor ve stejném adresáři + přejmenování):

  ```json
  {
    "version": 1,
    "setups": [
      {
        "id": <SetupId>,
        "slices": [
          { "member": <SetupMember>, "file": "rendered/<klíč>/<běh>-<n>.png",
            "pixel_size": { "width": 1920, "height": 1080 } }
        ]
      }
    ]
  }
  ```

  Cesty jsou relativní k adresáři úložiště. Sestava je v `setups` nejvýš jednou; nový zápis
  ji nahradí.
- Neexistující `state.json` = žádné známé sestavy. Nečitelný nebo neznámá `version` = chyba
  (do logu); aplikace pak bere každou sestavu jako neznámou a soubor nepřepíše.
- **Úklid generací** (kap. 7.5): po zápisu nové generace se v `rendered/<klíč>/` ponechá
  aktuální běh a jeden předchozí, starší se smažou. Chyby mazání jen do logu. Logika se
  přesune z `awp-probe` do `store`.
- **Řezy pro sestavu**: z aktuální `Setup` a uloženého záznamu vznikne seznam
  (displej kořene skupiny, absolutní cesta k řezu) pro každého člena. Když některému členovi
  řez chybí, soubor neexistuje nebo `pixel_size` nesedí s rozlišením displeje, výsledek je
  chyba s popisem a nenastaví se nic (vše, nebo nic).

### `awp-probe slice`

- Ukládá do úložiště aplikace (`~/Library/Application Support/awp-trimmer/`), ne do
  `~/Library/Caches/awp-trimmer/probe/`. Po uložení všech řezů zapíše sestavu do
  `state.json`, nastaví pozadí a uklidí staré generace. Výstup JSON zůstává.
- Adresář úložiště zjišťuje `awp-macos` (jedna funkce, použije ji probe i aplikace).

### Aplikace

- `refresh` z #9 (po ustálení 2 s) a start aplikace navíc: načtou `state.json`, najdou
  aktuální sestavu a
  - **známá** → nastaví řezy všem displejům sestavy (`awp_macos::set_wallpaper`, zrcadlená
    skupina jen kořeni, jako v probe),
  - **neznámá** → pozadí nemění; menu ukáže položku „Nová sestava – nastavit“,
  - **chyba** (řez chybí, nesedí rozlišení, `state.json` nejde přečíst, `set_wallpaper`
    selže) → pozadí nemění (u `set_wallpaper` už nastavené displeje zůstanou), chyba do
    logu, aplikace běží dál.
- Položka „Nová sestava – nastavit“ je v menu jen u neznámé sestavy, hned pod názvem
  sestavy. Zatím otevře hlavní okno; okno u neznámé sestavy ukáže nápovědu „Pro tuto sestavu
  zatím nejsou řezy. Nakrájej obrázek příkazem `awp-probe slice <obrázek>`.“ *(Volba
  návrhu: skutečné nastavení přinese editor.)*
- `aktualni_sestava` a okno se dozví, zda je sestava známá (pole v pohledu pro okno).
- **Zacyklení**: nastavení pozadí nevyvolává změnu konfigurace displejů, takže `refresh` se
  sám nespustí. Ověřuje se ručně na sestavě (v logu po nastavení nepřibude další
  `refresh`); unit testem to bez hardwaru ověřit nejde.
- Při startu aplikace se pozadí známé sestavy nastaví hned (bez čekání na událost).
  *(Volba návrhu: po přihlášení s #13 tak sedí pozadí hned.)*

## Ověření

- Testy `awp-core::store`: zápis a čtení `state.json` (kulatý zápis), atomický zápis
  (dočasný soubor nezůstane), nahrazení záznamu sestavy, klíč sestavy stabilní (pevná
  hodnota pro známý `SetupId`), úklid generací, řezy pro sestavu (vše v pořádku, chybí člen,
  chybí soubor, nesedí rozlišení, zrcadlená skupina, neznámá sestava), neznámá `version`.
- Na skutečné sestavě (2× 24" + notebook): zavření, otevření, odpojení monitoru, probuzení;
  neznámá sestava; smazaný řez; zapsáno v `docs/testing-sestavy.md`.

## Ponecháno na plánu

- Přesné typy a názvy v `store`, rozhraní pro aplikaci a probe.
- Jak aplikace pozná displej pro člena (z `Setup.displays`).
- Kde přesně v aplikaci volat nastavení (rozšíření `refresh` nebo samostatný modul).
