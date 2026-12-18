//! Krájení obrázku pro sestavu: sdílená cesta aplikace i `awp-probe`. Spočítá rozložení,
//! výřez a řezy, uloží kopii obrázku do knihovny, řezy na disk a záznam do `state.json`.
//! Nastavení pozadí a `prune` nechává na volajícím.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::adjacency::adjacencies;
use crate::arrange::{normalized, overlaps};
use crate::bezel::member_bezels;
use crate::crop::{continuous_area, default_crop, low_resolution};
use crate::display::PixelSize;
use crate::layout::{LayoutOutcome, PhysicalLayout, StoredLayout, layout_for, same_sizes};
use crate::library;
use crate::setup::{Setup, SetupId, SetupMember};
use crate::slice::{SliceError, decode_image, save_png, slice};
use crate::store::{State, Store, StoreError, StoredSetup, StoredSlice, is_plain_relative};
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
    #[error("sestava nemá obrázek v knihovně, vyberte obrázek znovu")]
    NoImage,
    #[error("rozmístění neodpovídá sestavě")]
    InvalidLayout,
}

/// Nakrájí obrázek `image` pro `setup` podle uloženého rozmístění sestavy (`layout_for`;
/// `default_gap_mm` se použije jen při novém odvození). Vše, co může selhat, proběhne před
/// zápisem řezů; když selže zápis řezu nebo uložení stavu, zapsané řezy se smažou.
/// Zrcadlená skupina dostane jeden řez (kořenový displej).
pub fn cut_for_setup(
    store: &Store,
    setup: &Setup,
    image: &Path,
    default_gap_mm: f64,
) -> Result<CutResult, CutError> {
    cut_at(store, setup, image, default_gap_mm, now_run()?)
}

/// Znovu nakrájí obrázek sestavy z kopie v knihovně. S `Some` krájí podle zadaného
/// rozmístění (posunutého do počátku) a uloží ho, s `None` podle uloženého (`layout_for`).
/// Sestava bez kopie v knihovně (neznámá, nakrájená mimo aplikaci, nebo se smazanou kopií)
/// je `CutError::NoImage`. Zápis je vše, nebo nic jako u `cut_for_setup`.
pub fn recut(
    store: &Store,
    setup: &Setup,
    layout: Option<PhysicalLayout>,
    default_gap_mm: f64,
) -> Result<CutResult, CutError> {
    if let Some(layout) = &layout {
        validate_layout(setup, layout)?;
    }
    let layout = layout.as_ref().map(normalized);
    // Jeden snímek stavu pro kopii obrázku i uložené rozmístění.
    let state = store.load()?;
    let image = state
        .find(&setup.id())
        .and_then(|s| s.image.clone())
        .ok_or(CutError::NoImage)?;
    if !is_plain_relative(&image) {
        return Err(StoreError::InvalidPath(image).into());
    }
    // Smazaná kopie v knihovně: stejně jako bez kopie je potřeba vybrat obrázek znovu.
    let bytes = std::fs::read(store.absolute(&image)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => CutError::NoImage,
        _ => SliceError::Read(e).into(),
    })?;
    let source = Source {
        bytes: &bytes,
        library_file: Some(image),
    };
    cut_with(
        store,
        &state,
        setup,
        source,
        layout,
        default_gap_mm,
        now_run()?,
    )
}

/// Proč je potřeba sestavu znovu nakrájet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecutReason {
    /// Změnilo se sousedství nebo velikosti displejů; rozmístění se odvodí znovu.
    Layout,
    /// Řezy nesedí rozlišením displejů (změna rozlišení nebo měřítka); rozmístění platí.
    Resolution,
}

