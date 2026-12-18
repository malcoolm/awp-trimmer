# Rámečky monitorů a polohy displejů v mm – návrh (story #29)

Datum: 2026-12-18. Navazuje na `2026-12-17-rozmisteni-displeju-design.md` (varianta A,
expertní volba) a `2026-12-17-rozestaveni-v-okne-design.md` (stůl v okně, #28).

## Záměr a proč

Kdo si monitory změří pravítkem, chce rozmístění nastavit naprosto přesně podle změřených
hodnot, ne od oka tažením. Zadá u každého monitoru šířku rámečků (platí v každé sestavě, kde
monitor je) a u sestavy přesné polohy displejů v mm. Obrázek pak přes rámečky navazuje
přesně. Dnes výchozí rozmístění počítá s pevnou mezerou 15 mm mezi všemi sousedy.

## Rozhodnutí uživatele (2026-12-18)

- **Zadaná poloha se chová jako tažení na stole** (varianta a): číslo hned posune displej
  na stole jako neuložená úprava; uloží se tlačítkem „Použít“ spolu s tažením a šipkami.
  Zamítnuto b) „Enter hned krájí“: každé číslo by krájelo a rušilo rozpracované úpravy.
- **Polohy se měří od vztažného displeje** (největšího), který je na 0, 0 (varianta a).
- **Po uložení rámečku stůl hned ukáže rozmístění podle systému s novými rámečky** jako
  neuloženou úpravu; „Použít“ ho uloží (rozhodnutí 2026-12-18 při ověření na sestavě,
  varianta b; dřív se rámečky projevily jen po „Podle systému“, což působilo, že nemají
  efekt). Zamítnuto a) jen nápověda: uživatel čekal efekt hned.
- Schválený návrh: rámečky v `state.json` u monitoru; mezera mezi sousedy z jejich
  přilehlých rámečků, nezadaný rámeček 7,5 mm (bez rámečků tedy dnešních 15 mm); rámečky
  platí pro novou sestavu i „Podle systému“, uložená rozmístění se nemění; čísla v tabulce
  pod „Podrobnosti“; rámeček 0–1000 mm, jinak se neuloží a okno řekne proč.

## Cíle

1. U monitoru jde zadat rámečky (vlevo, vpravo, nahoře, dole) v mm; aplikace si je pamatuje
   u monitoru a platí v každé sestavě, kde monitor je.
2. Odvozené rozmístění (nová sestava, „Podle systému“, nové odvození po změně sousedství)
   počítá mezeru mezi sousedy z jejich přilehlých rámečků.
3. U displeje jde v okně zadat polohu x, y v mm; displej se na stole posune a „Použít“ ho
   uloží, nakrájí a nastaví pozadí (cesta z #28).
4. Neplatná hodnota se neuloží a okno řekne proč.

## Ne-cíle

- Uložení rozmístění bez potvrzení: rámečky změní uložené rozmístění až po „Použít“.
- Zadání úhlopříčky nebo velikosti displeje (velikost se dál bere ze systému).
- Mezera mezi rámečky monitorů (vzduch mezi skříněmi) jako samostatné číslo; kdo ji má,
  zadá polohy přímo.
- Zkušební obrazec (#30), posun/zoom obrázku (#19).

## Anti-cíle

- Uživatel bez zadaných rámečků uvidí jiné výchozí rozmístění než dnes.
- Zadání rámečku tiše uloží jiné rozmístění (bez „Použít“).
- Zápis rámečků ztratí souběžný zápis sestavy (vše přes `Store::update`).

## Zvažované varianty

| Varianta | Pro | Proti |
|---|---|---|
| **Rámečky v `state.json` u monitoru, zápis přes `Store::update`** *(zvoleno)* | Jeden zapisovatel z #18; platí ve všech sestavách | Rozšíření stavu |
| Rámečky v samostatném souboru | Oddělené od sestav | Obchází jediný zapisovatel, dva soubory k synchronizaci |
| Rámečky jako součást rozmístění sestavy | Žádná nová data | Proti rozhodnutí z #18 (rámečky patří k monitoru); v každé sestavě znovu |

Pro polohy: a) jako tažení s „Použít“ *(zvoleno uživatelem)*, b) Enter hned krájí.

## Návrh

### Data (`state.json`, verze zůstává 1)

`State` dostane pole `monitors: Vec<StoredMonitor>`
(`#[serde(default, skip_serializing_if = "Vec::is_empty")]`), starý soubor se načte
s prázdným seznamem.

```rust
pub struct StoredMonitor {
    pub identity: DisplayIdentity,   // výrobce, model, sériové číslo
    pub bezels: Bezels,
}
pub struct Bezels { pub left: f64, pub right: f64, pub top: f64, pub bottom: f64 } // mm
```

- Klíč je `DisplayIdentity`. Monitory bez sériového čísla (stejný model hlásí stejnou
  identitu) sdílejí záznam; stejný model má stejné rámečky, takže to nevadí.
- **Rámečky se ukládají v základní orientaci panelu (`R0`).** Tabulka v okně je ukazuje a
  přijímá tak, jak displej právě stojí (vlevo = vlevo na stole), a převádí je podle otočení
  člena. Tentýž monitor jednou na šířku a jednou na výšku tak má správné rámečky v obou
  sestavách. Bez toho by otočený monitor v jiné sestavě dostal rámečky ze špatných stran.
- Zrcadlená skupina (člen s více identitami): čtou se rámečky první identity, která je
  má zadané; zadání se zapíše všem identitám skupiny (*volba návrhu*; zrcadlení je okrajový
  případ a zrcadlené monitory ukazují totéž).

### Odvození rozmístění

