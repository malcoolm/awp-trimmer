//! Fyzické rozložení („virtuální stůl“ v mm), odvozené z uspořádání v bodech.
//!
//! Displeje se skládají po sousedech od největšího displeje (návrh
//! `2026-12-14-fyzicke-rozlozeni-design.md`, varianta A): každý se přiloží k už umístěnému
//! sousedovi, se kterým má nejdelší společnou hranu, ke stejné straně jako v Nastavení.
//! Podél hrany se hrany nebo středy zarovnané v bodech přichytí, jinak se zachová poměrná
//! poloha. Velikosti jsou ve skutečných mm, takže obrázek navazuje i mezi displeji
//! s různou hustotou pixelů.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::adjacency::{Adjacency, Side, adjacencies, edges};
use crate::bezel::MemberBezels;
use crate::display::PointRect;
use crate::setup::{Setup, SetupMember};
use crate::size::display_size_mm;

/// Tolerance přichycení hran a středů v bodech.
const SNAP_TOLERANCE_PT: f64 = 2.0;
/// Největší smysluplná mezera mezi displeji; větší (i neplatná) se bere jako 0.
const MAX_GAP_MM: f64 = 1000.0;
/// Relativní tolerance porovnání velikostí s uloženým rozložením: macOS hlásí v jiném
/// režimu o zlomek procenta jinou fyzickou velikost téhož monitoru.
const SIZE_TOLERANCE: f64 = 0.01;

/// Obdélník v mm, x doprava, y dolů.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectMm {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDisplay {
    pub member: SetupMember,
    pub rect: RectMm,
}

/// Fyzické rozložení; nejmenší x i y je 0. Pořadí jako `setup.displays`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalLayout {
    pub displays: Vec<LayoutDisplay>,
}

/// Uložené rozložení sestavy se sousedstvím, ze kterého vzniklo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredLayout {
    pub adjacency: BTreeSet<Adjacency>,
    pub layout: PhysicalLayout,
}

/// Jak vzniklo rozložení vrácené z `layout_for`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutOutcome {
    /// Uložené rozložení platí dál (např. změna rozlišení bez změny sousedství).
    Reused,
    /// Nově odvozené: nebylo uložené, změnili se členové nebo velikosti.
    Derived,
    /// Nově odvozené, protože se změnilo sousedství; aplikace upozorní
    /// „Rozložení se změnilo – zkontrolovat“ (spec 7.3).
    AdjacencyChanged,
}

/// Rozložení pro sestavu: uložené, když se nezměnilo sousedství, členové ani velikosti
/// displejů; jinak nově odvozené.
pub fn layout_for(
    setup: &Setup,
    stored: Option<&StoredLayout>,
    default_gap_mm: f64,
    bezels: &MemberBezels,
    diagonals: &BTreeMap<SetupMember, f64>,
) -> (StoredLayout, LayoutOutcome) {
    let adjacency = adjacencies(setup);
    let outcome = match stored {
        None => LayoutOutcome::Derived,
        Some(st) if !same_members(setup, &st.layout) => LayoutOutcome::Derived,
        Some(st) if st.adjacency != adjacency => LayoutOutcome::AdjacencyChanged,
        Some(st) if !same_sizes(setup, &st.layout, diagonals) => LayoutOutcome::Derived,
        Some(st) => return (st.clone(), LayoutOutcome::Reused),
    };
    let fresh = StoredLayout {
        adjacency,
        layout: derive_layout(setup, default_gap_mm, bezels, diagonals),
    };
    (fresh, outcome)
}

fn same_members(setup: &Setup, layout: &PhysicalLayout) -> bool {
    setup.displays.len() == layout.displays.len()
        && setup
            .displays
            .iter()
            .zip(&layout.displays)
            .all(|(d, l)| d.member == l.member)
}

/// Velikosti displejů v mm odpovídají uloženému rozložení (tolerance 1 %).
pub(crate) fn same_sizes(
    setup: &Setup,
    layout: &PhysicalLayout,
    diagonals: &BTreeMap<SetupMember, f64>,
) -> bool {
    setup.displays.iter().zip(&layout.displays).all(|(d, l)| {
        let mm = display_size_mm(&d.display, diagonals.get(&d.member).copied());
        let similar = |a: f64, b: f64| (a - b).abs() <= SIZE_TOLERANCE * a.abs().max(b.abs());
        similar(mm.width, l.rect.width) && similar(mm.height, l.rect.height)
    })
}