/// Zda je potřeba známou sestavu znovu nakrájet z kopie v knihovně (spec 7.3): sestava bez
/// záznamu nebo bez kopie obrázku nikdy; uložené rozmístění, které už neplatí (`layout_for`
/// jiné než `Reused`), je `Layout`; řez, který nesedí rozlišením displeje, je `Resolution`.
/// Jiné chyby přiřazení řezů hlásí nastavení pozadí, ne tato funkce.
pub fn recut_reason(store: &Store, setup: &Setup) -> Result<Option<RecutReason>, StoreError> {
    let state = store.load()?;
    let Some(stored) = state.find(&setup.id()).filter(|s| s.image.is_some()) else {
        return Ok(None);
    };
    if let Some(layout) = &stored.layout {
        let bezels = member_bezels(&state.monitors, setup);
        let (_, outcome) = layout_for(
            setup,
            Some(layout),
            DEFAULT_GAP_MM,
            &bezels,
            &BTreeMap::new(),
        );
        if outcome != LayoutOutcome::Reused {
            return Ok(Some(RecutReason::Layout));
        }
    }
    match store.assignments(setup, stored) {
        Err(StoreError::SizeMismatch { .. }) => Ok(Some(RecutReason::Resolution)),
        _ => Ok(None),
    }
}

/// Běh krájení: ms od epochy.
fn now_run() -> Result<u128, CutError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CutError::Clock)?
        .as_millis())
}

/// `cut_for_setup` s daným během (testy tak můžou předem obsadit cílové soubory).
fn cut_at(
    store: &Store,
    setup: &Setup,
    image: &Path,
    default_gap_mm: f64,
    run: u128,
) -> Result<CutResult, CutError> {
    let bytes = std::fs::read(image).map_err(SliceError::Read)?;
    // Nečitelný stav má selhat dřív, než se cokoli zapíše.
    let state = store.load()?;
    let source = Source {
        bytes: &bytes,
        library_file: None,
    };
    cut_with(store, &state, setup, source, None, default_gap_mm, run)
}

/// Zdroj krájení: obsah obrázku a jeho kopie v knihovně (`None`: nový obrázek, kopie se
/// teprve vytvoří).
struct Source<'a> {
    bytes: &'a [u8],
    library_file: Option<String>,
}

/// Zadané rozmístění musí mít stejné členy ve stejném pořadí jako sestava, konečné rozměry
/// s kladnou šířkou i výškou odpovídající displejům sestavy a displeje se nesmí překrývat.
fn validate_layout(setup: &Setup, layout: &PhysicalLayout) -> Result<(), CutError> {
    let valid = setup.displays.len() == layout.displays.len()
        && setup.displays.iter().zip(&layout.displays).all(|(d, l)| {
            let r = l.rect;
            d.member == l.member
                && r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.0
                && r.height > 0.0
        });
    if valid && same_sizes(setup, layout, &BTreeMap::new()) && overlaps(layout).is_empty() {
        Ok(())
    } else {
        Err(CutError::InvalidLayout)
    }
}

