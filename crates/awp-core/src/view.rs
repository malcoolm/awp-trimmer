//! Serializovatelný pohled na aktuální sestavu a její název pro zobrazení v uživatelském rozhraní.

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::arrange::reference_index;
use crate::bezel::{SideBezels, member_bezels};
use crate::cut::DEFAULT_GAP_MM;
use crate::display::{PixelSize, Rotation, SizeMm};
use crate::layout::{LayoutOutcome, PhysicalLayout, derive_layout, layout_for};
use crate::setup::Setup;
use crate::size::display_size_mm;
use crate::slice::image_size;
use crate::store::{Store, StoreError, is_plain_relative, setup_key};

/// Název displeje bez názvu.
const UNKNOWN_MONITOR: &str = "Neznámý monitor";
/// Název sestavy bez displejů.
const NO_DISPLAY: &str = "Žádný displej";

/// Jeden displej sestavy tak, jak ho vidí uživatelské rozhraní.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayView {
    pub name: String,
    pub builtin: bool,
    pub pixel_size: PixelSize,
    pub rotation: Rotation,
    pub size_mm: SizeMm,
}

/// Sestava s čitelným názvem a displeji v pořadí sestavy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupView {
    pub name: String,
    /// Stabilní klíč sestavy (`setup_key`); podle něj okno pozná, pro kterou sestavu je
    /// výsledek krájení.
    pub key: String,
    pub displays: Vec<DisplayView>,
    /// Zda je sestava známá (má uložené řezy); `setup_view` vrací `false`, vyplní aplikace.
    pub known: bool,
    /// Proč pozadí sestavy nejde nastavit; `setup_view` vrací `None`, vyplní aplikace.
    pub problem: Option<String>,
}

/// Rozmístění aktuální sestavy pro okno (stůl s displeji).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutView {
    /// Klíč sestavy (`setup_key`); okno ho posílá zpět s rozmístěním k použití.
    pub key: String,
    /// Názvy displejů v pořadí `layout.displays`.
    pub names: Vec<String>,
    /// Uložené rozmístění, nebo odvozené, když uložené není nebo už neplatí.
    pub layout: PhysicalLayout,
    /// Rozmístění odvozené ze systémového uspořádání („Podle systému“).
    pub system: PhysicalLayout,
    /// Zda je `layout` uložené u sestavy.
    pub saved: bool,
    /// Rozměr kopie obrázku sestavy v knihovně (pro výřez); `None` bez obrázku.
    pub image: Option<PixelSize>,
    /// Rámečky displejů v zobrazené orientaci, v pořadí `layout.displays` (#29).
    pub bezels: Vec<SideBezels>,
    /// Vztažný displej pro zadávání poloh (`reference_index(&layout)`).
    pub reference: Option<usize>,
}

/// Rozmístění sestavy `setup` pro okno.
pub fn layout_view(store: &Store, setup: &Setup) -> Result<LayoutView, StoreError> {
    let state = store.load()?;
    let stored = state.find(&setup.id());
    let stored_layout = stored.and_then(|s| s.layout.as_ref());
    let bezels = member_bezels(&state.monitors, setup);
    let (layout, outcome) = layout_for(
        setup,
        stored_layout,
        DEFAULT_GAP_MM,
        &bezels,
        &BTreeMap::new(),
    );
    let image = stored
        .and_then(|s| s.image.as_deref())
        .filter(|image| is_plain_relative(image))
        .and_then(|image| image_size(&store.absolute(image)).ok());
    Ok(LayoutView {
        key: setup_key(&setup.id()),
        names: setup
            .displays
            .iter()
            .map(|d| display_name(&d.display.name))
            .collect(),
        bezels: setup
            .displays
            .iter()
            .map(|d| bezels.get(&d.member).copied().unwrap_or_default())
            .collect(),
        reference: reference_index(&layout.layout),
        layout: layout.layout,
        system: derive_layout(setup, DEFAULT_GAP_MM, &bezels, &BTreeMap::new()),
        saved: stored_layout.is_some() && outcome == LayoutOutcome::Reused,
        image,
    })
}

