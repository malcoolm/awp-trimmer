# Pozadí sestavy na všech plochách (story #11) – krátký návrh

Navazuje na přenastavení po změně sestavy (#10). Podklad: návrh kap. 7.5, `docs/macos-overeni.md`
body 5, 6, 11 a 12.

## Záměr

macOS nastavuje pozadí jen pro aktuální plochu (Space) každého displeje a pamatuje si ho zvlášť
pro každou plochu × displej. Po změně sestavy proto ostatní plochy ukazují staré pozadí. Uživatel
chce po přepnutí plochy (i po zavření aplikace na celou obrazovku) vidět na každém monitoru
pozadí aktuální sestavy. Krátké bliknutí starého pozadí je přijatelné.

## Cíle a hranice

- Po každém přepnutí plochy aplikace nastaví uložené řezy aktuální sestavy **všem** displejům
  (notifikace neříká, kterého displeje se přepnutí týká; nastavení tří displejů trvá kolem
  100 ms a nebliká – macos-overeni bod 11).
- Nic se nerenderuje, nastavují se jen existující soubory; reaguje se jen na systémovou
  notifikaci. Žádné dotazování, AppleScript ani zápis do úložiště pozadí macOS.
- U neznámé sestavy nebo chybějících řezů se pozadí nemění (zůstane, co si pamatuje macOS –
  i různé obrázky na různých monitorech; to #11 neřeší).
- Mimo rozsah: zapínání volby „Zobrazovat na všech plochách“, sestava bez samostatných ploch
  monitorů (macos-overeni bod 17).

## Přístup

Jediný rozumný (rozhodnutí uživatele 2026-12-11, upřesněno 2026-12-14): reagovat na
`SystemEvent::SpaceChanged`, který `awp-macos` už doručuje a aplikace ho zatím zahazuje.
Zamítnuté: zápis do `com.apple.wallpaper/Store/Index.plist` a restart WallpaperAgenta
(neveřejný formát, zakázáno), AppleScript (zakázáno, mění také jen aktuální plochu), dotazování
`current` (na externím displeji se aktualizuje až s fokusem – bod 5).

## Návrh (odsouhlaseno 2026-12-15)

- **Přepnutí plochy:** na `SpaceChanged` aplikace v hlavním vlákně přečte aktuální sestavu
  a nastaví její uložené řezy všem displejům stejnou cestou jako po ustálení (vše, nebo nic).
  Menu, okno ani stav aktuální sestavy se nemění – sestava je táž.
- **Během ustálení:** nastavení po `SpaceChanged` se krátce odloží (200 ms) kvůli pořadí
  událostí: při otevření víka a připojení monitoru přijde `SpaceChanged` 7–9 ms před dávkou
  `DisplaysChanged` (bod 7, 9), při probuzení uprostřed ní (bod 18). Když po odložení běží
  odpočet ustálení po změně sestavy (`DisplaysChanged`/`Woke`), přepnutí plochy se ignoruje
  a nastavení po ustálení ho pokryje. Rychlá přepnutí za sebou se slijí do jednoho nastavení.
- **Log:** úspěch po přepnutí plochy se nezapisuje (jinak by log rostl s každým přepnutím).
  Chyba (řezy chybí, `set_wallpaper` selže, nečitelný stav, čtení displejů) se zapíše, jen když
  se liší od poslední zapsané chyby přepnutí plochy; úspěch tuto paměť vynuluje. Neznámá
  sestava se po přepnutí plochy nezapisuje.
- **Testy:** jednotkový test, že odpočet ustálení hlásí „běží“ od spuštění do doběhnutí akce
  a přepnutí plochy během něj nic nedělá; test pravidla „zapsat chybu jen při změně“. Zbytek
  ručně na sestavě s několika plochami na obou Dellech (`docs/testing-sestavy.md`).

## Na stavitelovi

Kde přesně žije paměť poslední chyby a příznak běžícího odpočtu, a jak se oddělí výpis chyb
z `apply_with`, aby ho šlo po přepnutí plochy ztišit – při zachování výpisu po ustálení.