/// Společná cesta krájení: rozmístění (zadané, jinak `layout_for` nad `state`), výřez, řezy,
/// kopie v knihovně a záznam s rozmístěním přes `Store::update`.
fn cut_with(
    store: &Store,
    state: &State,
    setup: &Setup,
    source: Source<'_>,
    layout: Option<PhysicalLayout>,
    default_gap_mm: f64,
    run: u128,
) -> Result<CutResult, CutError> {
    let loaded = decode_image(source.bytes)?;
    let layout = match layout {
        Some(layout) => layout,
        None => {
            let stored = state.find(&setup.id()).and_then(|s| s.layout.as_ref());
            let bezels = member_bezels(&state.monitors, setup);
            layout_for(setup, stored, default_gap_mm, &bezels, &BTreeMap::new())
                .0
                .layout
        }
    };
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

    let library_file = match source.library_file {
        Some(file) => file,
        None => library::import(store, source.bytes, loaded.kind)?,
    };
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
    // Náhled pro okno; jeho selhání krájení nezastaví (okno ho umí vytvořit znovu).
    if let Err(e) = library::write_preview(
        store,
        &library_file,
        &loaded.pixels,
        loaded.icc_profile.as_deref(),
    ) {
        eprintln!("náhled obrázku nejde uložit: {e}");
    }
    let record = StoredSetup {
        id: id.clone(),
        slices: stored,
        image: Some(library_file),
        layout: Some(StoredLayout {
            adjacency: adjacencies(setup),
            layout,
        }),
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
    use crate::display::Display;
    use crate::fixtures::*;
    use crate::layout::derive_layout;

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
    fn cut_uses_bezels_from_state() {
        use crate::bezel::{SideBezels, set_member_bezels};
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let right = SideBezels {
            right: Some(1.0),
            ..SideBezels::default()
        };
        let left = SideBezels {
            left: Some(2.0),
            ..SideBezels::default()
        };
        store
            .update(|s| {
                set_member_bezels(&mut s.monitors, &setup.displays[0].member, right);
                set_member_bezels(&mut s.monitors, &setup.displays[1].member, left);
            })
            .unwrap();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let state = store.load().unwrap();
        let stored = state.find(&setup.id()).unwrap().layout.as_ref().unwrap();
        let (a, b) = (
            stored.layout.displays[0].rect,
            stored.layout.displays[1].rect,
        );
        assert!((b.x - (a.x + a.width) - 3.0).abs() < 1e-9, "{stored:?}");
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
        // Kopie obrázků; podadresář s náhledy se nepočítá.
        let entries: Vec<_> = std::fs::read_dir(&library)
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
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

    /// Záznam sestavy po krájení.
    fn record_of(store: &Store, setup: &Setup) -> StoredSetup {
        store.load().unwrap().find(&setup.id()).unwrap().clone()
    }

    /// Odvozené rozmístění `setup` s pravým Dellem (druhý v pořadí sestavy) posunutým o 40 mm.
    fn moved_layout(setup: &Setup) -> PhysicalLayout {
        let mut layout = derive_layout(setup, DEFAULT_GAP_MM, &BTreeMap::new(), &BTreeMap::new());
        layout.displays[1].rect.x += 40.0;
        layout
    }

    #[test]
    fn cut_stores_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        assert_eq!(
            record_of(&store, &setup).layout,
            Some(StoredLayout {
                adjacency: adjacencies(&setup),
                layout: derive_layout(&setup, DEFAULT_GAP_MM, &BTreeMap::new(), &BTreeMap::new()),
            })
        );
    }

    #[test]
    fn recut_with_layout_records_it_and_uses_library_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        let first = cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        std::fs::remove_file(&img).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let moved = moved_layout(&setup);
        let result = recut(&store, &setup, Some(moved.clone()), DEFAULT_GAP_MM).unwrap();
        assert!(result.run > first.run);
        let rec = record_of(&store, &setup);
        let stored = rec.layout.unwrap();
        assert_eq!(stored.layout, moved);
        assert_eq!(stored.adjacency, adjacencies(&setup));
        let files = pngs_in(&setup_dir(&store, &setup));
        for i in 0..2 {
            assert!(
                files.contains(&format!("{}-{i}.png", result.run)),
                "{files:?}"
            );
        }
        assert!(
            rec.slices
                .iter()
                .all(|s| s.file.contains(&result.run.to_string()))
        );
    }

    #[test]
    fn cut_reuses_stored_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let moved = moved_layout(&setup);
        recut(&store, &setup, Some(moved.clone()), DEFAULT_GAP_MM).unwrap();
        let other = image_file(tmp.path(), "b.png", 300, 100);
        cut_for_setup(&store, &setup, &other, DEFAULT_GAP_MM).unwrap();
        assert_eq!(record_of(&store, &setup).layout.unwrap().layout, moved);
    }

    #[test]
    fn cut_rederives_after_adjacency_change() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        recut(&store, &setup, Some(moved_layout(&setup)), DEFAULT_GAP_MM).unwrap();
        // Uložené sousedství jiné než současné (jako po přerovnání displejů).
        store
            .update(|s| {
                let rec = s.setups.iter_mut().find(|r| r.id == setup.id()).unwrap();
                rec.layout.as_mut().unwrap().adjacency = BTreeSet::new();
            })
            .unwrap();
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let stored = record_of(&store, &setup).layout.unwrap();
        assert_eq!(stored.adjacency, adjacencies(&setup));
        assert_eq!(
            stored.layout,
            derive_layout(&setup, DEFAULT_GAP_MM, &BTreeMap::new(), &BTreeMap::new())
        );
    }

    #[test]
    fn recut_without_library_copy_is_no_image() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        // Neznámá sestava.
        let err = recut(&store, &setup, None, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::NoImage));
        assert_eq!(
            err.to_string(),
            "sestava nemá obrázek v knihovně, vyberte obrázek znovu"
        );
        // Sestava nakrájená mimo aplikaci (bez kopie v knihovně).
        store
            .update(|s| {
                s.record(StoredSetup {
                    id: setup.id(),
                    slices: Vec::new(),
                    image: None,
                    layout: None,
                })
            })
            .unwrap();
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let err = recut(&store, &setup, None, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::NoImage));
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
    }

    #[test]
    fn recut_missing_library_copy_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let library = record_of(&store, &setup).image.unwrap();
        std::fs::remove_file(store.absolute(&library)).unwrap();
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let files = pngs_in(&setup_dir(&store, &setup));
        let err = recut(&store, &setup, None, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::NoImage), "{err}");
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
        assert_eq!(pngs_in(&setup_dir(&store, &setup)), files);
    }

    #[test]
    fn recut_rejects_foreign_image_path() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        image_file(tmp.path(), "venku.png", 400, 100);
        store
            .update(|s| {
                s.record(StoredSetup {
                    id: setup.id(),
                    slices: Vec::new(),
                    image: Some("../venku.png".to_string()),
                    layout: None,
                })
            })
            .unwrap();
        let err = recut(&store, &setup, None, DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::Store(StoreError::InvalidPath(_))));
    }

    #[test]
    fn recut_invalid_layout_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let setup = two_dells();
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let files = pngs_in(&setup_dir(&store, &setup));
        let mut one = moved_layout(&setup);
        one.displays.pop();
        let mut zero_width = moved_layout(&setup);
        zero_width.displays[0].rect.width = 0.0;
        let mut nan_height = moved_layout(&setup);
        nan_height.displays[1].rect.height = f64::NAN;
        let mut swapped = moved_layout(&setup);
        swapped.displays.swap(0, 1);
        for bad in [one, zero_width, nan_height, swapped] {
            let err = recut(&store, &setup, Some(bad), DEFAULT_GAP_MM).unwrap_err();
            assert!(matches!(err, CutError::InvalidLayout), "{err}");
            assert_eq!(err.to_string(), "rozmístění neodpovídá sestavě");
        }
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
        assert_eq!(pngs_in(&setup_dir(&store, &setup)), files);
    }

    #[test]
    fn recut_rejects_overlapping_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        let before = std::fs::read(store.root().join("state.json")).unwrap();
        let mut overlapping = moved_layout(&two_dells());
        overlapping.displays[1].rect.x = overlapping.displays[0].rect.x + 10.0;
        let err = recut(&store, &two_dells(), Some(overlapping), DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::InvalidLayout), "{err}");
        assert_eq!(
            std::fs::read(store.root().join("state.json")).unwrap(),
            before
        );
    }

    #[test]
    fn recut_rejects_layout_with_other_sizes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        let mut resized = moved_layout(&two_dells());
        resized.displays[0].rect.height *= 1.5;
        let err = recut(&store, &two_dells(), Some(resized), DEFAULT_GAP_MM).unwrap_err();
        assert!(matches!(err, CutError::InvalidLayout), "{err}");
    }

    #[test]
    fn recut_stores_normalized_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        let moved = moved_layout(&two_dells());
        let mut shifted = moved.clone();
        for d in &mut shifted.displays {
            d.rect.x -= 30.0;
            d.rect.y -= 20.0;
        }
        recut(&store, &two_dells(), Some(shifted), DEFAULT_GAP_MM).unwrap();
        let stored = record_of(&store, &two_dells()).layout.unwrap().layout;
        assert_eq!(stored, crate::arrange::normalized(&moved));
        assert!(stored.displays.iter().any(|d| d.rect.x == 0.0));
        assert!(stored.displays.iter().any(|d| d.rect.y == 0.0));
    }

    #[test]
    fn recut_mirrored_setup() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let mut left = dell(2, DELL_L, -1080.0, -1080.0);
        left.mirror_of = Some(3);
        let setup = Setup::from_displays(&[left, dell(3, DELL_R, 840.0, -1080.0)]);
        let img = image_file(tmp.path(), "a.png", 400, 100);
        cut_for_setup(&store, &setup, &img, DEFAULT_GAP_MM).unwrap();
        recut(&store, &setup, None, DEFAULT_GAP_MM).unwrap();
        assert_eq!(record_of(&store, &setup).slices.len(), 1);
    }

    /// Dva Delly vedle sebe s jiným nativním rozlišením (stejná sestava, stejné mm).
    fn two_dells_hidpi() -> Setup {
        let hidpi = |mut d: Display| {
            d.pixel_size = PixelSize {
                width: 2560,
                height: 1440,
            };
            d
        };
        Setup::from_displays(&[
            hidpi(dell(1, DELL_L, 0.0, 0.0)),
            hidpi(dell(2, DELL_R, 1920.0, 0.0)),
        ])
    }

    /// Zapíše záznam sestavy `setup` upravený funkcí `f` (po krájení).
    fn edit_record(store: &Store, setup: &Setup, f: impl FnOnce(&mut StoredSetup)) {
        store
            .update(|s| f(s.setups.iter_mut().find(|r| r.id == setup.id()).unwrap()))
            .unwrap();
    }

    /// Store s nakrájenou sestavou `two_dells`.
    fn cut_two_dells(tmp: &Path) -> Store {
        let store = Store::new(tmp.join("store"));
        let img = image_file(tmp, "a.png", 400, 100);
        cut_for_setup(&store, &two_dells(), &img, DEFAULT_GAP_MM).unwrap();
        store
    }

    #[test]
    fn recut_after_resolution_change_keeps_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        let moved = moved_layout(&two_dells());
        recut(&store, &two_dells(), Some(moved.clone()), DEFAULT_GAP_MM).unwrap();
        let hidpi = two_dells_hidpi();
        recut(&store, &hidpi, None, DEFAULT_GAP_MM).unwrap();
        let rec = record_of(&store, &hidpi);
        assert_eq!(rec.layout.unwrap().layout, moved);
        for s in &rec.slices {
            assert_eq!(
                s.pixel_size,
                PixelSize {
                    width: 2560,
                    height: 1440
                }
            );
        }
        assert_eq!(recut_reason(&store, &hidpi).unwrap(), None);
    }

    #[test]
    fn unknown_setup_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        assert_eq!(recut_reason(&store, &two_dells()).unwrap(), None);
    }

    #[test]
    fn without_image_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        edit_record(&store, &two_dells(), |r| r.image = None);
        assert_eq!(recut_reason(&store, &two_dells_hidpi()).unwrap(), None);
    }

    #[test]
    fn fresh_cut_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        assert_eq!(recut_reason(&store, &two_dells()).unwrap(), None);
    }

    #[test]
    fn changed_adjacency_is_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        edit_record(&store, &two_dells(), |r| {
            r.layout.as_mut().unwrap().adjacency = BTreeSet::new();
        });
        assert_eq!(
            recut_reason(&store, &two_dells()).unwrap(),
            Some(RecutReason::Layout)
        );
    }

    #[test]
    fn changed_resolution_is_resolution() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        assert_eq!(two_dells_hidpi().id(), two_dells().id());
        assert_eq!(
            recut_reason(&store, &two_dells_hidpi()).unwrap(),
            Some(RecutReason::Resolution)
        );
    }

    #[test]
    fn no_stored_layout_and_sizes_fit_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        edit_record(&store, &two_dells(), |r| r.layout = None);
        assert_eq!(recut_reason(&store, &two_dells()).unwrap(), None);
    }

    #[test]
    fn no_stored_layout_and_size_mismatch_is_resolution() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        edit_record(&store, &two_dells(), |r| r.layout = None);
        assert_eq!(
            recut_reason(&store, &two_dells_hidpi()).unwrap(),
            Some(RecutReason::Resolution)
        );
    }

    #[test]
    fn corrupt_state_is_store_error() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        std::fs::create_dir_all(store.root()).unwrap();
        std::fs::write(store.root().join("state.json"), "{").unwrap();
        let err = recut_reason(&store, &two_dells()).unwrap_err();
        assert!(matches!(err, StoreError::Parse(_)));
    }

    #[test]
    fn cut_writes_preview() {
        let tmp = tempfile::tempdir().unwrap();
        let store = cut_two_dells(tmp.path());
        let image = record_of(&store, &two_dells()).image.unwrap();
        assert!(store.absolute(&library::preview_file(&image)).is_file());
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
