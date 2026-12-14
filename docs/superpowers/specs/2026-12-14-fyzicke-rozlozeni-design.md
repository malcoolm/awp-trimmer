# Fyzické rozložení – krátký návrh (story #4)

Datum: 2026-12-14. Doplňuje spec `2026-12-11-awp-trimmer-design.md` sekce 7.2 a 7.3.

## Záměr

Uspořádání v Nastavení → Monitory je v bodech; displeje s různou hustotou (Retina vs. FullHD)
mají jiný počet bodů na milimetr. Aby obrázek přes hrany navazoval, jádro z uspořádání odvodí
rozložení ve skutečných mm: zachová, kdo s kým sousedí, z které strany a jak jsou zarovnaní,
velikosti vezme v mm.

## Zvažované varianty

| Varianta | Pro | Proti |
|---|---|---|
| **A) Skládání po sousedech** *(zvoleno uživatelem)* | Jednoduché, přesně testovatelné, předvídatelné | Uzavřený kruh sousedů (mřížka 2×2 různých monitorů) se nemusí přesně sejít; doladí editor |
| B) Soustava rovnic přes všechna sousedství (nejmenší čtverce) | Lépe zvládne mřížky | Složitější, číselně citlivé, pro 2–3 monitory bez přínosu |
| C) Přepočet bodů na mm po osách | Nejjednodušší | U různých hustot překryvy a díry; vyřazeno |

## Rozhodnutí

- **Uživatel (2026-12-14):** varianta A; zarovnání podél hrany **přichytávat** (hrany nebo
  středy zarovnané v bodech zůstanou zarovnané přesně i v mm), jinak zachovat poměrnou
  polohu.
- **Volba návrhu (upřesněno při implementaci):** skládá se od **největšího** displeje, ne od
  hlavního. Když se velký displej přikládá k malému, jeho poloha se přepočítá měřítkem
  malého a odchylka se zvětší: na skutečné sestavě vyšel notebook umístěný v bodech 8 bodů od
  spoje Dellů v mm 75 mm od spoje. Od největšího displeje vyjde 2,2 mm.
- **Volba návrhu:** každý displej se přiloží k už umístěnému sousedovi, se kterým má
  **nejdelší společnou hranu** (v bodech). Jinak by se na sestavě 2× 24" nad notebookem
  pravý monitor přiložil k notebooku a překryl levý.
- **Volba návrhu:** jedna mezera v mm pro všechny sousední dvojice, výchozí 0; doladění
  jednotlivých displejů přijde s editorem.
- **Volba návrhu:** fyzická velikost z EDID je nesmyslná, když se její poměr stran liší od
  poměru pixelů o víc než 10 % nebo úhlopříčka vychází mimo 7–100"; pak se odhadne z pixelů
  hustotou 220 ppi (vestavěný displej) nebo 110 ppi (externí). Zadaná úhlopříčka v palcích
  má vždy přednost. Rozumná velikost z EDID se použije jen pro úhlopříčku, poměr stran se
  vezme z pixelů (panely mají čtvercové pixely, EDID zaokrouhluje); obrázek v rozlišení
  displeje pak padne pixel na pixel (doplněno po kontrole #6, 2026-12-14).
- **Volba návrhu:** sousedství se ukládá jako množina dvojic členů sestavy se stranou;
  „rozložení se změnilo“ = množina se liší (spec 7.3: kontrola po každé změně sestavy).

## Ponecháno na implementaci

Tolerance přichytávání a dotyku hran (body), pořadí při shodě délek hran, umístění displeje,
který s ostatními nesousedí (nemělo by nastat).
