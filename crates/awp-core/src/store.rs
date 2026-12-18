//! Úložiště aplikace: známé sestavy a jejich řezy (`state.json` v adresáři aplikace).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::bezel::StoredMonitor;
use crate::display::PixelSize;
use crate::layout::StoredLayout;
use crate::setup::{Setup, SetupId, SetupMember};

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
    /// Kopie zdrojového obrázku v knihovně (cesta relativní k úložišti); chybí u sestav
    /// nastavených mimo aplikaci.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Rozmístění displejů, se kterým se řezy krájely; chybí u sestav z verzí do 0.4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<StoredLayout>,
}

/// Obsah `state.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    pub setups: Vec<StoredSetup>,
    /// Rámečky monitorů (#29); starý stav je nemá.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<StoredMonitor>,
}

impl Default for State {
    fn default() -> State {
        State {
            version: STATE_VERSION,
            setups: Vec::new(),
            monitors: Vec::new(),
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
    #[error("neplatná cesta k řezu: {0}")]
    InvalidPath(String),
    #[error("soubor řezu neexistuje: {0}")]
    MissingFile(PathBuf),
    #[error("řez {} má rozlišení {actual}, displej má {expected}", file.display())]
    SizeMismatch {
        file: PathBuf,
        expected: PixelSize,
        actual: PixelSize,
    },
}

/// FNV-1a, 64 bitů.
pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

/// Stabilní klíč sestavy (16 malých hex znaků), název adresáře s jejími řezy.
pub fn setup_key(id: &SetupId) -> String {
    let bytes = serde_json::to_vec(id).expect("serializace SetupId nemůže selhat");
    format!("{:016x}", fnv1a64(&bytes))
}

/// Řez přiřazený displeji: co nastavit jako pozadí displeje `system_id`.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub system_id: u32,
    pub path: PathBuf,
}

/// Adresář úložiště aplikace. Všechny zápisy stavu jdou přes `update`, aby se souběžné
/// zápisy v jednom procesu neztratily.
pub struct Store {
    root: PathBuf,
    /// Zámek zápisu stavu (načti–uprav–ulož v `update`).
    lock: Mutex<()>,
}

impl Store {
    pub fn new(root: PathBuf) -> Store {
        Store {
            root,
            lock: Mutex::new(()),
        }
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

    /// Načte stav, upraví ho `f` a uloží, vše pod zámkem úložiště. Když stav nejde načíst,
    /// `f` se nezavolá a nic se nezapíše. Panika v `f` zámek neblokuje pro další zápisy.
    pub fn update<R>(&self, f: impl FnOnce(&mut State) -> R) -> Result<R, StoreError> {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.load()?;
        let result = f(&mut state);
        self.save(&state)?;
        Ok(result)
    }

    /// Uloží stav atomicky (dočasný soubor ve stejném adresáři a přejmenování). Mimo testy
    /// jen přes `update`.
    fn save(&self, state: &State) -> Result<(), StoreError> {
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

impl Store {
    /// Relativní cesta řezu: `rendered/<klíč>/<run>-<index>.png`.
    pub fn slice_file(id: &SetupId, run: u128, index: usize) -> String {
        format!("rendered/{}/{run}-{index}.png", setup_key(id))
    }

    /// Absolutní cesta k souboru zadanému relativně k úložišti (segmenty oddělené `/`).
    /// Očekává cestu vzniklou ze `slice_file`; cizí cesty ověřuje `assignments`.
    pub fn absolute(&self, file: &str) -> PathBuf {
        file.split('/')
            .fold(self.root.clone(), |path, segment| path.join(segment))
    }

    /// Adresář řezů sestavy: `<úložiště>/rendered/<klíč>`.
    fn setup_dir(&self, id: &SetupId) -> PathBuf {
        self.root.join("rendered").join(setup_key(id))
    }

    /// Vytvoří (je-li třeba) adresář řezů sestavy a vrátí jeho cestu.
    pub fn ensure_setup_dir(&self, id: &SetupId) -> Result<PathBuf, StoreError> {
        let dir = self.setup_dir(id);
        std::fs::create_dir_all(&dir).map_err(|e| io_error(dir.clone(), &e))?;
        Ok(dir)
    }

    /// Smaže řezy starších běhů; ponechá běh `keep_run` a nejnovější z ostatních (jedna
    /// předchozí generace, na kterou můžou odkazovat plochy, kam se ještě nepřepnulo).
    /// Soubory, které nejsou `<běh>-<cokoli>.png`, nechá. Chyby jen vypíše na stderr.
    pub fn prune(&self, id: &SetupId, keep_run: u128) {
        let dir = self.setup_dir(id);
        let run_of = |p: &Path| -> Option<u128> {
            if p.extension()? != "png" {
                return None;
            }
            p.file_stem()?.to_str()?.split('-').next()?.parse().ok()
        };
        let files: Vec<(u128, PathBuf)> = match std::fs::read_dir(&dir) {
            Ok(entries) => entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter_map(|p| run_of(&p).map(|run| (run, p)))
                .collect(),
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            Err(e) => {
                eprintln!("úklid řezů: {e}");
                return;
            }
        };
        let previous = files
            .iter()
            .map(|(run, _)| *run)
            .filter(|run| *run != keep_run)
            .max();
        for (run, path) in files {
            if run != keep_run
                && Some(run) != previous
                && let Err(e) = std::fs::remove_file(&path)
            {
                eprintln!("úklid řezů: {}: {e}", path.display());
            }
        }
    }

    /// Přiřadí řezy displejům sestavy, v pořadí `setup.displays`. Vše, nebo nic: chybějící
    /// řez, chybějící soubor nebo rozlišení jiné než u displeje je chyba.
    pub fn assignments(
        &self,
        setup: &Setup,
        stored: &StoredSetup,
    ) -> Result<Vec<Assignment>, StoreError> {
        setup
            .displays
            .iter()
            .map(|sd| {
                let slice = stored
                    .slices
                    .iter()
                    .find(|s| s.member == sd.member)
                    .ok_or_else(|| StoreError::MissingSlice(sd.display.name.clone()))?;
                if !is_plain_relative(&slice.file) {
                    return Err(StoreError::InvalidPath(slice.file.clone()));
                }
                let path = self.absolute(&slice.file);
                if !path.is_file() {
                    return Err(StoreError::MissingFile(path));
                }
                if slice.pixel_size != sd.display.pixel_size {
                    return Err(StoreError::SizeMismatch {
                        file: path,
                        expected: sd.display.pixel_size,
                        actual: slice.pixel_size,
                    });
                }
                Ok(Assignment {
                    system_id: sd.display.system_id,
                    path,
                })
            })
            .collect()
    }
}

/// Cesta bez prázdných, `.` a `..` segmentů a bez `:` a `\\` (žádný únik z úložiště).
pub(crate) fn is_plain_relative(file: &str) -> bool {
    file.split('/').all(|segment| {
        !segment.is_empty() && segment != "." && segment != ".." && !segment.contains([':', '\\'])
    })
}

/// Zapíše soubor a před návratem ho synchronizuje na disk.
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub(crate) fn io_error(path: PathBuf, e: &std::io::Error) -> StoreError {
    StoreError::Io {
        path,
        message: e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use crate::adjacency::adjacencies;
    use crate::fixtures::{self, DELL_L, DELL_R};
    use crate::layout::{StoredLayout, derive_layout};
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
            image: None,
            layout: None,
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
    fn state_without_image_loads() {
        let dir = tempfile::tempdir().unwrap();
        let setup = fixtures::verified_setup();
        let id_json = serde_json::to_string(&setup.id()).unwrap();
        // Tvar `state.json`, jak ho ukládaly verze bez pole `image`.
        let legacy = format!(
            r#"{{"version": 1, "setups": [{{"id": {id_json}, "slices": [
                {{"member": {member}, "file": "rendered/k/1-0.png",
                  "pixel_size": {{"width": 10, "height": 20}}}}]}}]}}"#,
            member = serde_json::to_string(&setup.displays[0].member).unwrap(),
        );
        std::fs::write(dir.path().join("state.json"), legacy).unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let loaded = store.load().unwrap();
        let found = loaded.find(&setup.id()).expect("sestava se načte");
        assert_eq!(found.image, None);
        assert_eq!(found.slices.len(), 1);
    }

    #[test]
    fn none_image_is_not_serialized() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::default();
        state.record(stored(1));
        let store = Store::new(dir.path().to_path_buf());
        store.save(&state).unwrap();
        let text = std::fs::read_to_string(dir.path().join("state.json")).unwrap();
        assert!(!text.contains("image"), "{text}");
        assert_eq!(store.load().unwrap(), state);
    }

    #[test]
    fn image_is_stored_and_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::default();
        let mut setup = stored(1);
        setup.image = Some("library/0123456789abcdef.png".to_string());
        state.record(setup);
        let store = Store::new(dir.path().to_path_buf());
        store.save(&state).unwrap();
        assert_eq!(store.load().unwrap(), state);
    }

    /// Záznam s vlastním id (jeden člen s pořadím `ordinal`), bez řezů.
    fn with_id(ordinal: u32) -> StoredSetup {
        StoredSetup {
            id: SetupId(vec![SetupMember {
                identities: Vec::new(),
                ordinal,
            }]),
            slices: Vec::new(),
            image: None,
            layout: None,
        }
    }

    #[test]
    fn state_without_layout_loads() {
        let dir = tempfile::tempdir().unwrap();
        // Tvar `state.json` z verze 0.4: s obrázkem, bez pole `layout`.
        std::fs::write(
            dir.path().join("state.json"),
            r#"{"version":1,"setups":[{"id":[],"slices":[],"image":"library/a.png"}]}"#,
        )
        .unwrap();
        let state = Store::new(dir.path().to_path_buf()).load().unwrap();
        assert_eq!(state.setups.len(), 1);
        assert_eq!(state.setups[0].layout, None);
        assert_eq!(state.setups[0].image.as_deref(), Some("library/a.png"));
    }

    #[test]
    fn none_layout_is_not_serialized() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        store.update(|s| s.record(stored(1))).unwrap();
        let text = std::fs::read_to_string(dir.path().join("state.json")).unwrap();
        assert!(!text.contains("layout"), "{text}");
    }

    #[test]
    fn layout_is_stored_and_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        let mut with_layout = stored(1);
        with_layout.layout = Some(StoredLayout {
            adjacency: adjacencies(&setup),
            layout: derive_layout(&setup, 15.0, &BTreeMap::new(), &BTreeMap::new()),
        });
        store.update(|s| s.record(with_layout.clone())).unwrap();
        assert_eq!(
            store.load().unwrap().find(&with_layout.id),
            Some(&with_layout)
        );
    }

    #[test]
    fn update_concurrent_writers_keep_all() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(Store::new(dir.path().to_path_buf()));
        let threads: Vec<_> = (0..2u32)
            .map(|t| {
                let store = std::sync::Arc::clone(&store);
                std::thread::spawn(move || {
                    for i in 0..25 {
                        store.update(|s| s.record(with_id(t * 100 + i))).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(store.load().unwrap().setups.len(), 50);
    }

    #[test]
    fn update_returns_closure_result() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        assert_eq!(store.update(|s| s.setups.len()).unwrap(), 0);
    }

    #[test]
    fn update_on_corrupt_state_does_not_call_closure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, "{").unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let err = store
            .update(|_| panic!("na poškozeném stavu se úprava nevolá"))
            .unwrap_err();
        assert!(matches!(err, StoreError::Parse(_)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    }

    #[test]
    fn update_after_panic_still_works() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.update(|_| panic!("úprava spadla"))
        }));
        assert!(panicked.is_err());
        store.update(|s| s.record(stored(1))).unwrap();
        assert_eq!(store.load().unwrap().setups.len(), 1);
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

    fn slices_for(store: &Store, setup: &Setup, run: u128) -> StoredSetup {
        let id = setup.id();
        let dir = store.ensure_setup_dir(&id).unwrap();
        StoredSetup {
            id: id.clone(),
            slices: setup
                .displays
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    std::fs::write(dir.join(format!("{run}-{i}.png")), b"x").unwrap();
                    StoredSlice {
                        member: d.member.clone(),
                        file: Store::slice_file(&id, run, i),
                        pixel_size: d.display.pixel_size,
                    }
                })
                .collect(),
            image: None,
            layout: None,
        }
    }

    #[test]
    fn slice_file_format() {
        let id = fixtures::verified_setup().id();
        let file = Store::slice_file(&id, 1700, 2);
        assert_eq!(file, format!("rendered/{}/1700-2.png", setup_key(&id)));
        let store = Store::new(PathBuf::from("kořen"));
        assert_eq!(
            store.absolute(&file),
            Path::new("kořen")
                .join("rendered")
                .join(setup_key(&id))
                .join("1700-2.png")
        );
    }

    #[test]
    fn prune_keeps_current_and_previous() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let id = fixtures::verified_setup().id();
        let sd = store.ensure_setup_dir(&id).unwrap();
        for run in [100, 200, 300] {
            for i in 0..2 {
                std::fs::write(sd.join(format!("{run}-{i}.png")), b"x").unwrap();
            }
        }
        std::fs::write(sd.join("poznamka.txt"), b"x").unwrap();
        store.prune(&id, 300);
        assert!(!sd.join("100-0.png").exists());
        assert!(!sd.join("100-1.png").exists());
        assert!(sd.join("200-0.png").exists());
        assert!(sd.join("300-1.png").exists());
        assert!(sd.join("poznamka.txt").exists());
    }

    #[test]
    fn prune_missing_dir_is_noop() {
        let dir = tempfile::tempdir().unwrap();
        Store::new(dir.path().to_path_buf()).prune(&fixtures::verified_setup().id(), 1);
    }

    #[test]
    fn assignments_for_known_setup() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        let stored = slices_for(&store, &setup, 500);
        let result = store.assignments(&setup, &stored).unwrap();
        assert_eq!(result.len(), 3);
        for (i, (a, sd)) in result.iter().zip(&setup.displays).enumerate() {
            assert_eq!(a.system_id, sd.display.system_id);
            assert_eq!(a.path, store.absolute(&stored.slices[i].file));
            assert!(a.path.is_file());
        }
    }

    #[test]
    fn missing_member_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        let mut stored = slices_for(&store, &setup, 500);
        let notebook = setup.displays.iter().find(|d| d.display.builtin).unwrap();
        stored.slices.retain(|s| s.member != notebook.member);
        let err = store.assignments(&setup, &stored).unwrap_err();
        assert!(matches!(err, StoreError::MissingSlice(_)));
    }

    #[test]
    fn missing_file_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        let stored = slices_for(&store, &setup, 500);
        std::fs::remove_file(store.absolute(&stored.slices[0].file)).unwrap();
        let err = store.assignments(&setup, &stored).unwrap_err();
        assert!(matches!(err, StoreError::MissingFile(_)));
    }

    #[test]
    fn size_mismatch_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        let mut stored = slices_for(&store, &setup, 500);
        let notebook = setup.displays.iter().find(|d| d.display.builtin).unwrap();
        for s in stored
            .slices
            .iter_mut()
            .filter(|s| s.member == notebook.member)
        {
            s.pixel_size = PixelSize {
                width: 1920,
                height: 1080,
            };
        }
        let err = store.assignments(&setup, &stored).unwrap_err();
        assert!(matches!(err, StoreError::SizeMismatch { .. }));
        let text = err.to_string();
        assert!(
            text.ends_with("má rozlišení 1920 × 1080, displej má 3024 × 1964"),
            "{text}"
        );
    }

    #[test]
    fn mirrored_group_uses_root() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let mut left = fixtures::dell(2, DELL_L, -1080.0, -1080.0);
        left.mirror_of = Some(3);
        let setup = Setup::from_displays(&[left, fixtures::dell(3, DELL_R, 840.0, -1080.0)]);
        assert_eq!(setup.displays.len(), 1);
        let stored = slices_for(&store, &setup, 500);
        let result = store.assignments(&setup, &stored).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].system_id, 3);
    }

    #[test]
    fn prune_ignores_foreign_png() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let id = fixtures::verified_setup().id();
        let sd = store.ensure_setup_dir(&id).unwrap();
        std::fs::write(sd.join("abc-0.png"), b"x").unwrap();
        std::fs::write(sd.join("100-0.png"), b"x").unwrap();
        store.prune(&id, 300);
        assert!(sd.join("abc-0.png").exists());
    }

    #[test]
    fn prune_keeps_newer_run_as_previous() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let id = fixtures::verified_setup().id();
        let sd = store.ensure_setup_dir(&id).unwrap();
        for run in [100, 200, 300] {
            std::fs::write(sd.join(format!("{run}-0.png")), b"x").unwrap();
        }
        store.prune(&id, 200);
        assert!(!sd.join("100-0.png").exists());
        assert!(sd.join("200-0.png").exists());
        assert!(sd.join("300-0.png").exists());
    }

    #[test]
    fn invalid_path_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().to_path_buf());
        let setup = fixtures::verified_setup();
        for bad in [
            "../mimo.png",
            "C:/x.png",
            "",
            "a//b.png",
            "./a.png",
            "a\\b.png",
        ] {
            let mut stored = slices_for(&store, &setup, 500);
            stored.slices[0].file = bad.to_string();
            let err = store.assignments(&setup, &stored).unwrap_err();
            assert!(matches!(err, StoreError::InvalidPath(_)), "{bad}");
        }
    }
}
