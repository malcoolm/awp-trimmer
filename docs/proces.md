# Jak řídíme vývoj

Lehký agilní proces nad GitHubem (převzatý z projektu PID Tracker): přání a chyby od
uživatelů → backlog → sprint → vydání. Platí pro všechny, kdo na aplikaci pracují, lidi
i Claude.

## Přehled

```
Uživatel                  Analýza                   Plánování            Vývoj                 Vydání
chyba / nápad    ──►   story / epic       ──►    sprint (2 týdny) ──►  jen story     ──►   tag vX.Y.Z
„k probrání“           kritéria, odhad            priorita, kapacita    ze sprintu            GitHub Release
```

Všechno žije na GitHubu: issues v repu a stav na nástěnce **[GitHub Project „AWP Trimmer“](https://github.com/users/malcoolm/projects/5)**
(pole Status, Priorita, Velikost, Sprint; nástěnka je i v záložce *Projects* repozitáře).
Mimo GitHub se stav neeviduje.

Stavy na nástěnce: **Backlog → Připraveno → Ve sprintu → Rozpracováno → Hotovo**.

## 1. Vstup: hlášení uživatelů

- Uživatel založí issue formulářem **Něco nefunguje** nebo **Nápad / přání**
  (GitHub → Issues → New issue). Formulář přidá štítek `chyba` nebo `nápad` a `k probrání`.
- Hlášení je veřejné. Pokud v něm jsou osobní údaje, správce je z textu odstraní.

## 2. Analýza: z hlášení story nebo epic

Každé hlášení s `k probrání` se při analýze rozhodne jedním ze způsobů:

| Rozhodnutí | Co se stane |
|---|---|
| **Story** (většina) | Hlášení samo se stane story: přidá se štítek `story`, doplní se kritéria přijetí a velikost. Nezakládá se duplicitní issue. |
| **Epic** (velké přání) | Hlášení dostane štítek `epic`; jednotlivé story se založí jako jeho **sub-issues**. |
| **Sloučit** | Okomentuje se odkazem na existující issue a zavře jako duplicitní. |
| **Neuděláme** | Štítek `neuděláme`, komentář s důvodem, zavřít. |
| **Doptat se** | Komentář s otázkou pro autora; `k probrání` zůstává. |

Po rozhodnutí se `k probrání` odebere.

### Story je připravená (Definition of Ready), když má

- název z pohledu uživatele („Pozadí se přenastaví po otevření notebooku“),
- **kritéria přijetí** v issue, ve tvaru *Když … pak …*, ověřitelná na skutečné sestavě
  monitorů,
- **velikost** S / M / L (S = do jednoho sezení, M = 1–2 sezení, L = rozdělit na menší story,
  do sprintu se L nebere),
- u větších změn poznámku, zda je potřeba návrh (spec v `docs/superpowers/specs/`).

Pak se na nástěnce přesune do **Připraveno**.

## 3. Plánování sprintu

- **Sprint = 2 týdny.** Na nástěnce je to pole **Sprint** (iterace).
- Na začátku sprintu: správce produktu určí **prioritu** (Vysoká / Střední / Nízká), vývojáři
  řeknou, co se reálně vejde. Vybrané story dostanou iteraci a stav **Ve sprintu**.
- Na začátku sprintu se zkontroluje nová stabilní verze Rustu; zvedá se v `rust-toolchain.toml`
  samostatným commitem (`build: Rust 1.x.y`) po úspěšném `cargo xtask check`.
- **Cíl sprintu**: jedna věta v README nástěnky.
- **Sprint hotový dřív:** uzavře se hned a další sprint začne předčasně.

## 4. Vývoj

- Pracuje se **jen na story ve sprintu**. Nová práce, která se objeví během sezení, se
  zapíše jako issue do backlogu; do běžícího sprintu ji lze přidat jen po dohodě (a za to
  z něj něco vypadne).
- **Výjimka – kritická chyba**: aplikace nejde spustit, nastavuje špatná pozadí nebo se
  zacyklí. Ta jde do sprintu hned, bez čekání na plánování.
- **Výjimka – malá oprava**: chybu velikosti S nahlášenou během sprintu lze po dohodě se
  správcem produktu vzít do běžícího sprintu hned (s kritérii přijetí).
- Rozpracovaná story má stav **Rozpracováno**; najednou nejvýš jedna až dvě.
- Commity odkazují na issue: `feat(app): přepnutí sestavy (#1)`. Poslední commit story
  ji uzavírá: `… (closes #1)`.
- Větší story jdou přes návrh → plán → implementaci; odkazy na spec a plán se dají do issue.
- **Všechny nálezy ze závěrečné kontroly (review) se opravují ještě před pushem, včetně
  drobností (minor).** Neodkládají se do dalších story ani na později. Platí i pro Clauda,
  když postup provádění plánu (skill) nabízí drobnosti odložit. Oprava má test, který před
  ní selhal; kde to nejde (dokumentace, chování na hardwaru), je to v commitu uvedené
  a ověří se v `docs/testing-sestavy.md`.
- Vývoj nemá být zbytečně vázaný na jeden OS: `awp-core` a `xtask` se sestaví a testují na
  Linuxu, Windows i macOS. Aplikace a `awp-macos` jsou jen pro macOS.

### Story je hotová (Definition of Done), když

- jsou splněná kritéria přijetí,
- prošel `cargo xtask check` (clippy, cargo deny, testy), změna je na `main` a je vydaná
  nebo připravená k vydání,
- je ověřená na skutečné sestavě s více monitory podle `docs/testing-sestavy.md`, pokud se
  týká chování aplikace,
- issue je zavřená commitem a na nástěnce je **Hotovo**.

## 5. Konec sprintu

Vydávat lze i během sprintu, jakmile je story hotová. Na konci sprintu se vydá jen to, co
ještě nevyšlo.

1. Zvýšit `version` v `[workspace.package]` (`Cargo.toml`; nové funkce → minor, jen opravy →
   patch) a obnovit `Cargo.lock` (`cargo xtask check` s `--locked` jinak selže).
2. Kontrolní body v `docs/testing-sestavy.md` pro story sprintu.
3. Vydání: commit se zvýšenou `version` pushnout a počkat na zelené kontroly. Pak poznámky
   (sestavené z uzavřených story) uložit do souboru `poznamky.md` a vytvořit tag
   `git tag -a --cleanup=verbatim vX.Y.Z -F poznamky.md` (bez `--cleanup=verbatim` git zahodí
   řádky začínající `#`, tedy i nadpisy Markdownu) a `git push origin vX.Y.Z`. Workflow
   „Vydání“ znovu spustí všechny kontroly (Ubuntu, macOS, Windows), sestaví zip a vytvoří
   GitHub Release; tag musí být anotovaný, mít neprázdný text a odpovídat verzi.
   Zkontrolovat Release (zip, poznámky) a zip stáhnout.
   Když kontrola pro macOS skončí zrušením s hlášením „The job was not acquired by Runner“,
   GitHub neměl volný runner (macOS arm64 mívá omezenou kapacitu), nejde o chybu v kódu:
   po čase ji spustit znovu (`gh run rerun <id> --failed`) a tag vytvořit až po zelené.
4. Krátké ohlédnutí: co nestihneme se vrací do backlogu (stav **Připraveno**), co se naučilo
   se zapíše sem do procesu.
5. Komentář v uzavřených uživatelských hlášeních: ve které verzi je změna.

## Štítky

| Štítek | Význam |
|---|---|
| `chyba` | hlášení: něco nefunguje |
| `nápad` | hlášení: přání nebo nová funkce |
| `k probrání` | čeká na analýzu |
| `story` | připravená jednotka práce |
| `epic` | velké přání rozdělené na story (sub-issues) |
| `uděláme` | domluveno, ještě nenaplánováno do sprintu |
| `neuděláme` | rozhodnuto nedělat (s důvodem v komentáři) |

## Role

| Role | Kdo | Co dělá |
|---|---|---|
| Uživatelé | kolegové a kdokoli s účtem GitHub | zakládají hlášení, odpovídají na doplňující otázky |
| Správce produktu | Miroslav | priorita, výběr do sprintu, přijetí hotových story |
| Vývoj | Miroslav + Claude (a další, kdo se přidají) | analýza, odhady, implementace, vydání |
| Strážce procesu | Claude | drží konzistenci (viz níže) |

### Kontroly, které dělá Claude

- **Začátek sezení:** načte sprint z nástěnky a řekne stav (co je hotovo, rozpracováno,
  zbývá, kolik dní do konce sprintu) a nová hlášení `k probrání`.
- **Během sezení:** upozorní, když se pracuje na něčem mimo sprint, a nabídne zapsat to do
  backlogu.
- **Konec sezení:** aktualizuje stavy na nástěnce, okomentuje rozpracované story.
- **Před vydáním:** každá story ve sprintu má kritéria a velikost; každá zavřená má commit;
  štítky a stavy na nástěnce odpovídají issues; nic hotového nezůstalo otevřené.
- Stav nikdy neeviduje mimo GitHub; mezi sezeními si ho nepamatuje.

## Příkazy

```
gh issue list --label "k probrání"                     # nová hlášení
gh issue list --label story --state open               # backlog story
gh project item-list 5 --owner malcoolm                # nástěnka
gh auth refresh -s project                             # jednorázově: přístup k Projects z gh
```
