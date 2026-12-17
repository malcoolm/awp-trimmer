# Rozmístění displejů – návrh (story #18, základ pro #28, #29, #30)

Datum: 2026-12-17. Doplňuje spec `2026-12-11-awp-trimmer-design.md` kap. 7.3, 7.7 a 7.8
a navazuje na `2026-12-14-fyzicke-rozlozeni-design.md` a `2026-12-16-krajeni-v-aplikaci-design.md`.

## Záměr a proč

Uživatel má displeje rozmístěné po svém: vedle sebe i nad sebou, různě otočené, s různě
širokými rámečky a někdy s mezerou mezi rámečky. Obrázek má přes celou sestavu navazovat
tak, jak displeje skutečně stojí na stole. Dnes aplikace rozmístění jen odhaduje ze
systémového uspořádání (body) s pevnou mezerou 15 mm a nikam ho neukládá, takže na skutečné
sestavě obrázek přes rámečky „skáče“ (požadavek #15, epic #14).

## Rozhodnutí uživatele (2026-12-17)

- Rozmístění se zadává třemi způsoby, každý pro jiného uživatele:
  - **B – tažení displejů v okně** (standardní postup, #28),
  - **C – doladění od oka** podle zkušebního obrazce na monitorech (#30),
  - **A – přesná čísla v mm** (expertní volba, #29).
- Pro krájení je podstatné jen **kde leží svítící plochy displejů v mm**. Všechny tři
  způsoby upravují totéž. Rámečky se ukládají **u monitoru** (platí v každé sestavě, kde
  monitor je) a slouží k výchozímu rozmístění nové sestavy a v režimu A; samotné krájení je
  nepotřebuje.
- Pořadí: #18 (základ) → #28 (B) → #29 (A) → #30 (C). Vánoční vydání 0.5.0 = #18 + #28.
- Souběžné zápisy do `state.json` řeší **jeden zapisovatel přes `Store::update`**.
- Když macOS po změně sestavy displeje přerovná tak, že se změní sousedství, aplikace
  rozmístění znovu odvodí a obrázek **sama znovu nakrájí** z kopie v knihovně (kap. 7.3).

## Cíle (#18)

1. Sestava si pamatuje rozmístění (`StoredLayout`: polohy svítících ploch v mm + sousedství,
   ze kterého vzniklo) a krájí se podle něj.
2. Rozmístění sestavy jde změnit a obrázek se pak znovu nakrájí z kopie v knihovně (bez
   původního souboru). V #18 jen jako funkce jádra a aplikace bez UI; UI přinese #28.
3. Po změně sousedství (kap. 7.3) se rozmístění odvodí znovu a obrázek se sám znovu nakrájí.
   Po změně rozlišení nebo měřítka platí rozmístění dál a obrázek se sám znovu nakrájí
   v novém nativním rozlišení (kap. 7.3; dnes v tom případě pozadí nastavit nejde, protože
   řezy nesedí rozlišením – `StoreError::SizeMismatch`).
4. Žádný zápis do `state.json` se neztratí.
5. `state.json` z verze 0.4 se načte beze ztráty.

## Ne-cíle (#18)

- UI pro změnu rozmístění (#28, #29, #30), rámečky monitorů (#29).
- Upozornění v liště „Rozložení se změnilo – zkontrolovat“: bez editoru (#28) nemá kam
  vést; přidá ho #28.
- Uložený výřez obrázku (posun, zoom; #19). Výřez se dál počítá jako výchozí podle poměru
  stran souvislé oblasti.
- Souběh dvou procesů (aplikace a `awp-probe` zároveň). Zámek je jen uvnitř procesu.

## Anti-cíle

- Sestava, která po aktualizaci na 0.5.0 přestane mít pozadí nebo ztratí řezy.
- Zacyklení: znovunakrájení po změně sestavy nesmí vyvolat další znovunakrájení (nastavení
  pozadí nemění sestavu ani sousedství, kap. 7.6).
- Tiché přepsání rozmístění, které uživatel nastavil: když sousedství sedí, uložené
  rozmístění platí beze změny (i po změně rozlišení nebo měřítka).

## Zvažované varianty (souběh zápisů)

| Varianta | Pro | Proti |
|---|---|---|
| **a) Jeden zapisovatel: `Store::update(f)`** *(zvoleno)* | Načti–uprav–ulož pod jedním zámkem úložiště; vyřeší to jednou pro všechny budoucí zapisovatele (B, C, A) | Malá změna API úložiště |
| b) Znovu načíst stav těsně před uložením v každém zapisovateli | Nejmenší změna | Okno pro ztrátu zápisu jen zmenší; každý nový zapisovatel na to musí pamatovat |

## Návrh

### Data (`state.json`, verze zůstává 1)

`StoredSetup` dostane volitelné pole `layout: Option<StoredLayout>`
(`#[serde(default, skip_serializing_if = "Option::is_none")]`). Starý soubor bez pole se
načte s `None`; `STATE_VERSION` se nemění. `StoredLayout` (`awp-core/src/layout.rs`) už
existuje a je serializovatelný.

### Úložiště: `Store::update`

```rust
pub fn update<R>(&self, f: impl FnOnce(&mut State) -> R) -> Result<R, StoreError>
```

Pod `Mutex` uvnitř `Store` načte stav, zavolá `f` a uloží (atomicky jako dnes). Všechny
zápisy stavu v aplikaci a v jádru jdou přes `update`; samostatné `save` z veřejného API
zmizí (nebo zůstane jen pro testy). Těžká práce (dekódování, řezy, zápis PNG) běží mimo
zámek; pod zámkem je jen čtení, úprava a zápis JSON.

### Krájení

- Rozmístění pro krájení: `layout_for(setup, stored.layout, default_gap_mm, &{})`. Uložené
  platí, pokud sedí členové, sousedství a velikosti (tolerance 1 %); jinak se odvodí znovu.
- Záznam po krájení (pod `update`) uloží řezy, kopii obrázku **a rozmístění, se kterým se
  krájelo** – řezy a rozmístění v záznamu tak vždy patří k sobě.
- Nové vstupy jádra (sdílí jednu vnitřní cestu s dnešním `cut_at`):
  - `cut_for_setup(store, setup, image, default_gap_mm)` – nový obrázek (jako dnes);
    `default_gap_mm` se použije jen při odvození rozmístění,
  - `recut(store, setup, layout: Option<PhysicalLayout>)` – obrázek z kopie v knihovně
    (`StoredSetup.image`); s `Some` krájí podle zadaného rozmístění a uloží ho (to bude volat
    #28), s `None` podle `layout_for`. Sestava bez kopie obrázku (nakrájená ve verzi 0.2 přes
    `awp-probe`, nebo se smazanou kopií) vrátí chybu „sestava nemá obrázek v knihovně,
    vyberte obrázek znovu“.
- Zadané rozmístění se ověří: stejní členové jako sestava, rozměry kladné a konečné; jinak
  chyba. Překryvy hlídá až UI (#28).
- Krájení v aplikaci se dál serializuje přes `CutState` (najednou běží nejvýš jedno).

### Automatické znovunakrájení po změně sestavy

Při startu aplikace a v `refresh` (po ustálení změny displejů) se pro známou sestavu
s kopií obrázku vyhodnotí (jedna sdílená funkce, *volba návrhu*: uživatel mohl displeje
přerovnat, když aplikace neběžela):

- uložené rozmístění, `layout_for` vrátí `Reused` a řezy sedí rozlišením → nic, jen
  nastavení hotových řezů (jako dnes),
- `layout_for` vrátí `AdjacencyChanged` nebo `Derived` (změnily se velikosti) → `recut(None)`
  s nově odvozeným rozmístěním,
- rozmístění platí, ale některý řez nesedí rozlišením displeje (změna rozlišení nebo
  měřítka) → `recut(None)` s **nezměněným** rozmístěním,
- `recut` běží ve vedlejším vlákně stejnou cestou jako krájení z okna (stav `Busy`, výsledek
  v okně, okno se samo neotevře). Mezitím se nastaví staré řezy, pokud sedí.
- Uložený záznam bez rozmístění (sestavy z 0.4) se kvůli sousedství nepřekrajuje (není
  s čím porovnat); kvůli nesedícímu rozlišení ano. Rozmístění se uloží při příštím krájení.
- Když už krájení běží (`Busy`), znovunakrájení se odloží: aplikace si to zapamatuje a po
  skončení krájení (i po zrušeném výběru obrázku) sestavu přečte a vyhodnotí znovu. Další
  změna sestavy nemusí přijít, takže pouhé přeskočení by mohlo nechat pozadí rozbité
  (doplněno po závěrečné kontrole, 2026-12-17).

### Kapitoly hlavní spec

- 7.3: rozmístění svítících ploch v mm uložené u sestavy; tři způsoby zadání (B, C, A);
  rámečky u monitoru jako zdroj výchozího rozmístění; znovunakrájení po změně sousedství.
- 7.7: `state.json` obsahuje u sestavy rozmístění; zápis přes jeden zapisovatel.
- 7.8: okno s rozmístěním (B), doladění obrazcem (C), přesná čísla (A) – detail v návrzích
  #28, #30, #29.

## Ponecháno na implementaci

- Zda `awp-probe` ponechá volbu `--mezera` (výchozí mezera pro odvození) a jak bude volat
  `recut`.
- Přesné rozdělení `cut_at` na společnou vnitřní funkci a dva vstupy.
- Zda `Store::save` zůstane veřejné jen pro testy.
- Text chyby a stavu v okně pro automatické znovunakrájení (česky, v duchu stávajících textů).

## Ověření

- Testy jádra: `update` neztratí zápis (dva zapisovatelé z vláken), starý `state.json` bez
  `layout` se načte, krájení uloží rozmístění, `recut` s uloženým / zadaným rozmístěním,
  `recut` bez kopie obrázku vrátí chybu, `layout_for` po změně sousedství.
- Na skutečné sestavě (2× 24" + notebook) spolu s #28: změna rozmístění se projeví,
  rozmístění přežije přepnutí sestavy, po změně rozlišení se obrázek sám znovu nakrájí
  a pozadí se nastaví, přerovnání displejů v Nastavení →
  Monitory vyvolá znovunakrájení. Zapsat do `docs/testing-sestavy.md`.