/// Mezery mezi sousedy z rámečků členů: součet přilehlých rámečků, nezadaný (nebo neplatný)
/// rámeček je polovina výchozí mezery.
struct Gaps<'a> {
    setup: &'a Setup,
    bezels: &'a MemberBezels,
    /// Platná výchozí mezera.
    default: f64,
}

impl Gaps<'_> {
    /// Rámeček displeje `i` na straně `side`.
    fn bezel(&self, i: usize, side: Side) -> f64 {
        self.bezels
            .get(&self.setup.displays[i].member)
            .and_then(|b| b.side(side))
            .filter(|v| v.is_finite() && (0.0..=MAX_GAP_MM).contains(v))
            .unwrap_or(self.default / 2.0)
    }

    /// Mezera mezi displejem `parent` a displejem `child`, který leží na straně `side`
    /// rodiče.
    fn between(&self, parent: usize, child: usize, side: Side) -> f64 {
        self.bezel(parent, side) + self.bezel(child, side.opposite())
    }
}

/// Odvodí fyzické rozložení sestavy. Mezera mezi sousedy je součet jejich přilehlých
/// rámečků (`bezels`, zobrazená orientace); nezadaný rámeček je `default_gap_mm / 2`.
/// Výchozí mezera záporná, neplatná nebo větší než 1 m se bere jako 0.
/// `diagonals`: úhlopříčky zadané uživatelem podle člena.
pub fn derive_layout(
    setup: &Setup,
    default_gap_mm: f64,
    bezels: &MemberBezels,
    diagonals: &BTreeMap<SetupMember, f64>,
) -> PhysicalLayout {
    let gap = if default_gap_mm.is_finite() && default_gap_mm > 0.0 && default_gap_mm <= MAX_GAP_MM
    {
        default_gap_mm
    } else {
        0.0
    };
    let gaps = Gaps {
        setup,
        bezels,
        default: gap,
    };
    let n = setup.displays.len();
    let mut rects: Vec<Option<RectMm>> = vec![None; n];
    if n == 0 {
        return PhysicalLayout { displays: vec![] };
    }
    let sizes: Vec<(f64, f64)> = setup
        .displays
        .iter()
        .map(|d| {
            let mm = display_size_mm(&d.display, diagonals.get(&d.member).copied());
            (mm.width, mm.height)
        })
        .collect();
    // Kořen je největší displej: menší se přikládají k větším, takže se jejich poloha
    // přepočítává měřítkem většího displeje a malá odchylka v bodech zůstane malá i v mm.
    let root = (0..n)
        .max_by(|&a, &b| {
            (sizes[a].0 * sizes[a].1)
                .total_cmp(&(sizes[b].0 * sizes[b].1))
                .then(b.cmp(&a))
        })
        .unwrap_or(0);
    rects[root] = Some(RectMm {
        x: 0.0,
        y: 0.0,
        width: sizes[root].0,
        height: sizes[root].1,
    });

    // Hrany oběma směry: (rodič, dítě, strana rodiče, na které dítě leží, délka).
    let directed: Vec<(usize, usize, Side, f64)> = edges(setup)
        .into_iter()
        .flat_map(|e| {
            [
                (e.a, e.b, e.side, e.shared_pt),
                (e.b, e.a, e.side.opposite(), e.shared_pt),
            ]
        })
        .collect();

    loop {
        // Přikládat po sousedech, dokud nějaký neumístěný displej sousedí s umístěným.
        while let Some(child) = directed
            .iter()
            .filter(|(p, c, _, _)| rects[*p].is_some() && rects[*c].is_none())
            .max_by(|x, y| x.3.total_cmp(&y.3).then(y.1.cmp(&x.1)).then(y.0.cmp(&x.0)))
            .map(|e| e.1)
        {
            let contacts: Vec<Contact> = directed
                .iter()
                .filter(|(_, c, _, _)| *c == child)
                .filter_map(|&(p, _, side, shared)| {
                    rects[p].map(|mm| Contact {
                        mm,
                        pt: setup.displays[p].display.frame,
                        side,
                        shared,
                        gap: gaps.between(p, child, side),
                    })
                })
                .collect();
            rects[child] = Some(place(
                &contacts,
                &setup.displays[child].display.frame,
                sizes[child],
            ));
        }
        // Displej, který s umístěnými nesousedí: k nejbližšímu umístěnému podle polohy
        // v bodech (vedle, nad, pod nebo do rohu), pak se po sousedech pokračuje dál.
        let Some(i) = (0..n).find(|&i| rects[i].is_none()) else {
            break;
        };
        rects[i] = Some(place_detached(&gaps, &rects, i, sizes[i]));
    }

    let placed: Vec<RectMm> = rects.into_iter().flatten().collect();
    let min_x = placed.iter().map(|r| r.x).fold(f64::MAX, f64::min);
    let min_y = placed.iter().map(|r| r.y).fold(f64::MAX, f64::min);
    PhysicalLayout {
        displays: setup
            .displays
            .iter()
            .zip(placed)
            .map(|(d, r)| LayoutDisplay {
                member: d.member.clone(),
                rect: RectMm {
                    x: r.x - min_x,
                    y: r.y - min_y,
                    ..r
                },
            })
            .collect(),
    }
}

