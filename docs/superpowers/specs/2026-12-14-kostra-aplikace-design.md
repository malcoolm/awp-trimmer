# Kostra aplikace v liště – návrh (story #9)

Datum: 2026-12-14
Stav: schváleno uživatelem (2026-12-14)
Navazuje na: [`2026-12-11-awp-trimmer-design.md`](2026-12-11-awp-trimmer-design.md) (kap. 7.1, 7.6, 7.8)

## Záměr

Vzniká kostra aplikace, na kterou navážou story #10 (přenastavení po změně sestavy), #11
(plochy), #12 (vydání) a #13 (spouštění po přihlášení). AWP Trimmer běží jako aplikace
v horní liště bez ikony v Docku. Menu ukazuje název aktuální sestavy a mění ho, když se
sestava změní (zavření/otevření notebooku). Hlavní okno je zatím kostra se seznamem displejů
aktuální sestavy.

## Cíle

- `crates/app` (Tauri 2) a `crates/ui` (Leptos 0.8, CSR, Trunk) podle kap. 7.1 hlavního návrhu.
- Ikona v liště, bez ikony v Docku. Menu: název aktuální sestavy (neaktivní položka),
  Otevřít AWP Trimmer, Ukončit.
- Název sestavy se po změně displejů aktualizuje.
- Hlavní okno: seznam displejů aktuální sestavy z příkazu Tauri. Zavření okna aplikaci
  neukončí.
- `cargo xtask dev` aplikaci spustí; `cargo xtask check` zkontroluje i aplikaci a UI na macOS.

## Ne-cíle

