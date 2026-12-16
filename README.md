# AWP Trimmer

Utilita pro macOS, která nakrájí širokoúhlý wallpaper na části pro jednotlivé monitory tak,
aby obrázek přes všechny monitory plynule navazoval, a nakrájené části sama nastaví jako
pozadí správných monitorů.

**Stav:** ve vývoji; nejnovější vydání je na stránce [Releases](https://github.com/malcoolm/awp-trimmer/releases).

## Instalace

1. Na stránce [Releases](https://github.com/malcoolm/awp-trimmer/releases) otevřete
   nejnovější vydání, stáhněte z něj `AWP-Trimmer-<verze>-arm64.zip` a rozbalte ho.
2. Přesuňte „AWP Trimmer“ do složky Aplikace. Ve standardním (neadministrátorském) účtu
   to vyžaduje heslo správce; bez něj ji přesuňte do osobní složky Aplikace v domovské
   složce (Finder → Domov → Aplikace, chybí-li, vytvořte ji). Spustit jde i přímo ze
   Stažených bez přesunu, pak ale nejde zapnout spouštění po přihlášení.
3. Při prvním spuštění macOS aplikaci zablokuje (není podepsaná certifikátem vývojáře).
   Otevřete Nastavení systému → Soukromí a zabezpečení, dole u zprávy o zablokované
   aplikaci klikněte na „Přesto otevřít“ a potvrďte heslem (ve standardním účtu heslem
   správce). (Na macOS 14 jde aplikaci povolit i přes Ctrl+klik → Otevřít; od macOS 15 je
   jediná cesta Nastavení systému.)
4. Aplikace běží v liště (ikona v Docku není), ukončuje se z menu v liště. Spouštění po
   přihlášení se zapíná v menu v liště (aplikace nesmí běžet ze Stažených bez přesunu).

Co aplikace zatím umí: lišta ukazuje aktuální sestavu monitorů, uložené řezy se po změně
sestavy nastaví automaticky a na všech plochách, volbou v menu se aplikace spouští po
přihlášení. Obrázek se krájí přímo v aplikaci („Vybrat obrázek…“ v okně nebo v menu);
knihovna wallpaperů a editor přijdou později.

### Známá omezení

- Aplikace je nepodepsaná (ad-hoc), proto první spuštění vyžaduje povolení výše.
- Jen Apple Silicon a macOS 14 Sonoma nebo novější.
- Firemně spravované Macy mohou spuštění nepodepsané aplikace blokovat; napište to prosím
  jako issue.

## Vývoj

Potřeba je Rust přes `rustup` (verzi zafixuje `rust-toolchain.toml`) a `cargo-deny`.

```
cargo xtask check                                       # clippy, cargo deny, testy
cargo run -p awp-macos --example awp-probe -- list      # displeje, jak je vidí aplikace
cargo run -p awp-macos --release --example awp-probe -- slice <obrázek>   # vývojový nástroj: nakrájí obrázek pro aktuální sestavu (mezera 15 mm)
```

Příkaz `slice` je jen vývojový nástroj; potřebuje klon repozitáře a Rust. Výchozí mezera
mezi displeji je 15 mm (`--mezera`).

### Spuštění aplikace při vývoji

```
cargo xtask dev     # Trunk sestaví UI (crates/ui/dist), pak cargo run -p awp-trimmer
```

Potřeba je navíc [Trunk](https://trunkrs.dev) (`cargo install trunk`). Aplikace běží jen
v liště (ikona v Docku není); zavření okna ji neukončí, ukončuje se z menu v liště.

### Sestavení aplikace k distribuci

```
cargo xtask dist    # target/dist/AWP-Trimmer-<verze>-arm64.zip s ad-hoc podepsanou aplikací
```

Jen macOS, Apple Silicon; potřeba je Trunk. Identitu podpisu lze změnit proměnnou prostředí
`AWP_SIGN_IDENTITY` (výchozí je ad-hoc podpis).

- Proces vývoje: [`docs/proces.md`](docs/proces.md)
- Návrh: [`docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`](docs/superpowers/specs/2026-12-11-awp-trimmer-design.md)
- Ověření na sestavě: [`docs/testing-sestavy.md`](docs/testing-sestavy.md)

## Licence

MIT, viz [`LICENSE`](LICENSE).
