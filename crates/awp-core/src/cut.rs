//! Krájení obrázku pro sestavu: sdílená cesta aplikace i `awp-probe`. Spočítá rozložení,
//! výřez a řezy, uloží kopii obrázku do knihovny, řezy na disk a záznam do `state.json`.
//! Nastavení pozadí a `prune` nechává na volajícím.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::crop::{continuous_area, default_crop, low_resolution};
use crate::display::PixelSize;
use crate::layout::derive_layout;
use crate::library;
use crate::setup::{Setup, SetupId, SetupMember};
use crate::slice::{SliceError, decode_image, save_png, slice};
use crate::store::{Store, StoreError, StoredSetup, StoredSlice};
use crate::view::display_name;

/// Výchozí mezera mezi displeji v mm.
pub const DEFAULT_GAP_MM: f64 = 15.0;

/// Upozornění na nízké rozlišení s názvem displeje.
#[derive(Debug, Clone, PartialEq)]
pub struct LowResolutionNamed {
    pub member: SetupMember,
    pub name: String,
    pub magnification: f64,
}

/// Výsledek krájení.
#[derive(Debug, Clone, PartialEq)]
pub struct CutResult {
    pub setup_id: SetupId,
    /// Běh (ms od epochy); pozná se podle něj generace řezů.
    pub run: u128,
    pub low_resolution: Vec<LowResolutionNamed>,
}

#[derive(Debug, thiserror::Error)]
pub enum CutError {
    #[error(transparent)]
    Image(#[from] SliceError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("sestava nemá žádný displej")]
    NoDisplays,
    #[error("displej řezu nenalezen v sestavě")]
    MissingDisplay,
    #[error("systémové hodiny ukazují čas před rokem 1970")]
    Clock,
}

/// Nakrájí obrázek `image` pro `setup` s mezerou `gap_mm`. Vše, co může selhat, proběhne
/// před zápisem řezů; když selže zápis řezu nebo uložení stavu, zapsané řezy se smažou.
/// Zrcadlená skupina dostane jeden řez (kořenový displej).
pub fn cut_for_setup(
    store: &Store,
    setup: &Setup,
    image: &Path,
    gap_mm: f64,
) -> Result<CutResult, CutError> {
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CutError::Clock)?
        .as_millis();
    cut_at(store, setup, image, gap_mm, run)
}

/// `cut_for_setup` s daným během (testy tak můžou předem obsadit cílové soubory).
fn cut_at(
    store: &Store,
    setup: &Setup,
    image: &Path,
    gap_mm: f64,
    run: u128,
) -> Result<CutResult, CutError> {
    let bytes = std::fs::read(image).map_err(SliceError::Read)?;
    let loaded = decode_image(&bytes)?;
    // Nečitelný stav má selhat dřív, než se cokoli zapíše.
    store.load()?;
    let layout = derive_layout(setup, gap_mm, &BTreeMap::new());
    let members: BTreeSet<_> = setup.displays.iter().map(|d| d.member.clone()).collect();
    let area = continuous_area(&layout, &members).ok_or(CutError::NoDisplays)?;
    let size = PixelSize {
        width: loaded.pixels.width(),
        height: loaded.pixels.height(),
    };
    let crop = default_crop(size, area.width / area.height);
    let low_resolution = low_resolution(setup, &layout, &members, area, crop, size)
        .into_iter()
        .map(|w| {
            let name = setup
                .displays
                .iter()
                .find(|d| d.member == w.member)
                .map(|d| display_name(&d.display.name))
                .unwrap_or_default();
            LowResolutionNamed {
                member: w.member,
                name,
                magnification: w.magnification,
            }
        })
        .collect();

    let library_file = library::import(store, &bytes, loaded.kind)?;
    let id = setup.id();
    // Indexy displejů hledat před prvním zápisem.
    let mut targets = Vec::new();
    for s in slice(&loaded.pixels, setup, &layout, &members, area, crop) {
        let index = setup
            .displays
            .iter()
            .position(|d| d.member == s.member)
            .ok_or(CutError::MissingDisplay)?;
        targets.push((s, index));
    }
    store.ensure_setup_dir(&id)?;
    let mut written = Vec::new();
    let mut stored = Vec::new();
    for (s, index) in targets {
        let file = Store::slice_file(&id, run, index);
        let path = store.absolute(&file);
        if let Err(e) = save_png(&s.image, loaded.icc_profile.as_deref(), &path) {
            remove_all(&written);
            return Err(e.into());
        }
        written.push(path);
        stored.push(StoredSlice {
            member: s.member,
            file,
            pixel_size: PixelSize {
                width: s.image.width(),
                height: s.image.height(),
            },
        });
    }
    let record = StoredSetup {
        id: id.clone(),
        slices: stored,
        image: Some(library_file),
        layout: None,
    };
    if let Err(e) = store.update(|state| state.record(record)) {
        remove_all(&written);
        return Err(e.into());
    }
    Ok(CutResult {
        setup_id: id,
        run,
        low_resolution,
    })
}