/// Umístěný soused dítěte: jeho obdélník v mm a v bodech, strana souseda, na které dítě
/// leží, délka společné hrany v bodech a mezera mezi nimi v mm.
struct Contact {
    mm: RectMm,
    pt: PointRect,
    side: Side,
    shared: f64,
    gap: f64,
}

/// Umístí dítě podle umístěných sousedů. Každou osu určí nejdelší pevný dotyk na ní
/// (soused vlevo/vpravo určí x, nad/pod y); osu bez pevného dotyku určí zarovnání podél
/// hrany souseda s nejdelší hranou. Tak se dva displeje vedle sebe pod velkým displejem
/// dotknou i v mm, místo aby se překryly nebo rozjely.
fn place(contacts: &[Contact], c_pt: &PointRect, size: (f64, f64)) -> RectMm {
    let (w, h) = size;
    let best = |sides: [Side; 2]| {
        contacts
            .iter()
            .filter(|c| sides.contains(&c.side))
            .max_by(|a, b| a.shared.total_cmp(&b.shared))
    };
    let horizontal = best([Side::Left, Side::Right]);
    let vertical = best([Side::Top, Side::Bottom]);
    let x = match (horizontal, vertical) {
        (Some(c), _) if c.side == Side::Right => c.mm.x + c.mm.width + c.gap,
        (Some(c), _) => c.mm.x - c.gap - w,
        (None, Some(c)) => along(
            (c.mm.x, c.mm.width),
            (c.pt.x, c.pt.width),
            (c_pt.x, c_pt.width),
            w,
        ),
        (None, None) => 0.0,
    };
    let y = match (vertical, horizontal) {
        (Some(c), _) if c.side == Side::Bottom => c.mm.y + c.mm.height + c.gap,
        (Some(c), _) => c.mm.y - c.gap - h,
        (None, Some(c)) => along(
            (c.mm.y, c.mm.height),
            (c.pt.y, c.pt.height),
            (c_pt.y, c_pt.height),
            h,
        ),
        (None, None) => 0.0,
    };
    RectMm {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Umístí displej, který s umístěnými nesousedí, k nejbližšímu z nich podle středů v bodech:
/// na každé ose vedle něj, když tak leží i v bodech, jinak podle zarovnání. Když by
/// se překrýval (nebo má neplatný rámec), dá se vpravo od všech umístěných.
fn place_detached(gaps: &Gaps<'_>, rects: &[Option<RectMm>], i: usize, size: (f64, f64)) -> RectMm {
    let setup = gaps.setup;
    let (w, h) = size;
    let c_pt = setup.displays[i].display.frame;
    let placed: Vec<(usize, RectMm, PointRect)> = rects
        .iter()
        .zip(&setup.displays)
        .enumerate()
        .filter_map(|(j, (r, d))| r.map(|mm| (j, mm, d.display.frame)))
        .collect();
    let finite = [c_pt.x, c_pt.y, c_pt.width, c_pt.height]
        .iter()
        .all(|v| v.is_finite());
    let center = |r: &PointRect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let nearest = placed.iter().min_by(|a, b| {
        let dist = |r: &PointRect| {
            let (cx, cy) = center(r);
            let (ox, oy) = center(&c_pt);
            (cx - ox).hypot(cy - oy)
        };
        dist(&a.2).total_cmp(&dist(&b.2))
    });
    // `after`/`before`: strana souseda `q`, za kterou / před kterou dítě na ose leží.
    let beside = |c0: f64,
                  c_len: f64,
                  q: usize,
                  q0: f64,
                  q_len: f64,
                  q_mm: (f64, f64),
                  len_mm: f64,
                  (after, before): (Side, Side)| {
        if c0 >= q0 + q_len - SNAP_TOLERANCE_PT {
            Some(q_mm.0 + q_mm.1 + gaps.between(q, i, after))
        } else if c0 + c_len <= q0 + SNAP_TOLERANCE_PT {
            Some(q_mm.0 - gaps.between(q, i, before) - len_mm)
        } else {
            None
        }
    };
    let candidate = nearest.filter(|_| finite).and_then(|&(q, q_mm, q_pt)| {
        let bx = beside(
            c_pt.x,
            c_pt.width,
            q,
            q_pt.x,
            q_pt.width,
            (q_mm.x, q_mm.width),
            w,
            (Side::Right, Side::Left),
        );
        let by = beside(
            c_pt.y,
            c_pt.height,
            q,
            q_pt.y,
            q_pt.height,
            (q_mm.y, q_mm.height),
            h,
            (Side::Bottom, Side::Top),
        );
        if bx.is_none() && by.is_none() {
            return None;
        }
        Some(RectMm {
            x: bx.unwrap_or_else(|| {
                along(
                    (q_mm.x, q_mm.width),
                    (q_pt.x, q_pt.width),
                    (c_pt.x, c_pt.width),
                    w,
                )
            }),
            y: by.unwrap_or_else(|| {
                along(
                    (q_mm.y, q_mm.height),
                    (q_pt.y, q_pt.height),
                    (c_pt.y, c_pt.height),
                    h,
                )
            }),
            width: w,
            height: h,
        })
    });
    match candidate {
        Some(r)
            if r.x.is_finite()
                && r.y.is_finite()
                && !placed.iter().any(|(_, q, _)| overlap(*q, r)) =>
        {
            r
        }
        _ => {
            // Vpravo od nejpravějšího umístěného, mezera z rámečků těch dvou.
            let (rightmost, right) = placed
                .iter()
                .map(|(j, r, _)| (*j, r.x + r.width))
                .fold((i, f64::MIN), |a, b| if b.1 > a.1 { b } else { a });
            let gap = if rightmost == i {
                gaps.default
            } else {
                gaps.between(rightmost, i, Side::Right)
            };
            let top = placed.iter().map(|(_, r, _)| r.y).fold(f64::MAX, f64::min);
            RectMm {
                x: right + gap,
                y: top,
                width: w,
                height: h,
            }
        }
    }
}

/// Překryv dvou obdélníků (dotyk hranou se nepočítá).
fn overlap(a: RectMm, b: RectMm) -> bool {
    const EPS: f64 = 1e-6;
    a.x + EPS < b.x + b.width
        && b.x + EPS < a.x + a.width
        && a.y + EPS < b.y + b.height
        && b.y + EPS < a.y + a.height
}

/// Začátek dítěte v mm na ose podél hrany. Vstupy jsou (začátek, délka) rodiče v mm,
/// rodiče v bodech a dítěte v bodech; `len_mm` je délka dítěte v mm.
fn along(p_mm: (f64, f64), p_pt: (f64, f64), c_pt: (f64, f64), len_mm: f64) -> f64 {
    let near = |a: f64, b: f64| (a - b).abs() <= SNAP_TOLERANCE_PT;
    let (p_start, p_len) = p_pt;
    let (c_start, c_len) = c_pt;
    if near(c_start, p_start) {
        p_mm.0
    } else if near(c_start + c_len, p_start + p_len) {
        p_mm.0 + p_mm.1 - len_mm
    } else if near(c_start + c_len / 2.0, p_start + p_len / 2.0) || p_len <= 0.0 {
        p_mm.0 + p_mm.1 / 2.0 - len_mm / 2.0
    } else {
        let t = (c_start + c_len / 2.0 - p_start) / p_len;
        p_mm.0 + t * p_mm.1 - len_mm / 2.0
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::bezel::SideBezels;
    use crate::display::{Display, DisplayIdentity};
    use crate::fixtures::*;
    use crate::setup::Setup;

    const EPS: f64 = 0.01;

    fn rect_of(layout: &PhysicalLayout, setup: &Setup, system_id: u32) -> RectMm {
        let member = &setup
            .displays
            .iter()
            .find(|d| d.display.system_id == system_id)
            .unwrap()
            .member;
        layout
            .displays
            .iter()
            .find(|d| &d.member == member)
            .unwrap()
            .rect
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < EPS
    }

    fn overlaps(a: RectMm, b: RectMm) -> bool {
        a.x + EPS < b.x + b.width
            && b.x + EPS < a.x + a.width
            && a.y + EPS < b.y + b.height
            && b.y + EPS < a.y + a.height
    }

    fn no_overlaps(layout: &PhysicalLayout) -> bool {
        let r: Vec<RectMm> = layout.displays.iter().map(|d| d.rect).collect();
        (0..r.len()).all(|i| (i + 1..r.len()).all(|j| !overlaps(r[i], r[j])))
    }

    fn layout(displays: &[Display], gap: f64) -> (Setup, PhysicalLayout) {
        let setup = Setup::from_displays(displays);
        let layout = derive_layout(&setup, gap, &BTreeMap::new(), &BTreeMap::new());
        (setup, layout)
    }

    fn bezels(setup: &Setup, entries: &[(DisplayIdentity, SideBezels)]) -> MemberBezels {
        entries
            .iter()
            .map(|(id, b)| (member(setup, id), *b))
            .collect()
    }

    fn with_bezels(
        displays: &[Display],
        entries: &[(DisplayIdentity, SideBezels)],
    ) -> (Setup, PhysicalLayout) {
        let setup = Setup::from_displays(displays);
        let b = bezels(&setup, entries);
        let layout = derive_layout(&setup, 15.0, &b, &BTreeMap::new());
        (setup, layout)
    }

    fn two_dells() -> Vec<Display> {
        vec![dell(2, DELL_L, 0.0, 0.0), dell(3, DELL_R, 1920.0, 0.0)]
    }

    /// Mezera mezi pravou hranou levého Dellu a levou hranou pravého.
    fn dell_gap(s: &Setup, l: &PhysicalLayout) -> f64 {
        let (left, right) = (rect_of(l, s, 2), rect_of(l, s, 3));
        right.x - (left.x + left.width)
    }

    #[test]
    fn no_bezels_match_uniform_gap() {
        let (s, uniform) = layout(&two_dells(), 10.0);
        let five = SideBezels {
            right: Some(5.0),
            left: Some(5.0),
            ..SideBezels::default()
        };
        let (_, l) = with_bezels(&two_dells(), &[(DELL_L, five), (DELL_R, five)]);
        assert_eq!(l, uniform);
        assert!(close(dell_gap(&s, &l), 10.0));
    }

    #[test]
    fn gap_is_sum_of_adjacent_bezels() {
        let left = SideBezels {
            right: Some(4.0),
            left: Some(100.0),
            ..SideBezels::default()
        };
        let right = SideBezels {
            left: Some(6.0),
            right: Some(100.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&two_dells(), &[(DELL_L, left), (DELL_R, right)]);
        assert!(close(dell_gap(&s, &l), 10.0), "{l:?}");
    }

    #[test]
    fn one_entered_side_uses_default_for_other() {
        let left = SideBezels {
            right: Some(4.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&two_dells(), &[(DELL_L, left)]);
        assert!(close(dell_gap(&s, &l), 11.5), "{l:?}");
    }

    #[test]
    fn invalid_bezel_counts_as_unset() {
        let bad = SideBezels {
            right: Some(-3.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&two_dells(), &[(DELL_L, bad)]);
        assert!(close(dell_gap(&s, &l), 15.0), "{l:?}");
    }

    #[test]
    fn vertical_gap_uses_top_and_bottom() {
        let displays = [
            dell(2, DELL_L, 0.0, 0.0),
            notebook((204.0, 1080.0, 1512.0, 982.0)),
        ];
        let d = SideBezels {
            bottom: Some(20.0),
            ..SideBezels::default()
        };
        let nb = SideBezels {
            top: Some(5.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&displays, &[(DELL_L, d), (BUILTIN, nb)]);
        let (dl, n) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(close(n.y - (dl.y + dl.height), 25.0), "{l:?}");
    }

    #[test]
    fn detached_display_uses_bezels() {
        // Notebook je v bodech vpravo od Dellu, ale nedotýká se ho.
        let displays = [
            dell(2, DELL_L, 0.0, 0.0),
            notebook((2000.0, 0.0, 1512.0, 982.0)),
        ];
        let d = SideBezels {
            right: Some(3.0),
            ..SideBezels::default()
        };
        let nb = SideBezels {
            left: Some(2.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&displays, &[(DELL_L, d), (BUILTIN, nb)]);
        let (dl, n) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(close(n.x - (dl.x + dl.width), 5.0), "{l:?}");
    }

    #[test]
    fn detached_fallback_uses_bezels() {
        // Rámec notebooku není konečný: umístí se vpravo od všech umístěných.
        let displays = [
            dell(2, DELL_L, 0.0, 0.0),
            notebook((f64::NAN, 0.0, 1512.0, 982.0)),
        ];
        let d = SideBezels {
            right: Some(3.0),
            ..SideBezels::default()
        };
        let nb = SideBezels {
            left: Some(2.0),
            ..SideBezels::default()
        };
        let (s, l) = with_bezels(&displays, &[(DELL_L, d), (BUILTIN, nb)]);
        let (dl, n) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(close(n.x - (dl.x + dl.width), 5.0), "{l:?}");
    }

    #[test]
    fn stored_layout_ignores_new_bezels() {
        let setup = Setup::from_displays(&two_dells());
        let (stored, _) = layout_for(&setup, None, 15.0, &BTreeMap::new(), &BTreeMap::new());
        let wide = SideBezels {
            right: Some(50.0),
            left: Some(50.0),
            ..SideBezels::default()
        };
        let b = bezels(&setup, &[(DELL_L, wide), (DELL_R, wide)]);
        let (again, outcome) = layout_for(&setup, Some(&stored), 15.0, &b, &BTreeMap::new());
        assert_eq!(outcome, LayoutOutcome::Reused);
        assert_eq!(again, stored);
    }

    #[test]
    fn verified_setup_layout() {
        let (s, l) = layout(&verified_displays(), 0.0);
        let (nb, left, right) = (rect_of(&l, &s, 1), rect_of(&l, &s, 2), rect_of(&l, &s, 3));
        assert!(close(left.x, 0.0) && close(left.y, 0.0), "{left:?}");
        assert!(close(right.x, 531.493) && close(right.y, 0.0), "{right:?}");
        assert!(close(nb.x, 357.633) && close(nb.y, 298.965), "{nb:?}");
        assert!(no_overlaps(&l));
    }

    #[test]
    fn notebook_under_junction_stays_near_junction() {
        // Skutečné uspořádání: střed notebooku (756) je 8 bodů vpravo od spoje Dellů (748).
        let (s, l) = layout(
            &[
                notebook((0.0, 0.0, 1512.0, 982.0)),
                dell(2, DELL_L, -1172.0, -1080.0),
                dell(3, DELL_R, 748.0, -1080.0),
            ],
            0.0,
        );
        let (nb, right) = (rect_of(&l, &s, 1), rect_of(&l, &s, 3));
        let offset = nb.x + nb.width / 2.0 - right.x;
        let expected = 8.0 * DELL_MM.0 / 1920.0;
        assert!(
            close(offset, expected),
            "posun od spoje {offset} mm, čekáno {expected}"
        );
    }

    fn big(frame: (f64, f64, f64, f64), mm: (f64, f64)) -> Display {
        let id = crate::display::DisplayIdentity {
            vendor: 9,
            model: 9,
            serial: 9,
        };
        display(9, id, frame, (3840, 2160), mm)
    }

    fn assert_siblings_touch(l: &PhysicalLayout, s: &Setup, left: u32, right: u32, top: RectMm) {
        let (a, b) = (rect_of(l, s, left), rect_of(l, s, right));
        assert!(no_overlaps(l), "překryv: {a:?} {b:?}");
        assert!(
            close(b.x, a.x + a.width),
            "sousedé se nedotýkají: {a:?} {b:?}"
        );
        assert!(close(a.y, top.y + top.height) && close(b.y, top.y + top.height));
    }

    #[test]
    fn big_27in_over_two_fhd_keeps_siblings_touching() {
        let (s, l) = layout(
            &[
                big((0.0, -1440.0, 2560.0, 1440.0), (597.0, 336.0)),
                dell(2, DELL_L, -640.0, 0.0),
                dell(3, DELL_R, 1280.0, 0.0),
            ],
            0.0,
        );
        assert_siblings_touch(&l, &s, 2, 3, rect_of(&l, &s, 9));
    }

    #[test]
    fn big_32in_at_1x_over_two_fhd_keeps_siblings_touching() {
        let (s, l) = layout(
            &[
                big((0.0, -2160.0, 3840.0, 2160.0), (708.0, 398.0)),
                dell(2, DELL_L, 0.0, 0.0),
                dell(3, DELL_R, 1920.0, 0.0),
            ],
            0.0,
        );
        assert_siblings_touch(&l, &s, 2, 3, rect_of(&l, &s, 9));
    }

    #[test]
    fn big_over_notebook_and_fhd_keeps_siblings_touching() {
        let (s, l) = layout(
            &[
                big((0.0, -1440.0, 2560.0, 1440.0), (597.0, 336.0)),
                notebook((-200.0, 0.0, 1512.0, 982.0)),
                dell(3, DELL_R, 1312.0, 0.0),
            ],
            0.0,
        );
        assert_siblings_touch(&l, &s, 1, 3, rect_of(&l, &s, 9));
    }

    #[test]
    fn disconnected_group_keeps_its_structure() {
        let far = crate::display::DisplayIdentity {
            vendor: 7,
            model: 7,
            serial: 7,
        };
        let (s, l) = layout(
            &[
                dell(2, DELL_L, 0.0, 0.0),
                dell(3, DELL_R, 1920.0, 0.0),
                display(
                    4,
                    far,
                    (10000.0, 5000.0, 1920.0, 1080.0),
                    (1920, 1080),
                    (509.9, 286.8),
                ),
                notebook((10204.0, 6080.0, 1512.0, 982.0)),
            ],
            0.0,
        );
        let (d, nb) = (rect_of(&l, &s, 4), rect_of(&l, &s, 1));
        assert!(
            close(nb.y, d.y + d.height),
            "notebook není pod svým monitorem: {d:?} {nb:?}"
        );
        assert!(
            close(nb.x + nb.width / 2.0, d.x + d.width / 2.0),
            "{d:?} {nb:?}"
        );
        assert!(no_overlaps(&l));
    }

    #[test]
    fn corner_touching_display_keeps_its_direction() {
        let (s, l) = layout(
            &[
                dell(2, DELL_L, 0.0, 0.0),
                notebook((1920.0, 1080.0, 1512.0, 982.0)),
            ],
            0.0,
        );
        let (d, nb) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(
            close(nb.x, d.x + d.width) && close(nb.y, d.y + d.height),
            "{d:?} {nb:?}"
        );
    }

    #[test]
    fn resolution_change_reuses_stored_layout() {
        let none = BTreeMap::new();
        let (stored, outcome) = layout_for(&verified_setup(), None, 0.0, &BTreeMap::new(), &none);
        assert_eq!(outcome, LayoutOutcome::Derived);
        let mut displays = verified_displays();
        displays[0] = notebook((0.0, 0.0, 1800.0, 1169.0));
        let changed = Setup::from_displays(&displays);
        let (again, outcome) = layout_for(&changed, Some(&stored), 0.0, &BTreeMap::new(), &none);
        assert_eq!(outcome, LayoutOutcome::Reused);
        assert_eq!(again, stored);
    }

    #[test]
    fn slightly_different_reported_size_reuses_layout() {
        // macOS hlásí v jiném režimu trochu jinou velikost (Dell 1280×720: 533×300 mm).
        let none = BTreeMap::new();
        let (stored, _) = layout_for(&verified_setup(), None, 0.0, &BTreeMap::new(), &none);
        let mut displays = verified_displays();
        displays[2].physical_mm = Some(crate::display::SizeMm {
            width: 532.984,
            height: 299.803,
        });
        let (again, outcome) = layout_for(
            &Setup::from_displays(&displays),
            Some(&stored),
            0.0,
            &BTreeMap::new(),
            &none,
        );
        assert_eq!(outcome, LayoutOutcome::Reused);
        assert_eq!(again, stored);
    }

    #[test]
    fn moved_display_relayouts_with_notice() {
        let none = BTreeMap::new();
        let (stored, _) = layout_for(&verified_setup(), None, 0.0, &BTreeMap::new(), &none);
        let mut displays = verified_displays();
        displays[0] = notebook((2760.0, 0.0, 1512.0, 982.0));
        let (again, outcome) = layout_for(
            &Setup::from_displays(&displays),
            Some(&stored),
            0.0,
            &BTreeMap::new(),
            &none,
        );
        assert_eq!(outcome, LayoutOutcome::AdjacencyChanged);
        assert_ne!(again.layout, stored.layout);
    }

    #[test]
    fn changed_diagonal_relayouts_without_notice() {
        let setup = verified_setup();
        let (stored, _) = layout_for(&setup, None, 0.0, &BTreeMap::new(), &BTreeMap::new());
        let diagonals: BTreeMap<_, _> = [(member(&setup, &DELL_L), 27.0)].into_iter().collect();
        let (again, outcome) = layout_for(&setup, Some(&stored), 0.0, &BTreeMap::new(), &diagonals);
        assert_eq!(outcome, LayoutOutcome::Derived);
        assert_ne!(again.layout, stored.layout);
    }

    #[test]
    fn gap_separates_neighbours() {
        let (s, l) = layout(
            &[dell(2, DELL_L, 0.0, 0.0), dell(3, DELL_R, 1920.0, 0.0)],
            10.0,
        );
        let right = rect_of(&l, &s, 3);
        assert!(close(right.x, 541.493) && close(right.y, 0.0), "{right:?}");
    }

    #[test]
    fn centred_notebook_stays_centred() {
        let (s, l) = layout(
            &[
                dell(2, DELL_L, 0.0, -1080.0),
                notebook((204.0, 0.0, 1512.0, 982.0)),
            ],
            0.0,
        );
        let (d, nb) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(
            close(d.x + d.width / 2.0, nb.x + nb.width / 2.0),
            "{d:?} {nb:?}"
        );
    }

    #[test]
    fn right_aligned_edges_stay_aligned() {
        let (s, l) = layout(
            &[
                dell(2, DELL_L, 0.0, -1080.0),
                notebook((408.0, 0.0, 1512.0, 982.0)),
            ],
            0.0,
        );
        let (d, nb) = (rect_of(&l, &s, 2), rect_of(&l, &s, 1));
        assert!(close(d.x + d.width, nb.x + nb.width), "{d:?} {nb:?}");
    }

    #[test]
    fn ultrawide_next_to_portrait_bottom_aligned() {
        let (s, l) = layout(
            &[
                display(
                    1,
                    DELL_L,
                    (0.0, 0.0, 5120.0, 1440.0),
                    (5120, 1440),
                    (1196.0, 336.0),
                ),
                display(
                    2,
                    DELL_R,
                    (5120.0, -480.0, 1080.0, 1920.0),
                    (1080, 1920),
                    (336.0, 597.0),
                ),
            ],
            0.0,
        );
        let (wide, tall) = (rect_of(&l, &s, 1), rect_of(&l, &s, 2));
        assert!(
            close(wide.y + wide.height, tall.y + tall.height),
            "{wide:?} {tall:?}"
        );
        assert!(close(tall.x, 1195.902), "{tall:?}");
    }

    #[test]
    fn disconnected_display_goes_right_of_others() {
        let (s, l) = layout(
            &[
                dell(2, DELL_L, 0.0, 0.0),
                dell(3, DELL_R, 1920.0, 0.0),
                notebook((10000.0, 5000.0, 1512.0, 982.0)),
            ],
            0.0,
        );
        let nb = rect_of(&l, &s, 1);
        let right = rect_of(&l, &s, 3);
        assert!(nb.x + EPS >= right.x + right.width, "{nb:?} {right:?}");
        assert!(no_overlaps(&l));
    }

    #[test]
    fn invalid_gap_is_zero() {
        let (_, zero) = layout(&verified_displays(), 0.0);
        let (_, negative) = layout(&verified_displays(), -5.0);
        let (_, nan) = layout(&verified_displays(), f64::NAN);
        let (_, huge) = layout(&verified_displays(), 1e308);
        assert_eq!(negative, zero);
        assert_eq!(nan, zero);
        assert_eq!(huge, zero);
    }

    #[test]
    fn grid_of_equal_monitors_has_no_overlap() {
        let id = |serial| crate::display::DisplayIdentity {
            vendor: 4268,
            model: 41180,
            serial,
        };
        let (_, l) = layout(
            &[
                dell(1, id(1), 0.0, 0.0),
                dell(2, id(2), 1920.0, 0.0),
                dell(3, id(3), 0.0, 1080.0),
                dell(4, id(4), 1920.0, 1080.0),
            ],
            0.0,
        );
        assert!(no_overlaps(&l));
        let right = l
            .displays
            .iter()
            .map(|d| d.rect.x + d.rect.width)
            .fold(0.0, f64::max);
        let bottom = l
            .displays
            .iter()
            .map(|d| d.rect.y + d.rect.height)
            .fold(0.0, f64::max);
        assert!(
            close(right, 1062.986) && close(bottom, 597.930),
            "{right} {bottom}"
        );
    }

    #[test]
    fn diagonal_override_changes_size() {
        let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
        let diagonals: BTreeMap<_, _> = [(member(&setup, &DELL_L), 27.0)].into_iter().collect();
        let l = derive_layout(&setup, 0.0, &BTreeMap::new(), &diagonals);
        assert!(
            close(l.displays[0].rect.width, 597.726),
            "{:?}",
            l.displays[0].rect
        );
    }

    #[test]
    fn single_and_empty_setup() {
        let (_, single) = layout(&[dell(2, DELL_L, 300.0, -50.0)], 0.0);
        assert!(close(single.displays[0].rect.x, 0.0) && close(single.displays[0].rect.y, 0.0));
        let (_, empty) = layout(&[], 0.0);
        assert!(empty.displays.is_empty());
    }
}
