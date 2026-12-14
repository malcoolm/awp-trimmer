# Identita sestavy – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `awp-core` z výpisu displejů určí sestavu: které displeje v ní jsou (zrcadlené
sloučené do jednoho) a stabilní identitu, podle které aplikace pozná tutéž sestavu znovu
(story #3).

**Architecture:** Nový modul `awp-core::setup` s čistými funkcemi nad `Display` z
`awp-core::display`; žádná závislost na OS. `awp-probe` dostane příkaz `setup`, který sestavu
aktuálních displejů vypíše jako JSON, aby šlo kritéria ověřit i na skutečné sestavě.

**Tech Stack:** Rust 1.100.1 (edice 2024), `serde`; testy `cargo test -p awp-core`.

**Spec:** `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md` (sekce 7.2, 7.3);
podklady z ověření `docs/macos-overeni.md` (body 1–3, 9, 16). Story:
https://github.com/malcoolm/awp-trimmer/issues/3

## Global Constraints

- `awp-core` se sestaví a projde testy na Linuxu, Windows i macOS; žádný kód závislý na OS.
- `unsafe` je v `awp-core` zakázané (`unsafe_code = "forbid"`); clippy `unwrap_used`,
  `dbg_macro`, `todo`, `unimplemented` = `warn`, v CI `-D warnings`; testy smějí `unwrap`.
- Komentáře, dokumentace a texty v CLI česky; commit zprávy anglicky, conventional commits,
  odkaz `(#3)`, poslední commit story `(closes #3)`; práce přímo na `main`.
- Identita sestavy = seřazená množina identit displejů **včetně otočení**; otočený monitor je
  jiná sestava (spec 7.3).
- Zrcadlené displeje se berou jako jeden displej, ten, který nic nezrcadlí (`mirror_of: None`)
  (spec 7.3, ověření bod 3).
- Dva stejné monitory bez sériového čísla se rozliší podle polohy v systémovém uspořádání
  (spec 7.3).
- Identita nesmí záviset na `system_id` ani na absolutním `frame`: obojí se mění po odpojení
  monitoru nebo změně hlavního displeje (ověření body 1, 9).

## Review Focus

- **Zrcadlený displej, jehož cíl ve výpisu chybí** (cíl nešel přečíst a `awp-macos` ho
  přeskočil): displej nesmí ze sestavy zmizet, bere se jako samostatný. → test
  `mirror_target_missing_keeps_display` v Tasku 1.
- **Prázdný výpis** (všechny displeje nečitelné nebo uspané): prázdná sestava, žádný pád. →
  test `empty_displays_give_empty_setup` v Tasku 1.
- **Posun počátku souřadnic** (po zavření notebooku se hlavním stane jiný displej, všechny
  `frame` se posunou): identita i rozlišení stejných monitorů podle polohy zůstanou. → test
  `identical_monitors_keep_ordinal_after_origin_shift` v Tasku 1.
- **Zrcadlení obráceným směrem** (A zrcadlí B vs. B zrcadlí A): stejná identita sestavy. →
  test `mirror_direction_does_not_change_id` v Tasku 1.
- **Uložení a načtení identity** (bude v `state.json`): identita projde JSON beze změny. →
  test `setup_id_roundtrips_through_json` v Tasku 1.

---

### Task 1: Sestava a její identita v `awp-core`

**Files:**
- Create: `crates/awp-core/src/setup.rs`
- Modify: `crates/awp-core/src/lib.rs` (přidat `pub mod setup;`)
- Modify: `crates/awp-core/src/display.rs` (`Rotation` dostane `PartialOrd, Ord, Hash`)

**Interfaces:**

> Po závěrečné kontrole změněno: místo `identities: Vec<DisplayIdentity>` + `rotation` má
> `SetupMember` pole `identities: Vec<MemberIdentity>` (`MemberIdentity { identity, rotation }`),
> protože identita sestavy zahrnuje otočení **každého** displeje (spec 7.3). Pořadí se řídí osou,
> ve které jsou stejné monitory od sebe nejdál; zrcadlové řetězy a cykly patří jednomu členovi.
> Platí kód v `crates/awp-core/src/setup.rs`.

- Consumes: `Display`, `DisplayIdentity`, `Rotation`, `PointRect` z `awp_core::display`.
- Produces (používají #4 a #7):

```rust
/// Člen sestavy: jeden displej, nebo zrcadlená skupina brána jako jeden displej.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SetupMember {
    /// Identity všech displejů skupiny, seřazené (jeden displej = jedna položka).
    pub identities: Vec<DisplayIdentity>,
    /// Otočení displeje, který nic nezrcadlí.
    pub rotation: Rotation,
    /// Pořadí mezi členy se shodnými `identities` a `rotation` podle polohy
    /// (zleva doprava, pak shora dolů), jinak 0.
    pub ordinal: u32,
}

/// Identita sestavy: seřazení členové. Stejné monitory = stejná identita.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SetupId(pub Vec<SetupMember>);

/// Displej sestavy (ten ze zrcadlené skupiny, který nic nezrcadlí) a jeho člen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupDisplay {
    pub member: SetupMember,
    pub display: Display,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    /// Seřazené podle `member`.
    pub displays: Vec<SetupDisplay>,
}

impl Setup {
    pub fn from_displays(displays: &[Display]) -> Setup;
    pub fn id(&self) -> SetupId;
}
```

Pravidla `from_displays`:
- Displej je **hlavní**, když `mirror_of` je `None`, nebo když displej s `system_id ==
  mirror_of` ve výpisu není. Ostatní se přidají do skupiny displeje, který zrcadlí.
- `identities` skupiny = identity hlavního a všech, kdo ho zrcadlí, seřazené.
- `ordinal`: členy se shodnou dvojicí (`identities`, `rotation`) seřadit podle `frame.x`,
  pak `frame.y` hlavního displeje a očíslovat od 0. Relativní pořadí se posunem počátku
  nemění.
- Výsledné `displays` seřazené podle `member`, aby `id()` nezáviselo na pořadí ve výpisu.

- [ ] **Step 1: Write the failing tests**

V `setup.rs` modul `tests` s pomocnou funkcí `disp(system_id, identity, x, y, w, h, rotation,
mirror_of) -> Display` (ostatní pole libovolná, `physical_mm: None`) a identitami ze
skutečné sestavy (ověření bod 1):

```rust
const BUILTIN: DisplayIdentity = DisplayIdentity { vendor: 1552, model: 41052, serial: 4251086178 };
const DELL_L: DisplayIdentity = DisplayIdentity { vendor: 4268, model: 41180, serial: 809846082 };
const DELL_R: DisplayIdentity = DisplayIdentity { vendor: 4268, model: 53466, serial: 808465996 };
const NO_SERIAL: DisplayIdentity = DisplayIdentity { vendor: 4268, model: 41180, serial: 0 };
```

Testy a jejich tvrzení:
- `same_monitors_in_other_order_and_ids_give_same_id`: notebook (1, 0,0) + Dell L (2,
  0,-1080) + Dell R (3, 1920,-1080) vs. tytéž s prohozenými `system_id` (3, 1, 2), v jiném
  pořadí ve vstupu a s posunutými `frame` (počátek na Dellu R) → `id()` se rovnají.
- `rotation_changes_id`: stejná sestava, Dell R jednou `R0`, jednou `R90` → `id()` se liší.
- `mirror_group_counts_as_one_display`: Dell L s `mirror_of: Some(3)` + Dell R →
  `displays.len() == 1`, `displays[0].display.system_id == 3`,
  `displays[0].member.identities == vec![DELL_L, DELL_R]` (seřazené).
- `mirror_direction_does_not_change_id`: L zrcadlí R vs. R zrcadlí L → `id()` se rovnají.
- `mirror_target_missing_keeps_display`: jediný displej s `mirror_of: Some(99)` →
  `displays.len() == 1`.
- `identical_monitors_without_serial_are_told_apart_by_position`: dva `NO_SERIAL` na
  (0,0) a (1920,0) → dva členové, `ordinal` 0 a 1; displej s `ordinal == 0` je ten na x = 0.
- `identical_monitors_keep_ordinal_after_origin_shift`: tytéž dva na (-1920,0) a (0,0) a
  s prohozenými `system_id` → `id()` stejné jako v předchozím testu a `ordinal == 0` má
  levý.
- `closed_lid_is_a_different_setup`: tři displeje vs. jen oba Delly → `id()` se liší.
- `empty_displays_give_empty_setup`: `Setup::from_displays(&[])` → `displays.is_empty()`
  a `id() == SetupId(vec![])`.
- `setup_id_roundtrips_through_json`: `id()` sestavy se třemi displeji →
  `serde_json::from_str(&serde_json::to_string(&id)?)? == id`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p awp-core setup`
Expected: FAIL při překladu (`Setup`, `SetupId` neexistují).

- [ ] **Step 3: Implement typy a `Setup::from_displays`, `Setup::id` v `crates/awp-core/src/setup.rs`**

Podle pravidel v Interfaces; `id()` vrátí `SetupId` z `member` všech `displays` v jejich
pořadí. Modulový komentář `//!` česky (co je sestava a proč identita nezávisí na
`system_id` ani `frame`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p awp-core && cargo clippy -p awp-core --all-targets -- -D warnings`
Expected: všechny testy PASS, clippy bez varování.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-core/src/setup.rs crates/awp-core/src/lib.rs crates/awp-core/src/display.rs
git commit -m "feat(core): setup identity with mirror groups and position ordinal (#3)"
```

---

### Task 2: Příkaz `awp-probe setup` a ověření na sestavě

**Files:**
- Modify: `crates/awp-macos/examples/awp-probe.rs`
- Modify: `docs/macos-overeni.md` (popis příkazu v úvodu nástroje)
- Modify: `crates/awp-macos/Cargo.toml` jen pokud je pro example potřeba závislost na
  `serde_json` mimo dev-dependencies (není: examples vidí dev-dependencies)

**Interfaces:**
- Consumes: `awp_core::setup::Setup::from_displays`, `Setup::id` (Task 1),
  `awp_macos::displays(mtm)`.
- Produces: příkaz `awp-probe setup` – vypíše JSON `{"id": <SetupId>, "displays": [{"system_id",
  "name", "member"}]}` (pretty).

- [ ] **Step 1: Přidat variantu `Cmd::Setup`** s doc komentářem „Vypíše sestavu aktuálních
  displejů (zrcadlené sloučené) a její identitu jako JSON.“ a obsluhu podle Interfaces
  (`serde_json::json!`).

- [ ] **Step 2: Ověřit překlad a kontroly**

Run: `cargo xtask check`
Expected: `všechny kontroly prošly`.

- [ ] **Step 3: Ověření na skutečné sestavě (uživatel u monitorů)**

Postup, výsledky zapsat do `docs/macos-overeni.md` jako bod 19 (tabulka Doplňkové ověření nebo
nová sekce „Sestava“):
1. Notebook otevřený: `awp-probe setup` → 3 displeje, uložit `id`.
2. Zavřít a otevřít notebook, znovu `setup` → stejné `id`.
3. Se zavřeným notebookem `setup` → jiné `id` (2 displeje).
4. Odpojit a připojit Dell → stejné `id` jako v kroku 1.
5. Zapnout zrcadlení obou Dellů → 2 displeje, Dell skupina má 2 identity; přepnout směr
   zrcadlení → stejné `id`.
6. Otočit Dell na výšku → jiné `id`; vrátit → `id` z kroku 1.

Expected: všechny body podle očekávání; odchylka = nález, opravit před uzavřením story.

- [ ] **Step 4: Commit**

```bash
git add crates/awp-macos/examples/awp-probe.rs docs/macos-overeni.md
git commit -m "feat(probe): print current setup and its identity (closes #3)"
```

Před pushem: závěrečná kontrola (review) a oprava všech nálezů včetně drobností
(`docs/proces.md`).
