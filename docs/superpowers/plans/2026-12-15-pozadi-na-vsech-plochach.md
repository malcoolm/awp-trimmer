# Pozadí sestavy na všech plochách – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Po každém přepnutí plochy aplikace znovu nastaví uložené řezy aktuální sestavy všem
displejům (story #11).

**Architecture:** `SystemEvent::SpaceChanged` (už doručovaný z `awp-macos`) v `watch.rs`
spustí `reapply`: přečte displeje, sestavu a nastaví řezy stejnou cestou jako `sync` (sdílená
vnitřní funkce). Během odpočtu ustálení (`Settle::is_pending`) se přepnutí ignoruje. Výpis chyb
se přesune z `apply_with` do volajících; po přepnutí plochy ho filtruje `SpaceLog` (zapíše
chybu jen při změně).

**Tech Stack:** Rust 1.100.1 (edice 2024), Tauri 2.13, objc2 (přes `awp-macos`).

**Spec:** `docs/superpowers/specs/2026-12-15-pozadi-na-vsech-plochach-design.md` (hlavní návrh
`docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`, kap. 7.5). Story:
https://github.com/malcoolm/awp-trimmer/issues/11

## Global Constraints

- `unsafe` jen v `awp-macos` (tento plán žádný nepřidává). Clippy `-D warnings`;
  `cargo xtask check` končí „všechny kontroly prošly“.
- Texty, komentáře a dokumentace česky; commity anglicky s `(#11)`, poslední `(closes #11)`;
  práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- AppKit (`displays`, `set_wallpaper`) jen v hlavním vlákně s `MainThreadMarker`.
- Po přepnutí plochy: nic se nerenderuje, žádné dotazování, AppleScript ani zápis do úložiště
  pozadí macOS; menu, okno ani `CurrentSetup` se nemění.
- Výpis po ustálení a při startu zůstává jako dnes: úspěch „pozadí sestavy {název} nastaveno“,
  neznámá „sestava {název} je nová, pozadí se nemění“, chyby na stderr.

## Review Focus

1. Otevření víka / připojení monitoru / probuzení: `SpaceChanged` přijde 7–9 ms před dávkou
   `DisplaysChanged` (macos-overeni body 7, 9), při probuzení uprostřed ní (bod 18) – nesmí
   nastavit řezy rozpadající se sestavy ani zdvojit výpis. Nastavení po přepnutí plochy se
   proto odloží o `SPACE_DELAY` (200 ms, vlastní `Settle`) a teprve v hlavním vlákně se
   zkontroluje `is_pending()` ustálení sestavy; pokrývá test `pending_until_action_runs`
   (Task 1) a podmínka v Tasku 2.
2. Chyba při každém přepnutí plochy (smazaný řez) nesmí zaplavit log; pokrývají testy `SpaceLog`
   (Task 1).
3. Oprava řezu (`awp-probe slice`) po zapsané chybě: další chyba se musí znovu zapsat; pokrývá
   `space_log_success_resets` (Task 1).
4. Přepnutí plochy u neznámé sestavy: nic nenastaví ani nezapíše; ruční bod (Task 3).
5. Výpis chyb po ustálení se přesunem z `apply_with` neztratí; pokrývá test
   `describe_failure_texts` (Task 1).

---

### Task 1: Příznak ustálení, popis chyby a `SpaceLog`

**Files:**
- Modify: `crates/app/src/mac/settle.rs`
- Modify: `crates/app/src/mac/sync.rs`
- Create: `crates/app/src/mac/space.rs`
- Modify: `crates/app/src/mac/mod.rs` (`pub mod space;`)

**Interfaces:**
- Produces:
  - `Settle::is_pending(&self) -> bool` – true od `trigger` do chvíle, kdy poslední spuštění
    doběhne odpočet (nastaví se těsně **před** voláním akce, aby test byl deterministický).
    Implementace: druhý `Arc<AtomicU64>` `settled`; vlákno, jehož generace je poslední, uloží
    `settled = mine` a pak zavolá `f`; `is_pending` = `generation != settled`.
  - `Applied::failure(&self) -> Option<String>` v `sync.rs`: řádek logu pro neúspěch –
    `Unreadable(t)` → `"stav aplikace nejde přečíst, pozadí se nemění: {t}"`,
    `Failed(t)` → `"řezy sestavy nejde nastavit, pozadí se nemění: {t}"`, jinak `None`.
  - `apply_with` už nic nevypisuje (chyby `set` jen sbírá do `Failed`, spojené `"; "`, každá
    ve tvaru `"pozadí displeje {id} nejde nastavit: {e}"` jako dnes); `sync` vypíše
    `applied.failure()` na stderr (spolu s dosavadním výpisem úspěchu a neznámé sestavy).
  - `space::SpaceLog` (`Default`) s `fn report(&mut self, failure: Option<String>) -> Option<String>`:
    vrátí řádek k vypsání, jen když je `failure` `Some` a liší se od posledního vráceného;
    `None` (úspěch nebo neznámá) paměť vynuluje a vrátí `None`.

- [ ] **Step 1: Napiš padající testy**

V `settle.rs`:
```rust
#[test]
fn not_pending_initially() {
    assert!(!Settle::new(DELAY).is_pending());
}

#[test]
fn pending_until_action_runs() {
    let settle = Settle::new(DELAY);
    let (tx, rx) = mpsc::channel();
    settle.trigger(move || tx.send(()).unwrap());
    assert!(settle.is_pending());
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(!settle.is_pending());
}

#[test]
fn burst_pending_until_last() {
    let settle = Settle::new(DELAY);
    let (tx, rx) = mpsc::channel();
    settle.trigger(|| {});
    thread::sleep(Duration::from_millis(100));
    settle.trigger(move || tx.send(()).unwrap());
    thread::sleep(DELAY); // první odpočet doběhl, druhý ještě ne
    assert!(settle.is_pending());
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(!settle.is_pending());
}
```
V `sync.rs`:
```rust
#[test]
fn describe_failure_texts() {
    assert_eq!(Applied::Set.failure(), None);
    assert_eq!(Applied::Unknown.failure(), None);
    assert_eq!(
        Applied::Unreadable("x".into()).failure().as_deref(),
        Some("stav aplikace nejde přečíst, pozadí se nemění: x")
    );
    assert_eq!(
        Applied::Failed("y".into()).failure().as_deref(),
        Some("řezy sestavy nejde nastavit, pozadí se nemění: y")
    );
}
```
V `space.rs`:
```rust
#[test]
fn space_log_reports_first_error() {
    let mut log = SpaceLog::default();
    assert_eq!(log.report(Some("a".into())).as_deref(), Some("a"));
}

#[test]
fn space_log_silences_repeat() {
    let mut log = SpaceLog::default();
    log.report(Some("a".into()));
    assert_eq!(log.report(Some("a".into())), None);
    assert_eq!(log.report(Some("b".into())).as_deref(), Some("b"));
}

#[test]
fn space_log_success_resets() {
    let mut log = SpaceLog::default();
    log.report(Some("a".into()));
    assert_eq!(log.report(None), None);
    assert_eq!(log.report(Some("a".into())).as_deref(), Some("a"));
}
```

- [ ] **Step 2: Ověř, že padají**

Run: `cargo test -p awp-trimmer`
Expected: chyba překladu – `is_pending`, `failure`, `SpaceLog` neexistují.

- [ ] **Step 3: Implementuj** podle Interfaces; doc komentáře česky. U `is_pending` uveď
souběh z dokumentace `Settle` (starší akce může proběhnout taky – nevadí, akce je idempotentní).

- [ ] **Step 4: Ověř**

Run: `cargo test -p awp-trimmer` a `cargo xtask check`
Expected: všechny testy prošly; „všechny kontroly prošly“. Stávající testy `apply_*` beze změny
procházejí.

- [ ] **Step 5: Commit**

`feat(app): settle pending flag, failure descriptions and space log (#11)`

### Task 2: Nastavení řezů po přepnutí plochy

**Files:**
- Modify: `crates/app/src/mac/sync.rs`
- Modify: `crates/app/src/mac/watch.rs`
- Modify: `docs/testing-sestavy.md`

**Interfaces:**
- Consumes: `Settle::is_pending`, `Applied::failure`, `SpaceLog::report` (Task 1).
- Produces:
  - `sync.rs`: `pub fn reapply(mtm: MainThreadMarker, store: Option<&Store>) -> Applied` –
    přečte displeje, sestavu a nastaví řezy; nic nevypisuje. Chyba čtení displejů →
    `Applied::Unreadable("čtení displejů selhalo: {e}")`, chybějící úložiště →
    `Applied::Unreadable("úložiště nejde najít")`. Čtení + nastavení sdílí se `sync` jedna
    vnitřní funkce (žádná duplikace `apply_with`/`set_wallpaper` volání); `sync` si dál
    vypisuje a skládá `SetupView` jako dnes.
  - `watch.rs`: větev `SystemEvent::SpaceChanged`: když `settle.is_pending()`, nic; jinak
    `MainThreadMarker::new()` (handler běží v hlavní frontě; při `None` vypiš chybu a skonči),
    `reapply(mtm, app.state::<AppStore>().0.as_ref())` a `failure()` předej `SpaceLog` v
    `thread_local!` (vedle `WATCHER`); vrácený řádek vypiš na stderr. Komentář česky: reaguje
    se jen na notifikaci, menu a okno se nemění, během ustálení řeší nastavení `refresh`.
    Úspěch ani neznámá sestava se nevypisují. Odstraň komentář „reaguje se na něj až v #11“.

- [ ] **Step 1: Implementuj `reapply`** a sdílenou vnitřní funkci v `sync.rs`.
- [ ] **Step 2: Implementuj větev `SpaceChanged`** ve `watch.rs`; uprav doc komentář modulu
  (zmínka o přepnutí plochy).
- [ ] **Step 3: Přidej do `docs/testing-sestavy.md`** sekci „Pozadí na všech plochách
  (story #11)“ se sloupcem Výsledek prázdným. Příprava: „Monitory mají samostatné plochy“
  zapnuté, na každém Dellu aspoň 2 plochy, řezy obou sestav (s notebookem i bez) nakrájené,
  `cargo xtask dev`. Body:
  1. změním sestavu (zavřu notebook), pak přepnu na jinou plochu Dellu (Ctrl+→) → do chvíle
     má plocha řezy aktuální sestavy, krátké bliknutí je přijatelné;
  2. totéž na druhém Dellu;
  3. otevřu notebook a projdu plochy všech displejů → všude řezy sestavy s notebookem;
  4. otevřu aplikaci na celou obrazovku a zavřu ji → plocha pod ní má řezy aktuální sestavy;
  5. přepínám plochy sem a tam → v logu nepřibývají řádky (úspěch se nevypisuje);
  6. neznámá sestava (odpojený Dell), přepnu plochu → pozadí se nemění, log beze změny;
  7. smažu řez známé sestavy (konkrétní soubor podle `state.json`), přepnu do ní a pak
     několikrát přepnu plochu → v logu chyba jen jednou;
  8. po bodu 7 obnovím řezy `awp-probe slice` a přepnu plochu → pozadí se nastaví;
  9. zavřu a otevřu notebook → v logu jen jeden řádek „pozadí sestavy … nastaveno“
     (přepnutí plochy během ustálení se neprojeví).
- [ ] **Step 4: Ověř**

Run: `cargo xtask check` → „všechny kontroly prošly“. Smoke: `cargo xtask dev` na pozadí
několik sekund, stderr bez chyb, ukonči podle PID.

- [ ] **Step 5: Commit**

`feat(app): reapply stored slices on space change (#11)`

### Task 3: Ověření na sestavě

- [ ] Uživatel projde body z Tasku 2 na sestavě 2× 24" + notebook (`cargo xtask dev`); výsledky
  zapsat do `docs/testing-sestavy.md` a commit
  `docs: wallpaper on all spaces verified on real setup (closes #11)`.