`derive_layout` / `layout_for` místo jedné `gap_mm` dostanou rámečky členů
(`&BTreeMap<SetupMember, Bezels>` už v orientaci, jak člen stojí). Mezera mezi rodičem
a dítětem, které leží na straně `side` rodiče, je rámeček rodiče na straně `side` + rámeček
dítěte na protější straně. Nezadaný rámeček = `DEFAULT_GAP_MM / 2` (7,5 mm), takže bez
zadaných rámečků vyjde přesně dnešní rozmístění. Stejně se počítá mezera u displeje, který
s umístěnými nesousedí (`place_detached`), i v záložním umístění vpravo od všech
(mezera k nejpravějšímu displeji).

Všechna místa, která dnes předávají `DEFAULT_GAP_MM` (krájení nového obrázku,
`recut(None)`, automatické znovunakrájení, `layout_view` pro „Podle systému“), dostanou
rámečky ze stavu. `awp-probe --mezera` (pokud ji má) může dál zadávat jednotnou mezeru:
převede se na rámečky mezera/2 na všech stranách.

Uložené rozmístění, které platí (`Reused`), se kvůli rámečkům nemění. `same_sizes`
rámečky nezajímají.

Podél společné hrany se displeje zarovnávají jako dnes (podle svítících ploch a polohy
v bodech, `along`), rámečky mění jen mezeru přes hranu (*volba návrhu*: u stejných
monitorů vyjde totéž jako zarovnání skříní; zarovnání skříní by přestavělo `place`,
`along` i `place_detached`; přesnou polohu zadá uživatel čísly). Přichytávání při tažení
zůstává hranou na hranu (doladění od oka je #30).

### Okno

Tabulka pod „Podrobnosti“ dostane u každého displeje sloupce x, y (mm) a rámeček vlevo,
vpravo, nahoře, dole (mm), jako čísla k úpravě:

```
Displej    … x (mm)  y (mm) │ Rámeček: vlevo vpravo nahoře dole
iPad       … [   0 ] [  5 ] │          [ 9 ] [ 9 ]  [ 9 ]  [ 9 ]
Notebook   … [ 425 ] [  0 ] │          [ 6 ] [ 6 ]  [ 8 ]  [15 ]
```

- **x, y** ukazují polohu levého horního rohu displeje vůči **vztažnému displeji**,
  zaokrouhlenou na desetiny mm (rozhodnutí uživatele 2026-12-18, varianta a). Vztažný je
  největší displej sestavy (podle plochy v mm, při shodě první v pořadí; stejné pravidlo
  jako kořen v `derive_layout`). Ten má vždy 0, 0 a jeho políčka x, y nejdou měnit; ostatní
  můžou mít i zápornou polohu. Zadané číslo tak vždy znamená „tolik mm od vztažného
  displeje“ a po zadání žádné jiné číslo neposkočí. Zamítnuto b) „posunuté do počátku“:
  po zadání se měnila čísla i u displeje, se kterým uživatel nepohnul.
  Popisek „{jméno}: x … mm · y … mm“ pod stolem (#28) ukazuje totéž (také na desetiny). Uložené rozmístění
  v `state.json` zůstává posunuté do počátku (beze změny formátu); vztažná soustava je jen
  věc zobrazení a zadávání.
  Potvrzení políčka (Enter nebo opuštění) nastaví polohu displeje v neuložené úpravě
  `LayoutEdit` (přepočtem z vztažné soustavy) a vybere ho; stůl se překreslí (výřez stolu
  podle `desk_view_after_move`). Uloží „Použít“ jako u tažení. Překryv hlídá stůl jako dnes. Políčka jsou neaktivní za stejných podmínek jako
  tažení (sestava bez obrázku, probíhá krájení).
- **Rámečky** se uloží hned po potvrzení políčka (příkaz aplikace `ulozit_ramecek` s jednou
  stranou, zápis přes `Store::update`; ostatní strany se doplní ze stavu, takže dvě rychlé
  změny po sobě se nepřepíšou), nekrájí se. Ukazují uloženou hodnotu, nezadaný rámeček prázdné políčko
  s nápovědou „7,5“. Smazání hodnoty vrátí rámeček na nezadaný. Rámečky jde zadat i
  u sestavy bez obrázku.
- **Kontrola:** rámeček číslo 0–1000 mm, poloha číslo s nejvýš 10 000 mm v absolutní
  hodnotě. Neplatná hodnota se neuloží, políčko se vrátí na poslední platnou hodnotu a pod
  tabulkou je hláška, např. „Rámeček musí být číslo od 0 do 1000 mm“, „Poloha musí být
  číslo v mm“. Desetinná čárka i tečka platí. Kontrolu hodnot dělá jádro (testovatelné),
  příkaz aplikace ji zopakuje.
- Příkaz po uložení vrátí nové rozmístění sestavy a okno ho použije bez nového načtení
  (seznam „Podrobnosti“ zůstane otevřený a fokus v tabulce), takže „Podle systému“ hned
  počítá s novými rámečky (upřesněno po závěrečné kontrole). Stůl pak ukáže rozmístění podle systému s novými rámečky
  jako neuloženou úpravu (jako po „Podle systému“); dosavadní neuložená úprava se tím
  nahradí. Uložené rozmístění se změní až po „Použít“.

### Kapitoly hlavní spec

- 7.3 a 7.7: rámečky u monitoru v `state.json`, mezera z rámečků při odvození.
- 7.8: přesná čísla v okně (A).

## Ponecháno na implementaci

- Přesné rozdělení funkcí v `awp-core` (např. `bezels_for(state, setup)`, převod podle
  otočení, kontrola hodnot) a název příkazu aplikace.
- CSS tabulky (úzká číselná políčka, světlý i tmavý režim).
- Zda `awp-probe` zachová `--mezera`.
