# AWP Trimmer

Utilita pro macOS, která nakrájí širokoúhlý wallpaper na části pro jednotlivé monitory tak,
aby obrázek přes všechny monitory plynule navazoval, a nakrájené části sama nastaví jako
pozadí správných monitorů.

**Stav:** ve vývoji, zatím není co instalovat.

## Vývoj

Potřeba je Rust přes `rustup` (verzi zafixuje `rust-toolchain.toml`) a `cargo-deny`.

```
cargo xtask check                                       # clippy, cargo deny, testy
cargo run -p awp-macos --example awp-probe -- list      # displeje, jak je vidí aplikace
```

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
