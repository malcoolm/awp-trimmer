//! Sousedství displejů z uspořádání v Nastavení → Monitory (body): kdo s kým sousedí
//! a z které strany. Ukládá se jako množina, aby šlo poznat, že se po změně sestavy
//! (přesunutí, změna rozlišení, otočení) sousedství změnilo (spec 7.3).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::display::PointRect;
use crate::setup::{Setup, SetupMember};

/// Tolerance dotyku hran a nejkratší společný úsek v bodech (roh není sousedství).
const TOUCH_TOLERANCE_PT: f64 = 1.0;

/// Strana displeje `a`, na které leží `b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// Protější strana.
    pub fn opposite(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        }
    }
}

/// `b` leží na straně `side` displeje `a`; normalizované: `a < b`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Adjacency {
    pub a: SetupMember,
    pub b: SetupMember,
    pub side: Side,
}

/// Hrana v bodech mezi dvěma displeji sestavy: indexy do `setup.displays`, strana `a`
/// a délka společné hrany v bodech.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub side: Side,
    pub shared_pt: f64,
}

/// Všechny dotyky displejů sestavy.
pub fn edges(setup: &Setup) -> Vec<Edge> {
    let mut out = Vec::new();
    for (a, da) in setup.displays.iter().enumerate() {
        for (b, db) in setup.displays.iter().enumerate().skip(a + 1) {
            if let Some((side, shared_pt)) = touch(&da.display.frame, &db.display.frame) {
                out.push(Edge {
                    a,
                    b,
                    side,
                    shared_pt,
                });
            }
        }
    }
    out
}

/// Strana `a`, na které leží `b`, a délka společného úseku; `None`, když se nedotýkají.
fn touch(a: &PointRect, b: &PointRect) -> Option<(Side, f64)> {
    let overlap = |a0: f64, a1: f64, b0: f64, b1: f64| a1.min(b1) - a0.max(b0);
    let near = |p: f64, q: f64| (p - q).abs() <= TOUCH_TOLERANCE_PT;
    let vertical = overlap(a.y, a.y + a.height, b.y, b.y + b.height);
    let horizontal = overlap(a.x, a.x + a.width, b.x, b.x + b.width);
    let side = if near(a.x + a.width, b.x) && vertical > TOUCH_TOLERANCE_PT {
        (Side::Right, vertical)
    } else if near(b.x + b.width, a.x) && vertical > TOUCH_TOLERANCE_PT {
        (Side::Left, vertical)
    } else if near(a.y + a.height, b.y) && horizontal > TOUCH_TOLERANCE_PT {
        (Side::Bottom, horizontal)
    } else if near(b.y + b.height, a.y) && horizontal > TOUCH_TOLERANCE_PT {
        (Side::Top, horizontal)
    } else {
        return None;
    };
    Some(side)
}

/// Sousedství sestavy jako množina (pro uložení a porovnání).
pub fn adjacencies(setup: &Setup) -> BTreeSet<Adjacency> {
    edges(setup)
        .into_iter()
        .map(|e| {
            let (a, b) = (&setup.displays[e.a].member, &setup.displays[e.b].member);
            if a <= b {
                Adjacency {
                    a: a.clone(),
                    b: b.clone(),
                    side: e.side,
                }
            } else {
                Adjacency {
                    a: b.clone(),
                    b: a.clone(),
                    side: e.side.opposite(),
                }
            }
        })
        .collect()
}

/// Zda se sousedství sestavy liší od uloženého (spec 7.3: kontrola po každé změně).
pub fn adjacency_changed(stored: &BTreeSet<Adjacency>, setup: &Setup) -> bool {
    *stored != adjacencies(setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::*;
    use crate::setup::Setup;

    #[test]
    fn verified_setup_adjacency() {
        let s = verified_setup();
        let (nb, l, r) = (
            member(&s, &BUILTIN),
            member(&s, &DELL_L),
            member(&s, &DELL_R),
        );
        let expected: BTreeSet<Adjacency> = [
            Adjacency {
                a: nb.clone(),
                b: l.clone(),
                side: Side::Top,
            },
            Adjacency {
                a: nb,
                b: r.clone(),
                side: Side::Top,
            },
            Adjacency {
                a: l,
                b: r,
                side: Side::Right,
            },
        ]
        .into_iter()
        .collect();
        assert_eq!(adjacencies(&s), expected);
    }

    #[test]
    fn edges_report_shared_length() {
        let s = verified_setup();
        let idx = |id| {
            s.displays
                .iter()
                .position(|d| d.member == member(&s, id))
                .unwrap()
        };
        let shared = |a, b| {
            edges(&s)
                .into_iter()
                .find(|e| (e.a, e.b) == (a, b) || (e.a, e.b) == (b, a))
                .map(|e| e.shared_pt)
                .unwrap()
        };
        let (nb, l, r) = (idx(&BUILTIN), idx(&DELL_L), idx(&DELL_R));
        assert_eq!(shared(l, r), 1080.0);
        assert_eq!(shared(nb, l), 840.0);
        assert_eq!(shared(nb, r), 672.0);
    }

    #[test]
    fn corner_touch_is_not_adjacent() {
        let s = Setup::from_displays(&[
            display(
                1,
                BUILTIN,
                (0.0, 0.0, 100.0, 100.0),
                (100, 100),
                (100.0, 100.0),
            ),
            display(
                2,
                DELL_L,
                (100.0, 100.0, 100.0, 100.0),
                (100, 100),
                (100.0, 100.0),
            ),
        ]);
        assert!(adjacencies(&s).is_empty());
    }

    #[test]
    fn near_touch_within_tolerance_is_adjacent() {
        let s = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0), dell(3, DELL_R, 1920.5, 0.0)]);
        assert_eq!(adjacencies(&s).len(), 1);
    }

    #[test]
    fn resolution_change_keeps_adjacency() {
        let stored = adjacencies(&verified_setup());
        let mut displays = verified_displays();
        displays[0] = notebook((0.0, 0.0, 1800.0, 1169.0));
        assert!(!adjacency_changed(
            &stored,
            &Setup::from_displays(&displays)
        ));
    }

    #[test]
    fn moved_display_changes_adjacency() {
        let stored = adjacencies(&verified_setup());
        let mut displays = verified_displays();
        displays[0] = notebook((2760.0, 0.0, 1512.0, 982.0));
        assert!(adjacency_changed(&stored, &Setup::from_displays(&displays)));
    }
}