/// Rozpracované (neuložené) rozmístění v okně.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutEdit {
    /// Klíč sestavy, ke které úprava patří.
    pub key: String,
    /// Rozmístění, ze kterého úprava vyšla (`LayoutView::layout` při načtení).
    pub base: PhysicalLayout,
    /// Upravené rozmístění (během úprav nemusí začínat v 0).
    pub layout: PhysicalLayout,
    /// Index vybraného displeje.
    pub selected: Option<usize>,
}

impl LayoutEdit {
    /// Úprava pro nově načtené rozmístění `view`: dosavadní `old` zůstane, jen když patří
    /// stejné sestavě a vychází ze stejného rozmístění; jinak se zahodí.
    pub fn continue_from(old: Option<LayoutEdit>, view: &LayoutView) -> LayoutEdit {
        match old {
            Some(edit) if edit.key == view.key && edit.base == view.layout => edit,
            _ => LayoutEdit {
                key: view.key.clone(),
                base: view.layout.clone(),
                layout: view.layout.clone(),
                selected: None,
            },
        }
    }

    /// Úprava, pokud patří k `view` (stejný klíč i počet displejů); jinak `None`.
    pub fn for_view<'a>(edit: Option<&'a LayoutEdit>, view: &LayoutView) -> Option<&'a LayoutEdit> {
        edit.filter(|e| e.key == view.key && e.layout.displays.len() == view.layout.displays.len())
    }
}

/// Stav krájení obrázku z menu, sdílený s uživatelským rozhraním.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CutStatus {
    /// Nic neběží a není co hlásit.
    Idle,
    /// Panel pro výběr obrázku je otevřený nebo krájení běží.
    Busy,
    /// Krájení skončilo uložením řezů.
    Done {
        /// Název sestavy, pro kterou se krájelo.
        setup: String,
        /// Stabilní klíč sestavy, pro kterou se krájelo (`setup_key`).
        setup_key: String,
        /// Hotové texty upozornění (například nízké rozlišení).
        warnings: Vec<String>,
        /// Proč se pozadí nepodařilo nastavit; jen když se krájelo pro sestavu, která byla
        /// po krájení připojená.
        problem: Option<String>,
    },
    /// Krájení selhalo; text je důvod.
    Failed(String),
    /// Automatické znovunakrájení po změně displejů selhalo; text je důvod.
    RecutFailed(String),
}

/// Jedno hlášení o výsledku krájení pro okno: text a zda jde o chybu (jinak nápovědu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutNotice {
    pub text: String,
    pub error: bool,
}

impl CutNotice {
    fn error(text: String) -> Self {
        Self { text, error: true }
    }

    fn hint(text: String) -> Self {
        Self { text, error: false }
    }
}

impl CutStatus {
    /// Co se má v okně zobrazit pod tlačítkem: chyba, nebo upozornění (v pořadí zobrazení).
    /// `current_key` je klíč právě připojené sestavy: když se krájelo pro jinou, okno jen
    /// řekne, pro kterou (problém s pozadím ani upozornění se jí netýkají).
    pub fn notices(&self, current_key: &str) -> Vec<CutNotice> {
        match self {
            Self::Idle | Self::Busy => Vec::new(),
            Self::Failed(reason) => {
                vec![CutNotice::error(format!(
                    "Obrázek nejde nakrájet: {reason}"
                ))]
            }
            Self::RecutFailed(reason) => vec![CutNotice::error(format!(
                "Obrázek se po změně displejů nepodařilo znovu nakrájet: {reason}"
            ))],
            Self::Done {
                setup, setup_key, ..
            } if setup_key != current_key => vec![CutNotice::hint(format!(
                "Obrázek je nakrájený pro sestavu {setup}; nastaví se, až ji znovu připojíte."
            ))],
            Self::Done {
                problem: Some(problem),
                ..
            } => vec![CutNotice::error(format!(
                "Obrázek je nakrájený, ale pozadí nejde nastavit: {problem}"
            ))],
            Self::Done { warnings, .. } => warnings.iter().cloned().map(CutNotice::hint).collect(),
        }
    }
}

