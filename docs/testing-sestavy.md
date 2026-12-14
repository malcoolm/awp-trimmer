# Ověření na skutečné sestavě monitorů

Kontrolní body pro Definition of Done (`docs/proces.md`). Každý bod je ve tvaru
*Když … pak …* a ověřuje se na skutečné sestavě s více monitory.

## Sestavy

- **Autor**: dva 24" FullHD monitory vedle sebe nahoře, pod nimi displej notebooku (občas
  zavřený).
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