- Nastavování pozadí, `state.json`, úložiště řezů (#10), reakce na přepnutí plochy (#11).
- Vizuální styl okna (schvaluje se nad mockupy před knihovnou a editorem); okno je funkční
  kostra bez návrhu vzhledu.
- Sestavení `.app` a zipu, podpis (#12); spouštění po přihlášení (#13).

## Omezení

- Kontroly na Linuxu a Windows musí dál projít (`CLAUDE.md`, workflow „Kontroly“ a
  „Kontroly na všech OS“). Tauri na Linuxu vyžaduje GTK a WebKitGTK, na Windows WebView2;
  ani jedno není cílová platforma.
- `unsafe` jen v `awp-macos`. Aplikace ho nepotřebuje: AppKit volá přes `awp-macos`.
- Stabilní verze knihoven: Tauri 2.13, Leptos 0.8 (Tauri 3 a Leptos 0.9 jsou jen alfa/RC).
- `cargo deny` musí projít; případná nová licence se přidá do `deny.toml` s komentářem.

## Varianty (jak udržet kontroly na všech OS)

| Varianta | Výhody | Nevýhody |
|---|---|---|
| **A. `crates/app` se na jiném OS než macOS přeloží jako prázdná crate** (závislosti jen pro `cfg(target_os = "macos")`, stejně jako `awp-macos`); `crates/ui` jen pro `wasm32` | Jeden workspace a jeden `Cargo.lock`, kontroly beze změny příkazů, `cargo deny` nevidí linuxové závislosti Tauri | `build.rs` s `tauri-build` musí být také jen pro macOS |
| B. Aplikace a UI mimo workspace (vlastní workspace) | Úplné oddělení | Dva lockfily, dvojí `cargo deny`, `xtask` musí kontrolovat dvě místa |
| C. Do linuxového CI doinstalovat GTK/WebKitGTK | Aplikace se kontroluje i na Linuxu | Linux není cílová platforma, pomalejší CI, `cargo deny` řeší linuxové závislosti, které se nikdy nepoužijí |

**Zvoleno A** (volba návrhu, schváleno s návrhem): odpovídá tomu, jak už je řešená
`awp-macos`, a nemění brány v CI.

## Návrh

### Struktura

- `crates/app` – binárka `awp-trimmer`. Na macOS: Tauri, ikona v liště, menu, okno, příkaz
  pro frontend. Na jiných OS prázdný `main`. `build.rs` volá `tauri_build::build()` jen na
  macOS.
- `crates/ui` – Leptos CSR, sestavení Trunkem do `crates/ui/dist`, které Tauri vloží do
  binárky (`frontendDist`). Na jiném cíli než `wasm32` prázdná crate, aby `cargo clippy
  --workspace` a `cargo test --workspace` na nativní platformě nic nepřekládaly.
- `awp-core` – nová funkce pro **název sestavy** (testovaná na všech OS).
- Sdílený typ pro seznam displejů posílaný do UI (serde) je v `awp-core`, aby ho
  `app` i `ui` používaly bez duplicity.

### Název sestavy (`awp-core`)

- Z názvů displejů sestavy (`Display::name`). Shodné názvy se sečtou („2× DELL P2419H“),
  externí monitory v pořadí sestavy, vestavěný displej jako poslední, spojené „ + “.
  Prázdný název displeje se nahradí „Neznámý monitor“. Bez displejů „Žádný displej“.
  *(Volba návrhu.)*

### Ikona a menu

- Jednobarevná šablonová ikona (template image), macOS ji přebarví podle světlého/tmavého
  režimu a stavu lišty. Návrh ikony je zatím prostý (stylizované monitory); finální vzhled
  se schvaluje s mockupy. *(Volba návrhu.)*
- Aplikace běží s politikou aktivace „accessory“ (bez ikony v Docku a bez hlavního menu).
- Menu: název sestavy (neaktivní), oddělovač, Otevřít AWP Trimmer, oddělovač, Ukončit.

### Hlídání změny sestavy

- V `setup` Tauri (hlavní vlákno) se zavolá `awp_macos::watch`. Události `DisplaysChanged`
  a `Woke` spustí odložené přečtení sestavy: každá další událost odpočet posune, po 2 s bez
  události se displeje přečtou (`awp_macos::displays`), sestaví `Setup` a přepíše se název
  v menu. Okno, pokud je otevřené, dostane událost a seznam si znovu načte.
- Odpočet běží ve vlákně, které čeká vždy jen na jednu událost (`sleep` + číslo generace,
  žádné dotazování); výsledek se vrací do hlavního vlákna přes `run_on_main_thread`, takže
  AppKit se volá jen v hlavním vlákně. V klidu aplikace nic nedělá. Mechanismus je samostatná část, kterou v #10 rozšíří
  nastavení pozadí.
- Chyba při čtení displejů: název v menu „Sestavu nejde zjistit“, chyba do logu (stderr),
  aplikace běží dál.

### Okno

- Jedno okno „AWP Trimmer“, při startu skryté. Otevřít AWP Trimmer ho zobrazí a aktivuje
  aplikaci. Zavření okno jen skryje (aplikace dál běží v liště).
- Leptos při zobrazení zavolá příkaz `aktualni_sestava` a vypíše název sestavy a tabulku
  displejů (název, rozlišení, otočení, fyzická velikost v mm, vestavěný). Na událost o změně
  sestavy seznam obnoví.

### Vývojové úlohy (`xtask`)

- `cargo xtask dev`: `trunk build` v `crates/ui`, pak `cargo run -p awp-trimmer`.
  Na jiném OS než macOS skončí chybou s vysvětlením.
- `cargo xtask check`: na macOS navíc `cargo clippy` pro `crates/ui` s cílem
  `wasm32-unknown-unknown`. Protože Tauri při překladu potřebuje `crates/ui/dist`, kontrola
  ho na macOS před clippy sestaví (nebo `build.rs` připraví prázdný adresář, rozhodne plán).
- Workflow „Kontroly na všech OS“ na macOS potřebuje cíl `wasm32-unknown-unknown` a Trunk.

## Ověření

- Testy v `awp-core` pro název sestavy (shodné monitory, vestavěný displej, prázdný název,
  žádný displej).
- Na skutečné sestavě (2× 24" + notebook): ikona v liště, žádná ikona v Docku, název sestavy
  v menu, změna názvu po zavření/otevření notebooku, okno se seznamem displejů, zavření okna
  aplikaci neukončí, Ukončit ano. Zapsáno v `docs/testing-sestavy.md`.

## Ponecháno na plánu

- Přesné verze a feature flagy Tauri a Leptos, případné doplnění `deny.toml`.
- Jak zajistit `crates/ui/dist` při kontrolách (sestavit Trunkem, nebo prázdný adresář).
- Časovač pro odpočet ustálení: rozhodnuto v plánu – vlákno + číslo generace s návratem do
  hlavního vlákna přes `run_on_main_thread`.
- Vzhled ikony v liště (prostý návrh, PNG šablona).
