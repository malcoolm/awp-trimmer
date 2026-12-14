//! Fyzické rozložení („virtuální stůl“ v mm), odvozené z uspořádání v bodech.
//!
//! Displeje se skládají po sousedech od největšího displeje (návrh
//! `2026-12-14-fyzicke-rozlozeni-design.md`, varianta A): každý se přiloží k už umístěnému
//! sousedovi, se kterým má nejdelší společnou hranu, ke stejné straně jako v Nastavení.
//! Podél hrany se hrany nebo středy zarovnané v bodech přichytí, jinak se zachová poměrná
//! poloha. Velikosti jsou ve skutečných mm, takže obrázek navazuje i mezi displeji
//! s různou hustotou pixelů.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::adjacency::{Side, edges};
use crate::display::PointRect;
use crate::setup::{Setup, SetupMember};
use crate::size::display_size_mm;

/// Tolerance přichycení hran a středů v bodech.
const SNAP_TOLERANCE_PT: f64 = 2.0;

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

/// Odvodí fyzické rozložení sestavy. `gap_mm` je mezera mezi sousedy (rámečky); záporná
/// nebo neplatná se bere jako 0. `diagonals`: úhlopříčky zadané uživatelem podle člena.
pub fn derive_layout(
    setup: &Setup,
    gap_mm: f64,
    diagonals: &BTreeMap<SetupMember, f64>,
) -> PhysicalLayout {
    let gap = if gap_mm.is_finite() && gap_mm > 0.0 {
        gap_mm
    } else {
        0.0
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
        let next = directed
            .iter()
            .filter(|(p, c, _, _)| rects[*p].is_some() && rects[*c].is_none())
            .max_by(|x, y| x.3.total_cmp(&y.3).then(y.1.cmp(&x.1)).then(y.0.cmp(&x.0)))
            .copied();
        let Some((parent, child, side, _)) = next else {
            break;
        };
        let Some(p_mm) = rects[parent] else {
            break;
        };
        rects[child] = Some(attach(
            p_mm,
            &setup.displays[parent].display.frame,
            &setup.displays[child].display.frame,
            sizes[child],
            side,
            gap,
        ));
    }

    // Displeje, které s ostatními nesousedí: postupně vpravo od dosavadního obrysu.
    for i in 0..n {
        if rects[i].is_none() {
            let right = rects
                .iter()
                .flatten()
                .map(|r| r.x + r.width)
                .fold(f64::MIN, f64::max);
            let top = rects.iter().flatten().map(|r| r.y).fold(f64::MAX, f64::min);
            rects[i] = Some(RectMm {
                x: right + gap,
                y: top,
                width: sizes[i].0,
                height: sizes[i].1,
            });
        }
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

/// Přiloží dítě (velikost `size` v mm) ke straně `side` rodiče umístěného v `p_mm`.
fn attach(
    p_mm: RectMm,
    p_pt: &PointRect,
    c_pt: &PointRect,
    size: (f64, f64),
    side: Side,
    gap: f64,
) -> RectMm {
    let (w, h) = size;
    match side {
        Side::Left | Side::Right => {
            let x = if side == Side::Right {
                p_mm.x + p_mm.width + gap
            } else {
                p_mm.x - gap - w
            };
            let y = along(
                (p_mm.y, p_mm.height),
                (p_pt.y, p_pt.height),
                (c_pt.y, c_pt.height),
                h,
            );
            RectMm {
                x,
                y,
                width: w,
                height: h,
            }
        }
        Side::Top | Side::Bottom => {
            let y = if side == Side::Bottom {
                p_mm.y + p_mm.height + gap
            } else {
                p_mm.y - gap - h
            };
            let x = along(
                (p_mm.x, p_mm.width),
                (p_pt.x, p_pt.width),
                (c_pt.x, c_pt.width),
                w,
            );
            RectMm {
                x,
                y,
                width: w,
                height: h,
            }
        }
    }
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
    use crate::display::Display;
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
        let layout = derive_layout(&setup, gap, &BTreeMap::new());
        (setup, layout)
    }

    #[test]
    fn verified_setup_layout() {
        let (s, l) = layout(&verified_displays(), 0.0);
        let (nb, left, right) = (rect_of(&l, &s, 1), rect_of(&l, &s, 2), rect_of(&l, &s, 3));
        assert!(close(left.x, 0.0) && close(left.y, 0.0), "{left:?}");
        assert!(close(right.x, 530.087) && close(right.y, 0.0), "{right:?}");
        assert!(close(nb.x, 356.288) && close(nb.y, 301.451), "{nb:?}");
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

    #[test]
    fn gap_separates_neighbours() {
        let (s, l) = layout(
            &[dell(2, DELL_L, 0.0, 0.0), dell(3, DELL_R, 1920.0, 0.0)],
            10.0,
        );
        let right = rect_of(&l, &s, 3);
        assert!(close(right.x, 540.087) && close(right.y, 0.0), "{right:?}");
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
        assert!(close(tall.x, 1196.0), "{tall:?}");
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
        assert_eq!(negative, zero);
        assert_eq!(nan, zero);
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
            close(right, 1060.174) && close(bottom, 602.902),
            "{right} {bottom}"
        );
    }

    #[test]
    fn diagonal_override_changes_size() {
        let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
        let diagonals: BTreeMap<_, _> = [(member(&setup, &DELL_L), 27.0)].into_iter().collect();
        let l = derive_layout(&setup, 0.0, &diagonals);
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
