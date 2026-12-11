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
| 1 | `list` se všemi třemi displeji | identity vyplněné, `builtin: true` jen u notebooku, 24" FullHD ≈ 531×299 mm | | |
| 2 | Jeden 24" otočit na výšku (Nastavení → Monitory → Otočení), `list` | `rotation` R90 nebo R270, `pixel_size` 1080×1920, `physical_mm` na výšku | | |
| 3 | Zapnout zrcadlení dvou displejů, `list` | `mirror_of` vyplněné u zrcadleného; `cargo test -p awp-macos` projde i se zapnutým zrcadlením | | |
| 4 | `set` na každý displej zvlášť jiný obrázek | mění se jen zvolený displej, `current` ukáže novou cestu | | |
| 5 | Po `set` přepnout na jinou plochu (Ctrl+→) | Má jiná plocha nové pozadí? A plocha na druhém monitoru? Platí to i se zapnutým „Zobrazovat na všech plochách“ v Nastavení → Tapeta? | | |
| 6 | Při běžícím `watch` přepnout plochu, hned `set` | `SpaceChanged`; nastavení proběhne bez potíží; jak moc bliká staré pozadí | | |
| 7 | Při běžícím `watch` zavřít a otevřít notebook | Kolik `DisplaysChanged` přijde a za jak dlouho od první do poslední (podklad pro 2 s ustálení, spec 7.6) | | |
| 7b | Hned po posledním `DisplaysChanged` z bodu 7 spustit `list` a `current` | Seznam už odpovídá nové sestavě; jinak je potřeba delší ustálení než 2 s | | |
| 8 | Při běžícím `watch` uspat a probudit Mac | `Woke`; pozadí zůstane | | |
| 9 | Odpojit a znovu připojit monitor | Vrátí macOS výchozí pozadí? | | |
| 10 | `set` souboru, přepsat jeho obsah jiným obrázkem, `set` znovu | Zobrazí macOS nový obsah? (spec 7.5 předpokládá, že ne) | | |

## Shrnutí dopadů

*Vyplní se po ověření.*
