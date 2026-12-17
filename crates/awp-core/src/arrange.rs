//! Úpravy rozmístění displejů v okně (spec `2026-12-17-rozestaveni-v-okne-design.md`):
//! překryv, přichytávání hran a středů a posun do počátku.

use std::collections::BTreeSet;

use crate::layout::{PhysicalLayout, RectMm};
use crate::setup::SetupMember;

/// Vzdálenost, do které se hrana nebo střed taženého displeje přichytí k jinému displeji.
pub const SNAP_MM: f64 = 3.0;

/// Nejmenší průnik (šířka i výška) v mm, který je překryv; dotyk hranou překryv není.
const OVERLAP_TOLERANCE_MM: f64 = 0.01;

/// Členové, kteří se s jiným displejem překrývají.
pub fn overlaps(layout: &PhysicalLayout) -> BTreeSet<SetupMember> {
    let displays = &layout.displays;
    let mut found = BTreeSet::new();
    for (i, a) in displays.iter().enumerate() {
        for b in &displays[i + 1..] {
            if intersects(a.rect, b.rect) {
                found.insert(a.member.clone());
                found.insert(b.member.clone());
            }
        }
    }
    found
}

fn intersects(a: RectMm, b: RectMm) -> bool {
    let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    width > OVERLAP_TOLERANCE_MM && height > OVERLAP_TOLERANCE_MM
}

/// Navržený obdélník displeje `index` přichycený k ostatním displejům: na každé ose zvlášť
/// se nejbližší z jeho hran a středu, která je do `tolerance_mm` od hrany nebo středu jiného
/// displeje, srovná přesně a obdélník se posune o tento rozdíl.
pub fn snap(layout: &PhysicalLayout, index: usize, proposed: RectMm, tolerance_mm: f64) -> RectMm {
    let others: Vec<RectMm> = layout
        .displays
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, d)| d.rect)
        .collect();
    let dx = nearest_shift(
        lines(proposed.x, proposed.width),
        others.iter().flat_map(|r| lines(r.x, r.width)),
        tolerance_mm,
    );
    let dy = nearest_shift(
        lines(proposed.y, proposed.height),
        others.iter().flat_map(|r| lines(r.y, r.height)),
        tolerance_mm,
    );
    RectMm {
        x: proposed.x + dx,
        y: proposed.y + dy,
        ..proposed
    }
}

/// Hrany a střed úsečky `start`..`start + length`.
fn lines(start: f64, length: f64) -> [f64; 3] {
    [start, start + length / 2.0, start + length]
}

/// Nejmenší posun (v absolutní hodnotě, nejvýš `tolerance`), který srovná některou z `own`
/// s některou z `targets`; 0, když žádný není.
fn nearest_shift(own: [f64; 3], targets: impl Iterator<Item = f64>, tolerance: f64) -> f64 {
    let targets: Vec<f64> = targets.collect();
    own.iter()
        .flat_map(|o| targets.iter().map(move |t| t - o))
        .filter(|d| d.abs() <= tolerance)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0)
}

/// Rozmístění posunuté tak, aby nejmenší x i y byly 0.
pub fn normalized(layout: &PhysicalLayout) -> PhysicalLayout {
    let min_x = layout
        .displays
        .iter()
        .map(|d| d.rect.x)
        .fold(f64::INFINITY, f64::min);
    let min_y = layout
        .displays
        .iter()
        .map(|d| d.rect.y)
        .fold(f64::INFINITY, f64::min);
    if !min_x.is_finite() || !min_y.is_finite() {
        return layout.clone();
    }
    let mut out = layout.clone();
    for d in &mut out.displays {
        d.rect.x -= min_x;
        d.rect.y -= min_y;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutDisplay;

    fn member(i: u32) -> SetupMember {
        SetupMember {
            identities: Vec::new(),
            ordinal: i,
        }
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> RectMm {
        RectMm {
            x,
            y,
            width,
            height,
        }
    }

    fn layout(rects: &[RectMm]) -> PhysicalLayout {
        PhysicalLayout {
            displays: rects
                .iter()
                .enumerate()
                .map(|(i, r)| LayoutDisplay {
                    member: member(i as u32),
                    rect: *r,
                })
                .collect(),
        }
    }

    #[test]
    fn touching_edges_do_not_overlap() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)]);
        assert!(overlaps(&l).is_empty());
    }

    #[test]
    fn overlapping_pair_is_reported() {
        let l = layout(&[
            rect(0.0, 0.0, 100.0, 50.0),
            rect(99.0, 10.0, 100.0, 50.0),
            rect(500.0, 0.0, 100.0, 50.0),
        ]);
        assert_eq!(overlaps(&l), BTreeSet::from([member(0), member(1)]));
    }

    #[test]
    fn overlap_tolerance_is_hundredth_mm() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0), rect(99.995, 0.0, 100.0, 50.0)]);
        assert!(overlaps(&l).is_empty());
    }

    #[test]
    fn snap_left_edge_to_right_edge() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0), rect(300.0, 200.0, 80.0, 40.0)]);
        let snapped = snap(&l, 1, rect(102.0, 200.0, 80.0, 40.0), SNAP_MM);
        assert_eq!(snapped, rect(100.0, 200.0, 80.0, 40.0));
    }

    #[test]
    fn snap_centers_vertically() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 200.0), rect(300.0, 0.0, 80.0, 100.0)]);
        // Střed A je 100; střed B při y = 52 je 102 -> přichytí se na y = 50.
        let snapped = snap(&l, 1, rect(400.0, 52.0, 80.0, 100.0), SNAP_MM);
        assert_eq!(snapped, rect(400.0, 50.0, 80.0, 100.0));
    }

    #[test]
    fn snap_axes_independently() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0), rect(300.0, 300.0, 80.0, 40.0)]);
        let snapped = snap(&l, 1, rect(101.0, 120.0, 80.0, 40.0), SNAP_MM);
        assert_eq!(snapped, rect(100.0, 120.0, 80.0, 40.0));
    }

    #[test]
    fn no_snap_beyond_tolerance() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0), rect(300.0, 300.0, 80.0, 40.0)]);
        let proposed = rect(104.0, 120.0, 80.0, 40.0);
        assert_eq!(snap(&l, 1, proposed, SNAP_MM), proposed);
    }

    #[test]
    fn snap_picks_nearest_candidate() {
        // Levá hrana B (101) je 1 mm od pravé hrany A (100) a 2 mm od levé hrany C (103).
        let l = layout(&[
            rect(0.0, 0.0, 100.0, 50.0),
            rect(300.0, 300.0, 80.0, 40.0),
            rect(103.0, 500.0, 50.0, 50.0),
        ]);
        let snapped = snap(&l, 1, rect(101.0, 120.0, 80.0, 40.0), SNAP_MM);
        assert_eq!(snapped.x, 100.0);
    }

    #[test]
    fn snap_ignores_itself() {
        let l = layout(&[rect(0.0, 0.0, 100.0, 50.0)]);
        let proposed = rect(1.0, 1.0, 100.0, 50.0);
        assert_eq!(snap(&l, 0, proposed, SNAP_MM), proposed);
    }

    #[test]
    fn normalized_moves_min_to_zero() {
        let l = layout(&[rect(-50.0, 10.0, 60.0, 40.0), rect(20.0, 30.0, 60.0, 40.0)]);
        assert_eq!(
            normalized(&l),
            layout(&[rect(0.0, 0.0, 60.0, 40.0), rect(70.0, 20.0, 60.0, 40.0)])
        );
    }
}