fn remove_all(paths: &[PathBuf]) {
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::*;

    fn two_dells() -> Setup {
        Setup::from_displays(&[dell(1, DELL_L, 0.0, 0.0), dell(2, DELL_R, 1920.0, 0.0)])
    }

    fn image_file(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, png_bytes(&pattern(w, h), None)).unwrap();
        path
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |d| d.count())
    }

    /// Názvy souborů `*.png` v adresáři, seřazené.
    fn pngs_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "png") && e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn setup_dir(store: &Store, setup: &Setup) -> PathBuf {
        store
            .root()
            .join("rendered")
            .join(crate::store::setup_key(&setup.id()))
    }

    #[test]
    fn cut_writes_slices_and_record() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        let result = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        assert_eq!(result.setup_id, setup.id());
        let state = store.load().unwrap();
        let rec = state.find(&setup.id()).unwrap();
        assert_eq!(rec.slices.len(), 2);
        for (s, d) in rec.slices.iter().zip(&setup.displays) {
            assert_eq!(s.pixel_size, d.display.pixel_size);
            assert!(store.absolute(&s.file).is_file());
            assert!(s.file.contains(&result.run.to_string()));
        }
        let lib = rec.image.as_deref().unwrap();
        assert!(lib.starts_with("library/") && lib.ends_with(".png"));
        assert!(store.absolute(lib).is_file());
    }

    #[test]
    fn unsupported_file_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let path = tmp.path().join("a.txt");
        std::fs::write(&path, "není obrázek").unwrap();
        let err = cut_for_setup(&store, &two_dells(), &path, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(
            err,
            CutError::Image(SliceError::UnsupportedFormat)
        ));
        assert_eq!(files_in(&store.root().join("library")), 0);
        assert_eq!(files_in(&store.root().join("rendered")), 0);
        assert!(!store.root().join("state.json").exists());
    }

    #[test]
    fn missing_file_is_read_error() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let err = cut_for_setup(&store, &two_dells(), &tmp.path().join("x.png"), 0.0).unwrap_err();
        assert!(matches!(err, CutError::Image(SliceError::Read(_))));
    }

    #[test]
    fn unreadable_state_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        std::fs::create_dir_all(store.root()).unwrap();
        std::fs::write(store.root().join("state.json"), "{ rozbité").unwrap();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        let err = cut_for_setup(&store, &two_dells(), &img, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::Store(StoreError::Parse(_))));
        assert_eq!(files_in(&store.root().join("rendered")), 0);
        assert_eq!(files_in(&store.root().join("library")), 0);
        assert_eq!(
            std::fs::read_to_string(store.root().join("state.json")).unwrap(),
            "{ rozbité"
        );
    }

    #[test]
    fn failed_save_removes_slices() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let first_files = pngs_in(&setup_dir(&store, &setup));
        assert_eq!(first_files.len(), 2);
        std::fs::create_dir(store.root().join("state.json.tmp")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let err = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::Store(_)));
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
        assert_eq!(pngs_in(&setup_dir(&store, &setup)), first_files);
    }

    #[test]
    fn failed_slice_write_removes_written_slices() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let first_files = pngs_in(&setup_dir(&store, &setup));
        // Cíl druhého řezu je obsazený adresářem, takže zápis selže.
        let run = 42;
        let blocked = store.absolute(&Store::slice_file(&setup.id(), run, 1));
        std::fs::create_dir_all(&blocked).unwrap();
        let err = cut_at(&store, &setup, &img, DEFAULT_GAP_MM, run).unwrap_err();
        assert!(matches!(err, CutError::Image(_)));
        assert!(
            !store
                .absolute(&Store::slice_file(&setup.id(), run, 0))
                .exists()
        );
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
        assert_eq!(pngs_in(&setup_dir(&store, &setup)), first_files);
    }

    #[test]
    fn second_cut_keeps_one_library_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        let first = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        assert!(second.run > first.run);
        let library = store.root().join("library");
        let entries: Vec<_> = std::fs::read_dir(&library)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries.len(), 1);
        let state = store.load().unwrap();
        let image = state.find(&setup.id()).unwrap().image.clone().unwrap();
        assert_eq!(image, format!("library/{}", entries[0]));
    }

    #[test]
    fn low_resolution_is_named() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let img = image_file(tmp.path(), "a.png", 100, 50);
        let result = cut_for_setup(&store, &two_dells(), &img, DEFAULT_GAP_MM).unwrap();
        let mut names: Vec<_> = result
            .low_resolution
            .iter()
            .map(|w| w.name.as_str())
            .collect();
        names.sort();
        assert_eq!(names, ["Displej 1", "Displej 2"]);
        assert!(result.low_resolution.iter().all(|w| w.magnification > 1.0));
    }

    #[test]
    fn blank_display_name_is_unknown_monitor() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let mut a = dell(1, DELL_L, 0.0, 0.0);
        a.name = "  ".into();
        let setup = Setup::from_displays(&[a, dell(2, DELL_R, 1920.0, 0.0)]);
        let img = image_file(tmp.path(), "a.png", 100, 50);
        let result = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let mut names: Vec<_> = result
            .low_resolution
            .iter()
            .map(|w| w.name.as_str())
            .collect();
        names.sort();
        assert_eq!(names, ["Displej 2", "Neznámý monitor"]);
    }

    #[test]
    fn empty_setup_is_error() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let img = image_file(tmp.path(), "a.png", 100, 50);
        let err =
            cut_for_setup(&store, &Setup::from_displays(&[]), &img, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::NoDisplays));
        assert_eq!(files_in(&store.root().join("library")), 0);
        assert_eq!(files_in(&store.root().join("rendered")), 0);
        assert!(!store.root().join("state.json").exists());
    }
}
