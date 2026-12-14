//! Úložiště aplikace: známé sestavy a jejich řezy (`state.json` v adresáři aplikace).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::display::PixelSize;
use crate::setup::{SetupId, SetupMember};

/// Verze formátu `state.json`.
pub const STATE_VERSION: u32 = 1;

const STATE_FILE: &str = "state.json";
const STATE_TMP_FILE: &str = "state.json.tmp";

/// Uložený řez pro jednoho člena sestavy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredSlice {
    pub member: SetupMember,
    /// Cesta k PNG relativní k úložišti, s oddělovačem `/`.
    pub file: String,
    pub pixel_size: PixelSize,
}

/// Známá sestava a její řezy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredSetup {
    pub id: SetupId,
    pub slices: Vec<StoredSlice>,
}

/// Obsah `state.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    pub setups: Vec<StoredSetup>,
}

impl Default for State {
    fn default() -> State {
        State {
            version: STATE_VERSION,
            setups: Vec::new(),
        }
    }
}

impl State {
    /// Záznam sestavy se zadaným id.
    pub fn find(&self, id: &SetupId) -> Option<&StoredSetup> {
        self.setups.iter().find(|s| &s.id == id)
    }

    /// Uloží záznam; záznam se stejným id nahradí.
    pub fn record(&mut self, setup: StoredSetup) {
        match self.setups.iter_mut().find(|s| s.id == setup.id) {
            Some(existing) => *existing = setup,
            None => self.setups.push(setup),
        }
    }
}

/// Chyba úložiště.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("úložiště nejde přečíst nebo zapsat ({path}): {message}")]
    Io { path: PathBuf, message: String },
    #[error("stav aplikace je poškozený: {0}")]
    Parse(String),
    #[error("stav aplikace má nepodporovanou verzi {0}")]
    UnsupportedVersion(u32),
    #[error("sestava nemá řez pro displej {0}")]
    MissingSlice(String),
    #[error("soubor řezu neexistuje: {0}")]
    MissingFile(PathBuf),
    #[error("řez {file} má rozlišení {actual:?}, displej má {expected:?}")]
    SizeMismatch {
        file: PathBuf,
        expected: PixelSize,
        actual: PixelSize,
    },
}

/// FNV-1a, 64 bitů.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

/// Stabilní klíč sestavy (16 malých hex znaků), název adresáře s jejími řezy.
pub fn setup_key(id: &SetupId) -> String {
    let bytes = serde_json::to_vec(id).expect("serializace SetupId nemůže selhat");
    format!("{:016x}", fnv1a64(&bytes))
}

/// Adresář úložiště aplikace.
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Store {
        Store { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Načte stav; chybějící `state.json` je prázdný stav.
    pub fn load(&self) -> Result<State, StoreError> {
        let path = self.root.join(STATE_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(State::default()),
            Err(e) => return Err(io_error(path, &e)),
        };
        let state: State =
            serde_json::from_str(&text).map_err(|e| StoreError::Parse(e.to_string()))?;
        if state.version != STATE_VERSION {
            return Err(StoreError::UnsupportedVersion(state.version));
        }
        Ok(state)
    }

    /// Uloží stav atomicky (dočasný soubor ve stejném adresáři a přejmenování).
    pub fn save(&self, state: &State) -> Result<(), StoreError> {
        std::fs::create_dir_all(&self.root).map_err(|e| io_error(self.root.clone(), &e))?;
        let json =
            serde_json::to_vec_pretty(state).map_err(|e| StoreError::Parse(e.to_string()))?;
        let tmp = self.root.join(STATE_TMP_FILE);
        let path = self.root.join(STATE_FILE);
        let result = write_synced(&tmp, &json)
            .map_err(|e| io_error(tmp.clone(), &e))
            .and_then(|()| std::fs::rename(&tmp, &path).map_err(|e| io_error(path, &e)));
        if result.is_err() {
            // Úklid dočasného souboru, chyba zápisu se vrací dál.
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

/// Zapíše soubor a před návratem ho synchronizuje na disk.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn io_error(path: PathBuf, e: &std::io::Error) -> StoreError {
    StoreError::Io {
        path,
        message: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, DELL_L, DELL_R};
    use crate::setup::Setup;

    fn stored(n: u32) -> StoredSetup {
        let setup = fixtures::verified_setup();
        StoredSetup {
            id: setup.id(),
            slices: setup
                .displays
                .iter()
                .take(2)
                .enumerate()
                .map(|(i, d)| StoredSlice {
                    member: d.member.clone(),
                    file: format!("rendered/k/{n}-{i}.png"),
                    pixel_size: PixelSize {
                        width: 10,
                        height: 20,
                    },
                })
                .collect(),
        }
    }

    #[test]
    fn fnv_known_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    }

    #[test]
    fn setup_key_is_stable_hex() {
        let id = fixtures::verified_setup().id();
        let key = setup_key(&id);
        assert_eq!(key.len(), 16);
        assert!(key.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(key, setup_key(&id));
        let dells = Setup::from_displays(&[
            fixtures::dell(1, DELL_L, 0.0, 0.0),
            fixtures::dell(2, DELL_R, 2560.0, 0.0),
        ]);
        assert_ne!(key, setup_key(&dells.id()));
    }

    #[test]
    fn setup_key_pinned() {
        // Hlídá tiché změny serializace `SetupId`: ty by osiřely uložené řezy.
        assert_eq!(
            setup_key(&fixtures::verified_setup().id()),
            "a3ded7676d2cbd74"
        );
    }

    #[test]
    fn save_overwrites_existing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let mut a = State::default();
        a.record(stored(1));
        store.save(&a).unwrap();
        let mut b = State::default();
        b.record(stored(2));
        store.save(&b).unwrap();
        assert_eq!(store.load().unwrap(), b);
        assert!(!dir.path().join("state.json.tmp").exists());
    }

    #[test]
    fn missing_state_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let state = Store::new(dir.path().to_path_buf()).load().unwrap();
        assert_eq!(state, State::default());
    }

    #[test]
    fn state_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let mut state = State::default();
        state.record(stored(1));
        store.save(&state).unwrap();
        assert_eq!(store.load().unwrap(), state);
    }

    #[test]
    fn save_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("nový").join("kořen");
        let store = Store::new(root.clone());
        store.save(&State::default()).unwrap();
        assert!(root.join("state.json").is_file());
        assert!(!root.join("state.json.tmp").exists());
    }

    #[test]
    fn record_replaces_same_setup() {
        let mut state = State::default();
        state.record(stored(1));
        state.record(stored(2));
        assert_eq!(state.setups.len(), 1);
        assert_eq!(state.setups[0].slices[0].file, "rendered/k/2-0.png");
        let mut other = stored(3);
        other.id = Setup::from_displays(&[fixtures::dell(1, DELL_L, 0.0, 0.0)]).id();
        state.record(other);
        assert_eq!(state.setups.len(), 2);
    }

    #[test]
    fn corrupt_state_is_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("state.json"), "{").unwrap();
        let err = Store::new(dir.path().to_path_buf()).load().unwrap_err();
        assert!(matches!(err, StoreError::Parse(_)));
    }

    #[test]
    fn unknown_version_is_error() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("state.json"),
            r#"{"version": 2, "setups": []}"#,
        )
        .unwrap();
        let err = Store::new(dir.path().to_path_buf()).load().unwrap_err();
        assert!(matches!(err, StoreError::UnsupportedVersion(2)));
    }
}
