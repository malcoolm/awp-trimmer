# AWP Trimmer – pokyny pro Claude

- Vývoj se řídí procesem v [`docs/proces.md`](docs/proces.md): pracuje se jen na story
  v aktuálním sprintu, stav se eviduje na GitHubu (issues + GitHub Project), Claude drží
  konzistenci a na začátku sezení shrne stav sprintu a nová hlášení `k probrání`.
- Komunikace s uživatelem česky; dokumentace a texty aplikace česky, commit zprávy anglicky
  (conventional commits, odkaz na issue `(#n)`, uzavření `(closes #n)`).
- Práce přímo na `main`, bez větví.
- Aplikace je jen pro macOS (od verze 14 Sonoma). `awp-core` a `xtask` se ale musí sestavit
  a projít testy i na Linuxu a Windows (hlídá workflow „Kontroly na všech OS“). Vývojové
  úlohy patří do `cargo xtask`, ne do shellových skriptů.
- `unsafe` je zakázané v celém workspace kromě `crates/awp-macos`; tam má každý `unsafe` blok
  komentář `// SAFETY:`.
- Návrh: [`docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`](docs/superpowers/specs/2026-12-11-awp-trimmer-design.md).
