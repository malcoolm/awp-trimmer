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

### Pozadí po změně sestavy (story #10)

Příprava: `awp-probe slice <obrázek>` (release build) jednou se sestavou s notebookem a jednou
se zavřeným notebookem, nejlépe s různými obrázky, ať je změna vidět. Pak `cargo xtask dev`.
Řezy a `state.json` jsou v `~/Library/Application Support/awp-trimmer/`.

| # | Když … | pak … | Výsledek |
|---|---|---|---|
| 1 | spustím `awp-probe slice` pro aktuální sestavu | v úložišti je `state.json` se sestavou a `rendered/<klíč>/` s řezy, pozadí se nastaví | |
| 2 | spustím aplikaci | pozadí aktuální (známé) sestavy se nastaví hned; v logu jeden řádek o nastavení | |
| 3 | zavřu notebook (monitory zůstanou) | do ~2 s mají monitory řezy sestavy bez notebooku | |
| 4 | notebook znovu otevřu | do ~2 s mají všechny displeje řezy sestavy s notebookem | |
| 5 | odpojím jeden monitor a znovu ho připojím | po připojení se vrátí řezy původní sestavy | |
| 6 | Mac uspím a probudím | pozadí odpovídá aktuální sestavě | |
| 7 | po nastavení pozadí chvíli počkám | v logu nepřibude další obnovení (žádné zacyklení) | |
| 8 | vznikne neznámá sestava (např. jen jeden monitor nebo monitor otočený na výšku) | pozadí se nezmění; v menu je pod názvem „Nová sestava – nastavit“ | |
| 9 | zvolím „Nová sestava – nastavit“ | otevře se okno s nápovědou „Pro tuto sestavu zatím nejsou řezy…“ | |
| 10 | vrátím se ke známé sestavě | položka „Nová sestava – nastavit“ z menu zmizí, nápověda v okně také | |
| 11 | smažu jeden řez známé sestavy a změním sestavu na ni | pozadí se nezmění, v logu chyba o chybějícím řezu, v menu „… – pozadí nejde nastavit“ a v okně důvod, aplikace běží | |
| 12 | u neznámé sestavy s běžící aplikací spustím `awp-probe slice` a pak v menu zvolím Otevřít AWP Trimmer | okno i menu už sestavu berou jako známou (bez nápovědy a bez „Nová sestava – nastavit“) | |