impl SetupView {
    /// Problém s pozadím, který má okno ukázat u sestavy. Skryje se, když ho už ukazuje
    /// výsledek krájení `cut` pro tuto sestavu (stejný text), aby nebyl v okně dvakrát.
    pub fn shown_problem(&self, cut: Option<&CutStatus>) -> Option<&str> {
        let problem = self.problem.as_deref()?;
        match cut {
            Some(CutStatus::Done {
                setup_key,
                problem: Some(cut_problem),
                ..
            }) if *setup_key == self.key && cut_problem == problem => None,
            _ => Some(problem),
        }
    }
}

/// Název displeje pro zobrazení: oříznutý, prázdný se nahradí „Neznámý monitor“.
pub(crate) fn display_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        UNKNOWN_MONITOR.to_string()
    } else {
        name.to_string()
    }
}

/// Čitelný název sestavy: nejdřív externí displeje, pak vestavěné (každá skupina v pořadí
/// sestavy); shodné názvy se sloučí v pořadí prvního výskytu („2× DELL“) a spojí se „ + “.
pub fn setup_name(setup: &Setup) -> String {
    let externals = setup.displays.iter().filter(|d| !d.display.builtin);
    let builtins = setup.displays.iter().filter(|d| d.display.builtin);
    let mut groups: Vec<(String, usize)> = Vec::new();
    for d in externals.chain(builtins) {
        let name = display_name(&d.display.name);
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => groups.push((name, 1)),
        }
    }
    if groups.is_empty() {
        return NO_DISPLAY.to_string();
    }
    groups
        .iter()
        .map(|(name, count)| {
            if *count > 1 {
                format!("{count}× {name}")
            } else {
                name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Pohled na sestavu pro uživatelské rozhraní.
pub fn setup_view(setup: &Setup) -> SetupView {
    SetupView {
        name: setup_name(setup),
        key: setup_key(&setup.id()),
        displays: setup
            .displays
            .iter()
            .map(|d| DisplayView {
                name: display_name(&d.display.name),
                builtin: d.display.builtin,
                pixel_size: d.display.pixel_size,
                rotation: d.display.rotation,
                size_mm: display_size_mm(&d.display, None),
            })
            .collect(),
        known: false,
        problem: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Display;
    use crate::fixtures::{DELL_L, DELL_R, dell, notebook, verified_displays, verified_setup};

    /// Klíč sestavy, pro kterou se v testech krájelo.
    const CUT_KEY: &str = "k1";
    /// Klíč jiné sestavy.
    const OTHER_KEY: &str = "k2";

    fn done(problem: Option<&str>) -> CutStatus {
        CutStatus::Done {
            setup: "DELL".into(),
            setup_key: CUT_KEY.into(),
            warnings: vec!["Malé rozlišení".into(), "Druhé".into()],
            problem: problem.map(String::from),
        }
    }

    fn view(key: &str, problem: Option<&str>) -> SetupView {
        SetupView {
            name: "DELL".into(),
            key: key.into(),
            displays: Vec::new(),
            known: true,
            problem: problem.map(String::from),
        }
    }

    mod layout_view {
        use std::collections::BTreeMap;
        use std::path::{Path, PathBuf};

        use super::super::*;
        use crate::cut::{DEFAULT_GAP_MM, cut_for_setup, recut};
        use crate::fixtures::{DELL_L, DELL_R, dell, exif_orientation, pattern, png_bytes};
        use crate::layout::derive_layout;
        use crate::store::Store;

        fn two_dells() -> Setup {
            Setup::from_displays(&[dell(1, DELL_L, 0.0, 0.0), dell(2, DELL_R, 1920.0, 0.0)])
        }

        fn image_file(dir: &Path) -> PathBuf {
            let path = dir.join("a.png");
            std::fs::write(&path, png_bytes(&pattern(400, 100), None)).unwrap();
            path
        }

        fn cut(dir: &Path, setup: &Setup) -> Store {
            let store = Store::new(dir.join("store"));
            cut_for_setup(&store, setup, &image_file(dir), DEFAULT_GAP_MM).unwrap();
            store
        }

        fn derived(setup: &Setup) -> PhysicalLayout {
            derive_layout(setup, DEFAULT_GAP_MM, &BTreeMap::new(), &BTreeMap::new())
        }

        /// Rámečky levého Dellu vpravo 2 mm a pravého vlevo 3 mm ve stavu.
        fn store_bezels(store: &Store, setup: &Setup) {
            use crate::bezel::{SideBezels, set_member_bezels};
            let side = |left, right| SideBezels {
                left,
                right,
                ..SideBezels::default()
            };
            store
                .update(|s| {
                    set_member_bezels(
                        &mut s.monitors,
                        &setup.displays[0].member,
                        side(None, Some(2.0)),
                    );
                    set_member_bezels(
                        &mut s.monitors,
                        &setup.displays[1].member,
                        side(Some(3.0), None),
                    );
                })
                .unwrap();
        }

        fn gap(layout: &PhysicalLayout) -> f64 {
            let (a, b) = (layout.displays[0].rect, layout.displays[1].rect);
            b.x - (a.x + a.width)
        }

        #[test]
        fn layout_view_reports_bezels_and_reference() {
            use crate::bezel::{SideBezels, set_member_bezels};
            use crate::display::Rotation;
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::new(tmp.path().join("store"));
            // Uloženo na šířku: panelový rámeček dole 20 mm.
            let landscape = two_dells();
            let bottom = SideBezels {
                bottom: Some(20.0),
                ..SideBezels::default()
            };
            store
                .update(|s| {
                    set_member_bezels(&mut s.monitors, &landscape.displays[0].member, bottom)
                })
                .unwrap();
            // Levý Dell otočený o 90°: dolní rámeček panelu je teď vlevo.
            let mut rotated = dell(1, DELL_L, 0.0, 0.0);
            rotated.rotation = Rotation::R90;
            let setup = Setup::from_displays(&[rotated, dell(2, DELL_R, 1080.0, 0.0)]);
            let view = layout_view(&store, &setup).unwrap();
            let i = setup
                .displays
                .iter()
                .position(|d| d.display.system_id == 1)
                .unwrap();
            assert_eq!(view.bezels.len(), 2);
            assert_eq!(view.bezels[i].left, Some(20.0));
            assert_eq!(view.bezels[1 - i], SideBezels::default());
            assert_eq!(
                view.reference,
                crate::arrange::reference_index(&view.layout)
            );
            assert!(view.reference.is_some());
        }

        #[test]
        fn layout_view_system_uses_bezels() {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::new(tmp.path().join("store"));
            let setup = two_dells();
            store_bezels(&store, &setup);
            let view = layout_view(&store, &setup).unwrap();
            assert!((gap(&view.system) - 5.0).abs() < 1e-9, "{:?}", view.system);
            assert!((gap(&view.layout) - 5.0).abs() < 1e-9, "{:?}", view.layout);
        }

        #[test]
        fn layout_view_of_unknown_setup() {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::new(tmp.path().join("store"));
            let setup = two_dells();
            let view = layout_view(&store, &setup).unwrap();
            assert_eq!(view.key, setup_key(&setup.id()));
            assert!(!view.saved);
            assert_eq!(view.image, None);
            assert_eq!(view.layout, derived(&setup));
            assert_eq!(view.system, derived(&setup));
        }

        #[test]
        fn layout_view_after_cut_is_saved() {
            let tmp = tempfile::tempdir().unwrap();
            let setup = two_dells();
            let store = cut(tmp.path(), &setup);
            let view = layout_view(&store, &setup).unwrap();
            assert!(view.saved);
            assert_eq!(
                view.image,
                Some(PixelSize {
                    width: 400,
                    height: 100
                })
            );
            assert_eq!(view.names, ["Displej 1", "Displej 2"]);
        }

        #[test]
        fn layout_view_without_stored_layout_is_unsaved() {
            let tmp = tempfile::tempdir().unwrap();
            let setup = two_dells();
            let store = cut(tmp.path(), &setup);
            store.update(|s| s.setups[0].layout = None).unwrap();
            let view = layout_view(&store, &setup).unwrap();
            assert!(!view.saved);
            assert!(view.image.is_some());
        }

        #[test]
        fn layout_view_keeps_custom_layout() {
            let tmp = tempfile::tempdir().unwrap();
            let setup = two_dells();
            let store = cut(tmp.path(), &setup);
            let mut custom = derived(&setup);
            custom.displays[1].rect.x += 40.0;
            recut(&store, &setup, Some(custom.clone()), DEFAULT_GAP_MM).unwrap();
            let view = layout_view(&store, &setup).unwrap();
            assert_eq!(view.layout, custom);
            assert_eq!(view.system, derived(&setup));
            assert!(view.saved);
        }

        #[test]
        fn layout_view_missing_copy_has_no_image() {
            let tmp = tempfile::tempdir().unwrap();
            let setup = two_dells();
            let store = cut(tmp.path(), &setup);
            let image = store.load().unwrap().setups[0].image.clone().unwrap();
            std::fs::remove_file(store.absolute(&image)).unwrap();
            assert_eq!(layout_view(&store, &setup).unwrap().image, None);
        }

        fn edited(view: &LayoutView) -> LayoutEdit {
            let mut edit = LayoutEdit::continue_from(None, view);
            edit.layout.displays[1].rect.x += 25.0;
            edit.selected = Some(1);
            edit
        }

        fn view_of(setup: &Setup) -> LayoutView {
            let tmp = tempfile::tempdir().unwrap();
            layout_view(&Store::new(tmp.path().join("store")), setup).unwrap()
        }

        #[test]
        fn edit_survives_reload_of_same_layout() {
            let view = view_of(&two_dells());
            let edit = edited(&view);
            assert_eq!(LayoutEdit::continue_from(Some(edit.clone()), &view), edit);
        }

        #[test]
        fn edit_is_discarded_for_other_setup() {
            let view = view_of(&two_dells());
            let other = view_of(&Setup::from_displays(&[dell(1, DELL_L, 0.0, 0.0)]));
            let next = LayoutEdit::continue_from(Some(edited(&view)), &other);
            assert_eq!(next.key, other.key);
            assert_eq!(next.layout, other.layout);
            assert_eq!(next.selected, None);
        }

        #[test]
        fn edit_is_discarded_when_stored_layout_changed() {
            let view = view_of(&two_dells());
            let edit = edited(&view);
            let mut changed = view.clone();
            changed.layout.displays[0].rect.y += 10.0;
            let next = LayoutEdit::continue_from(Some(edit), &changed);
            assert_eq!(next.layout, changed.layout);
            assert_eq!(next.base, changed.layout);
        }

        #[test]
        fn edit_for_view_checks_key_and_count() {
            let view = view_of(&two_dells());
            let edit = edited(&view);
            assert_eq!(LayoutEdit::for_view(Some(&edit), &view), Some(&edit));
            let other = view_of(&Setup::from_displays(&[dell(1, DELL_L, 0.0, 0.0)]));
            assert_eq!(LayoutEdit::for_view(Some(&edit), &other), None);
            let mut shorter = view.clone();
            shorter.layout.displays.pop();
            assert_eq!(LayoutEdit::for_view(Some(&edit), &shorter), None);
            assert_eq!(LayoutEdit::for_view(None, &view), None);
        }

        #[test]
        fn layout_view_image_size_is_oriented() {
            let tmp = tempfile::tempdir().unwrap();
            let setup = two_dells();
            let store = Store::new(tmp.path().join("store"));
            let path = tmp.path().join("otoceny.png");
            std::fs::write(
                &path,
                png_bytes(&pattern(400, 100), Some(exif_orientation(6))),
            )
            .unwrap();
            cut_for_setup(&store, &setup, &path, DEFAULT_GAP_MM).unwrap();
            assert_eq!(
                layout_view(&store, &setup).unwrap().image,
                Some(PixelSize {
                    width: 100,
                    height: 400
                })
            );
        }

        #[test]
        fn layout_view_rotated_display_is_portrait() {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::new(tmp.path().join("store"));
            let mut tall = crate::fixtures::display(
                2,
                DELL_R,
                (1920.0, 0.0, 1080.0, 1920.0),
                (1080, 1920),
                (300.0, 530.0),
            );
            tall.rotation = crate::display::Rotation::R90;
            let setup = Setup::from_displays(&[dell(1, DELL_L, 0.0, 0.0), tall]);
            let view = layout_view(&store, &setup).unwrap();
            let r = view.layout.displays[1].rect;
            assert!(r.height > r.width, "{r:?}");
            assert_eq!(view.names.len(), 2);
        }

        #[test]
        fn layout_view_mirrored_setup() {
            let tmp = tempfile::tempdir().unwrap();
            let store = Store::new(tmp.path().join("store"));
            let mut left = dell(2, DELL_L, -1080.0, -1080.0);
            left.mirror_of = Some(3);
            let setup = Setup::from_displays(&[left, dell(3, DELL_R, 840.0, -1080.0)]);
            let view = layout_view(&store, &setup).unwrap();
            assert_eq!(view.names.len(), 1);
            assert_eq!(view.layout.displays.len(), 1);
        }
    }

    #[test]
    fn notices_idle_and_busy_are_empty() {
        assert!(CutStatus::Idle.notices(CUT_KEY).is_empty());
        assert!(CutStatus::Busy.notices(CUT_KEY).is_empty());
    }

    #[test]
    fn notices_failed_is_error() {
        assert_eq!(
            CutStatus::Failed("x".into()).notices(CUT_KEY),
            vec![CutNotice::error("Obrázek nejde nakrájet: x".into())]
        );
    }

    #[test]
    fn notices_recut_failed_is_error() {
        assert_eq!(
            CutStatus::RecutFailed("x".into()).notices(CUT_KEY),
            vec![CutNotice::error(
                "Obrázek se po změně displejů nepodařilo znovu nakrájet: x".into()
            )]
        );
    }

    #[test]
    fn notices_problem_of_current_setup_is_error() {
        assert_eq!(
            done(Some("p")).notices(CUT_KEY),
            vec![CutNotice::error(
                "Obrázek je nakrájený, ale pozadí nejde nastavit: p".into()
            )]
        );
    }

    #[test]
    fn notices_other_setup_ignores_problem() {
        assert_eq!(
            done(Some("p")).notices(OTHER_KEY),
            vec![CutNotice::hint(
                "Obrázek je nakrájený pro sestavu DELL; nastaví se, až ji znovu připojíte.".into()
            )]
        );
    }

    #[test]
    fn notices_other_setup_is_hint() {
        assert_eq!(
            done(None).notices(OTHER_KEY),
            vec![CutNotice::hint(
                "Obrázek je nakrájený pro sestavu DELL; nastaví se, až ji znovu připojíte.".into()
            )]
        );
    }

    #[test]
    fn notices_current_lists_warnings() {
        let n = done(None).notices(CUT_KEY);
        assert_eq!(n.len(), 2);
        assert!(n.iter().all(|x| !x.error));
        assert_eq!(n[0].text, "Malé rozlišení");
    }

    #[test]
    fn shown_problem_without_cut_result() {
        let setup = view(CUT_KEY, Some("p"));
        assert_eq!(setup.shown_problem(None), Some("p"));
        assert_eq!(setup.shown_problem(Some(&CutStatus::Idle)), Some("p"));
        assert_eq!(view(CUT_KEY, None).shown_problem(None), None);
    }

    #[test]
    fn shown_problem_hidden_when_cut_result_reports_it() {
        let setup = view(CUT_KEY, Some("p"));
        assert_eq!(setup.shown_problem(Some(&done(Some("p")))), None);
    }

    #[test]
    fn shown_problem_kept_when_cut_result_differs() {
        let setup = view(CUT_KEY, Some("p"));
        assert_eq!(setup.shown_problem(Some(&done(Some("q")))), Some("p"));
        assert_eq!(setup.shown_problem(Some(&done(None))), Some("p"));
        assert_eq!(
            setup.shown_problem(Some(&CutStatus::Failed("p".into()))),
            Some("p")
        );
    }

    #[test]
    fn shown_problem_kept_for_cut_of_other_setup() {
        let setup = view(OTHER_KEY, Some("p"));
        assert_eq!(setup.shown_problem(Some(&done(Some("p")))), Some("p"));
    }

    fn named(mut d: Display, name: &str) -> Display {
        d.name = name.to_string();
        d
    }

    #[test]
    fn verified_setup_name() {
        let displays: Vec<Display> = verified_displays()
            .into_iter()
            .map(|d| {
                let name = if d.builtin {
                    "Vestavěný displej"
                } else {
                    "DELL P2419H"
                };
                named(d, name)
            })
            .collect();
        let setup = Setup::from_displays(&displays);
        assert_eq!(setup_name(&setup), "2× DELL P2419H + Vestavěný displej");
    }

    #[test]
    fn different_monitors_in_setup_order() {
        let setup = Setup::from_displays(&[
            named(dell(2, DELL_L, 0.0, 0.0), "A"),
            named(dell(3, DELL_R, 1920.0, 0.0), "B"),
        ]);
        assert_eq!(setup_name(&setup), "A + B");
    }

    #[test]
    fn builtin_is_last() {
        let setup = Setup::from_displays(&[
            named(notebook((0.0, 0.0, 1512.0, 982.0)), "Vestavěný displej"),
            named(dell(2, DELL_L, 0.0, -1080.0), "DELL"),
        ]);
        assert!(setup.displays[0].display.builtin);
        assert_eq!(setup_name(&setup), "DELL + Vestavěný displej");
    }

    #[test]
    fn empty_name_is_unknown_monitor() {
        for name in ["", "   "] {
            let setup = Setup::from_displays(&[named(dell(2, DELL_L, 0.0, 0.0), name)]);
            assert_eq!(setup_name(&setup), "Neznámý monitor");
            assert_eq!(setup_view(&setup).displays[0].name, "Neznámý monitor");
        }
    }

    #[test]
    fn no_displays() {
        let setup = Setup::from_displays(&[]);
        assert_eq!(setup_name(&setup), "Žádný displej");
        assert!(setup_view(&setup).displays.is_empty());
    }

    #[test]
    fn mirrored_group_counts_once() {
        let mut left = named(dell(2, DELL_L, 0.0, 0.0), "DELL P2419H");
        left.mirror_of = Some(3);
        let right = named(dell(3, DELL_R, 0.0, 0.0), "DELL P2419H");
        let setup = Setup::from_displays(&[left, right]);
        let view = setup_view(&setup);
        assert_eq!(view.name, "DELL P2419H");
        assert_eq!(view.displays.len(), 1);
    }

    #[test]
    fn view_lists_displays() {
        let setup = verified_setup();
        let view = setup_view(&setup);
        assert_eq!(view.key, setup_key(&setup.id()));
        assert!(!view.known);
        assert_eq!(view.problem, None);
        assert_eq!(view.displays.len(), 3);
        for (v, d) in view.displays.iter().zip(&setup.displays) {
            assert_eq!(v.builtin, d.display.builtin);
            assert_eq!(v.pixel_size, d.display.pixel_size);
        }
        let book = &view.displays[0];
        let source = &setup.displays[0].display;
        assert!(book.builtin);
        assert_eq!(book.rotation, Rotation::R0);
        assert_eq!(
            book.pixel_size,
            PixelSize {
                width: 3024,
                height: 1964
            }
        );
        assert_eq!(book.size_mm, display_size_mm(source, None));
    }

    #[test]
    fn view_roundtrips_json() {
        let view = setup_view(&verified_setup());
        assert!(!view.known);
        let json = serde_json::to_string(&view).unwrap();
        let back: SetupView = serde_json::from_str(&json).unwrap();
        assert_eq!(back, view);
    }
}
