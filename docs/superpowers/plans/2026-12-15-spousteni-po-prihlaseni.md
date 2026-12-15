# Spouštění po přihlášení – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zaškrtávací položka „Spouštět po přihlášení“ v menu lišty zapíná a vypíná
spouštění aplikace po přihlášení a vždy ukazuje skutečný stav ze systému (story #13).

**Architecture:** `awp-macos` dostane modul `login.rs` nad `SMAppService.mainAppService`
(crate `objc2-service-management`) a čistou funkci, která podle cesty k binárce pozná, zda
spouštění po přihlášení vůbec jde (sestavená `.app`, ne přemístěná Gatekeeperem). Aplikace
v `mac/login.rs` z dostupnosti a stavu odvodí podobu položky menu a akci po kliknutí;
`tray.rs` položku přidá a obnoví ji při najetí myší na ikonu, kliknutí na ni a po změně.

**Tech Stack:** Rust (edice 2024), Tauri 2.13, objc2 0.6, objc2-service-management 0.3.

**Spec:** návrh `docs/superpowers/specs/2026-12-11-awp-trimmer-design.md`, kap. 7.8 (menu
v liště) a 7.10 (`SMAppService`, macOS 13+). Samostatný návrh není (velikost S). Story:
https://github.com/malcoolm/awp-trimmer/issues/13

**Rozhodnutí: přímé `SMAppService`, ne plugin Tauri autostart.** Stabilní
`tauri-plugin-autostart` 2.7 umí na macOS jen LaunchAgent (plist v `~/Library/LaunchAgents`,
v Nastavení jen jako „Povolit na pozadí“) nebo AppleScript (System Events, žádá oprávnění
k automatizaci). Kritérium „Nastavení → Obecné → Otevřít po přihlášení“ splní jen
`SMAppService.mainAppService`. Přímé volání jsou čtyři metody a jedna závislost z rodiny
objc2, kterou už `awp-macos` používá.

## Global Constraints

- `unsafe` jen v `crates/awp-macos`, každý blok s komentářem `// SAFETY:`. Clippy
  `-D warnings`; `cargo xtask check` končí „všechny kontroly prošly“.
- `awp-macos` se musí dál sestavit (prázdná) na Linuxu a Windows: nová závislost jen pod
  `[target.'cfg(target_os = "macos")'.dependencies]`, nový modul pod `#[cfg(target_os = "macos")]`.
- Texty, komentáře a dokumentace česky; commity anglicky s `(#13)`, poslední `(closes #13)`;
  práce na `main`; commit končí prázdným řádkem a
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Žádné dotazování v časovači; stav se čte jen na pokyn uživatele (najetí na ikonu, kliknutí).
- Chyby se vypisují na stderr jako jinde v aplikaci (`eprintln!`), aplikace kvůli nim nespadne.
- Texty položky menu přesně:
  - `Spouštět po přihlášení` (dostupné; zaškrtnuté, když je zapnuto)
  - `Spouštět po přihlášení – povolit v Nastavení` (systém čeká na schválení)
  - `Spouštět po přihlášení (nejdřív přesuňte do Aplikací)` (neaktivní; přemístěná aplikace)
  - `Spouštět po přihlášení (jen v sestavené aplikaci)` (neaktivní; `cargo xtask dev`)

## Review Focus

1. **Aplikace spuštěná ze Stažených** (právě takhle ji spustil tester #12): Gatekeeper ji
   spouští z náhodné cesty `…/AppTranslocation/…`; registrace by ukazovala na cestu, která
   po restartu neexistuje. Položka musí být neaktivní s nápovědou o přesunu. Test
   `translocated_app_is_unavailable` (Task 1) a `menu_for_translocated` (Task 2).
2. **Vývojové spuštění `cargo xtask dev`** (binárka mimo `.app`): `mainAppService` nemá
   bundle; nic nesmí spadnout ani registrovat holou binárku. Testy `bare_binary_is_unavailable`
   (Task 1), `status_does_not_panic_outside_bundle` (Task 1), `menu_for_dev_build` (Task 2).
3. **Uživatel vypne položku v Nastavení za běhu aplikace**: menu nesmí ukazovat zastaralé
   zaškrtnutí. Obnova při `TrayIconEvent::Enter`/`Click` (Task 2) a ruční bod 3 (Task 3).
4. **Systém žádá schválení (`RequiresApproval`)**: kliknutí nesmí znovu registrovat, ale
   otevřít Nastavení → Přihlašovací položky. Test `click_when_needs_approval_opens_settings`
   (Task 2).
5. **Registrace selže** (např. ad-hoc podpis, MDM): zaškrtnutí se nesmí rozejít se
   skutečností – po každém kliknutí se položka znovu nastaví podle `login_item_status()`,
   ne podle toho, co Tauri samo přepnulo. Test `menu_follows_status_not_click` (Task 2).

---

### Task 1: `SMAppService` v `awp-macos`

**Files:**
- Modify: `crates/awp-macos/Cargo.toml` (do macOS závislostí
  `objc2-service-management = { version = "0.3", default-features = false, features = ["std", "SMAppService", "objc2", "objc2-foundation"] }`)
- Create: `crates/awp-macos/src/login.rs`
- Modify: `crates/awp-macos/src/lib.rs` (modul + re-exporty, vše pod `cfg(target_os = "macos")`)
- Create: `crates/awp-macos/tests/login.rs` (běžný harness – nevolá AppKit)

**Interfaces:**
- Produces:
  ```rust
  /// Stav spouštění po přihlášení podle systému.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum LoginItem { On, Off, NeedsApproval }

  /// Proč spouštění po přihlášení nejde nastavit.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum LoginUnavailable { Translocated, NotBundle }

  pub fn login_availability(exe: &Path) -> Result<(), LoginUnavailable>;
  pub fn login_item_status() -> LoginItem;
  pub fn set_login_item(enabled: bool) -> Result<LoginItem, MacError>;
  pub fn open_login_items_settings();
  ```
  Vše re-exportované z kořene crate.

- [ ] **Step 1: Napsat padající testy**

Unit testy v `login.rs` (`#[cfg(test)] mod tests`):

```rust
#[test]
fn bundled_app_is_available() {
    let exe = Path::new("/Applications/AWP Trimmer.app/Contents/MacOS/awp-trimmer");
    assert_eq!(login_availability(exe), Ok(()));
}

#[test]
fn app_in_home_folder_is_available() {
    let exe = Path::new("/Users/mira/Downloads/AWP Trimmer.app/Contents/MacOS/awp-trimmer");
    assert_eq!(login_availability(exe), Ok(()));
}

#[test]
fn translocated_app_is_unavailable() {
    let exe = Path::new(
        "/private/var/folders/xy/abc/T/AppTranslocation/1234-ABCD/d/AWP Trimmer.app/Contents/MacOS/awp-trimmer",
    );
    assert_eq!(login_availability(exe), Err(LoginUnavailable::Translocated));
}

#[test]
fn bare_binary_is_unavailable() {
    let exe = Path::new("/Users/dev/awp-trimmer/target/debug/awp-trimmer");
    assert_eq!(login_availability(exe), Err(LoginUnavailable::NotBundle));
}

#[test]
fn macos_folder_outside_app_is_unavailable() {
    let exe = Path::new("/tmp/Contents/MacOS/awp-trimmer");
    assert_eq!(login_availability(exe), Err(LoginUnavailable::NotBundle));
}
```

Integrační `tests/login.rs`:

```rust
#[cfg(target_os = "macos")]
#[test]
fn status_does_not_panic_outside_bundle() {
    // Testovací binárka není v .app; stav se musí přečíst bez pádu (hodnota nezáleží).
    let _ = awp_macos::login_item_status();
}
```

- [ ] **Step 2: Ověřit, že testy selžou**

Run: `cargo test -p awp-macos --lib login && cargo test -p awp-macos --test login`
Expected: chyba překladu – `login_availability`, `LoginUnavailable`, `login_item_status` neexistují.

- [ ] **Step 3: Implementovat `login.rs`**

- `login_availability`: nejdřív `Translocated`, když některá složka cesty je přesně
  `AppTranslocation`; pak `Ok(())` jen když rodič binárky je `MacOS`, jeho rodič `Contents`
  a jeho rodič má příponu `.app`; jinak `NotBundle`. Čistá funkce, žádné volání systému.
- `login_item_status`: `SMAppService::mainAppService().status()`; `Enabled` → `On`,
  `RequiresApproval` → `NeedsApproval`, `NotRegistered`, `NotFound` a neznámé hodnoty → `Off`.
- `set_login_item(true)` → `registerAndReturnError`, `false` → `unregisterAndReturnError`;
  chybu převést na `MacError::Api(err.localizedDescription().to_string())`; při úspěchu vrátit
  `login_item_status()`.
- `open_login_items_settings`: `SMAppService::openSystemSettingsLoginItems()`.
- Každé volání je `unsafe` v bindingu; `// SAFETY:` vysvětlí, že jde o třídní/instanční metody
  bez argumentů nebo s platným objektem z `mainAppService`, dostupné od macOS 13 (podpora od 14).

- [ ] **Step 4: Ověřit, že testy projdou a crate se sestaví**

Run: `cargo test -p awp-macos --lib login && cargo test -p awp-macos --test login && cargo xtask check`
Expected: testy PASS, „všechny kontroly prošly“.

- [ ] **Step 5: Commit**

```bash
git add crates/awp-macos Cargo.lock
git commit -m "feat(macos): login item via SMAppService (#13)"
```

### Task 2: Položka „Spouštět po přihlášení“ v menu lišty

**Files:**
- Create: `crates/app/src/mac/login.rs`
- Modify: `crates/app/src/mac/mod.rs` (`pub mod login;`)
- Modify: `crates/app/src/mac/tray.rs` (položka, obsluha kliknutí, obnova při událostech ikony,
  doplnit popis modulu)

**Interfaces:**
- Consumes: z Tasku 1 `LoginItem`, `LoginUnavailable`, `login_availability`,
  `login_item_status`, `set_login_item`, `open_login_items_settings`.
- Produces (v `mac/login.rs`):
  ```rust
  /// Jak má položka menu vypadat.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct LoginMenu { pub text: &'static str, pub enabled: bool, pub checked: bool }

  /// Co udělat po kliknutí na položku.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum LoginClick { Register, Unregister, OpenSettings, Nothing }

  pub fn login_menu(availability: Result<(), LoginUnavailable>, status: LoginItem) -> LoginMenu;
  pub fn login_click(availability: Result<(), LoginUnavailable>, status: LoginItem) -> LoginClick;
  ```
  V `tray.rs`: `TrayMenu` dostane pole `login: CheckMenuItem<Wry>` a metodu
  `pub fn show_login(&self)`, která přečte `login_availability(&current_exe)` a
  `login_item_status()` (jen když je dostupné; jinak stav `Off`) a nastaví text, `enabled`
  i `checked` podle `login_menu`. Když `std::env::current_exe()` selže, bere se jako
  `NotBundle`.

- [ ] **Step 1: Napsat padající testy** (v `mac/login.rs`)

```rust
const OK: Result<(), LoginUnavailable> = Ok(());

#[test]
fn menu_when_on() {
    assert_eq!(login_menu(OK, LoginItem::On),
        LoginMenu { text: "Spouštět po přihlášení", enabled: true, checked: true });
}

#[test]
fn menu_when_off() {
    assert_eq!(login_menu(OK, LoginItem::Off),
        LoginMenu { text: "Spouštět po přihlášení", enabled: true, checked: false });
}

#[test]
fn menu_when_needs_approval() {
    assert_eq!(login_menu(OK, LoginItem::NeedsApproval),
        LoginMenu { text: "Spouštět po přihlášení – povolit v Nastavení", enabled: true, checked: false });
}

#[test]
fn menu_for_translocated() {
    assert_eq!(login_menu(Err(LoginUnavailable::Translocated), LoginItem::On),
        LoginMenu { text: "Spouštět po přihlášení (nejdřív přesuňte do Aplikací)", enabled: false, checked: false });
}

#[test]
fn menu_for_dev_build() {
    assert_eq!(login_menu(Err(LoginUnavailable::NotBundle), LoginItem::Off),
        LoginMenu { text: "Spouštět po přihlášení (jen v sestavené aplikaci)", enabled: false, checked: false });
}

#[test]
fn click_toggles() {
    assert_eq!(login_click(OK, LoginItem::Off), LoginClick::Register);
    assert_eq!(login_click(OK, LoginItem::On), LoginClick::Unregister);
}

#[test]
fn click_when_needs_approval_opens_settings() {
    assert_eq!(login_click(OK, LoginItem::NeedsApproval), LoginClick::OpenSettings);
}

#[test]
fn click_when_unavailable_does_nothing() {
    assert_eq!(login_click(Err(LoginUnavailable::Translocated), LoginItem::On), LoginClick::Nothing);
    assert_eq!(login_click(Err(LoginUnavailable::NotBundle), LoginItem::Off), LoginClick::Nothing);
}

#[test]
fn menu_follows_status_not_click() {
    // Registrace selhala: stav zůstal Off, položka se odškrtne, i když ji Tauri po kliknutí zaškrtlo.
    assert!(!login_menu(OK, LoginItem::Off).checked);
}
```

- [ ] **Step 2: Ověřit, že testy selžou**

Run: `cargo test -p awp-trimmer login`
Expected: chyba překladu – `login_menu`, `login_click`, `LoginMenu` neexistují.

- [ ] **Step 3: Implementovat `login_menu` a `login_click`**

Nedostupné → texty z Global Constraints, `enabled: false, checked: false`, `Nothing`.
Dostupné → podle stavu jako v testech.

- [ ] **Step 4: Ověřit, že testy projdou**

Run: `cargo test -p awp-trimmer login`
Expected: PASS.

- [ ] **Step 5: Zapojit do `tray.rs`**

- `CheckMenuItem::with_id(app, "po-prihlaseni", "Spouštět po přihlášení", true, false, None::<&str>)`
  mezi „Otevřít AWP Trimmer“ a oddělovač před „Ukončit“; v `create_tray` po sestavení
  `TrayMenu` zavolat `show_login()`.
- `on_menu_event` pro `"po-prihlaseni"`: podle `login_click(...)` zavolat `set_login_item(true)`
  (a když vrátí `NeedsApproval`, i `open_login_items_settings()`), `set_login_item(false)`,
  `open_login_items_settings()` nebo nic; chybu vypsat
  `eprintln!("spouštění po přihlášení nejde změnit: {e}")`; vždy potom
  `app.try_state::<TrayMenu>()` → `show_login()` (vrátí zaškrtnutí podle systému).
- `TrayIconBuilder::on_tray_icon_event`: na `TrayIconEvent::Enter { .. }` a
  `TrayIconEvent::Click { .. }` zavolat `show_login()` přes `try_state` (stav se tak obnoví
  před otevřením menu, i když se volba změnila v Nastavení).
- Popis modulu `tray.rs` doplnit o „Spouštět po přihlášení“.

- [ ] **Step 6: Ověřit celé**

Run: `cargo xtask check`
Expected: „všechny kontroly prošly“.
Run: `cargo xtask dev` – v menu je neaktivní „Spouštět po přihlášení (jen v sestavené aplikaci)“.

- [ ] **Step 7: Commit**

```bash
git add crates/app
git commit -m "feat(app): launch at login toggle in tray menu (#13)"
```

### Task 3: Dokumentace a ruční ověření

**Files:**
- Modify: `docs/testing-sestavy.md` (nová sekce „Spouštění po přihlášení (story #13)“)
- Modify: `README.md` (instalace bod 4: zmínka o volbě v menu; „Co aplikace zatím umí“)

- [ ] **Step 1: Kontrolní body** – tabulka ve stylu sekce „Vydání“, příprava: aplikace
  z `cargo xtask dist` (zip rozbalený a přesunutý do Aplikací, povolená):

| # | Když … | pak … |
|---|---|---|
| 1 | v menu zaškrtnu Spouštět po přihlášení | v Nastavení → Obecné → Otevřít po přihlášení je AWP Trimmer |
| 2 | odhlásím se a přihlásím (nebo restartuji) | aplikace je sama v liště, pozadí sestavy je nastavené |
| 3 | v Nastavení AWP Trimmer odeberu a pak najedu na ikonu v liště a otevřu menu | položka není zaškrtnutá |
| 4 | volbu v menu odškrtnu, odhlásím se a přihlásím | aplikace se nespustí |
| 5 | spustím aplikaci přímo ze Stažených (bez přesunu) | položka je neaktivní „(nejdřív přesuňte do Aplikací)“ |
| 6 | spustím `cargo xtask dev` | položka je neaktivní „(jen v sestavené aplikaci)“ |

- [ ] **Step 2: README** – bod 4 instalace doplnit: „Spouštění po přihlášení se zapíná v menu
  v liště (aplikace musí být ve složce Aplikace).“; do „Co aplikace zatím umí“ přidat totéž.

- [ ] **Step 3: Commit dokumentace**

```bash
git add README.md docs/testing-sestavy.md
git commit -m "docs: launch at login checklist and readme (#13)"
```

- [ ] **Step 4: Závěrečná kontrola (review) celé story a oprava všech nálezů včetně drobností.**

- [ ] **Step 5: Ruční ověření se správcem produktu podle bodů 1–6, zápis výsledků,
  commit `docs: launch at login test results (closes #13)` a push; na nástěnce Hotovo.**
