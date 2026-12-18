//! Úpravy rozmístění displejů v okně (spec `2026-12-17-rozestaveni-v-okne-design.md`):
//! překryv, přichytávání hran a středů, posun do počátku a výřez stolu.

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

/// Okraj výřezu stolu kolem obsahu jako podíl delší strany obrysu (místo pro odtažení).
const DESK_MARGIN: f64 = 0.06;

/// Výřez stolu v mm, který ukazuje všechny `rects` (displeje a obrázek) s okrajem;
/// `None`, když není co ukázat.
pub fn desk_view(rects: impl IntoIterator<Item = RectMm>) -> Option<RectMm> {
    let bounds = bounds(rects)?;
    let margin = DESK_MARGIN * bounds.width.max(bounds.height);
    Some(RectMm {
        x: bounds.x - margin,
        y: bounds.y - margin,
        width: bounds.width + 2.0 * margin,
        height: bounds.height + 2.0 * margin,
    })
}

/// Výřez stolu po posunu displeje: zůstává `current`, dokud se do něj obsah vejde, aby se
/// nehýbaly displeje, se kterými uživatel nepohnul; jinak nový podle [`desk_view`].
pub fn desk_view_after_move(
    current: RectMm,
    rects: impl IntoIterator<Item = RectMm>,
) -> Option<RectMm> {
    let rects: Vec<RectMm> = rects.into_iter().collect();
    let bounds = bounds(rects.iter().copied())?;
    let fits = bounds.x >= current.x
        && bounds.y >= current.y
        && bounds.x + bounds.width <= current.x + current.width
        && bounds.y + bounds.height <= current.y + current.height;
    if fits {
        Some(current)
    } else {
        desk_view(rects)
    }
}

/// Nejmenší obdélník, který obsahuje všechny `rects`.
fn bounds(rects: impl IntoIterator<Item = RectMm>) -> Option<RectMm> {
    rects
        .into_iter()
        .map(|r| (r.x, r.y, r.x + r.width, r.y + r.height))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        .map(|(x1, y1, x2, y2)| RectMm {
            x: x1,
            y: y1,
            width: x2 - x1,
            height: y2 - y1,
        })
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
    fn desk_view_is_bounds_with_margin() {
        let rects = [rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)];
        // Obrys 200 × 50, okraj 6 % delší strany = 12 mm.
        assert_eq!(desk_view(rects), Some(rect(-12.0, -12.0, 224.0, 74.0)));
    }

    #[test]
    fn desk_view_of_nothing_is_none() {
        assert_eq!(desk_view([]), None);
    }

    #[test]
    fn desk_view_stays_while_content_fits() {
        let before = [rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)];
        let current = desk_view(before).unwrap();
        // Druhý displej odjede o 10 mm doprava, pořád se vejde do okraje.
        let after = [rect(0.0, 0.0, 100.0, 50.0), rect(110.0, 0.0, 100.0, 50.0)];
        assert_eq!(desk_view_after_move(current, after), Some(current));
        // Přisunutí zpět výřez také nemění.
        let closer = [rect(0.0, 0.0, 100.0, 50.0), rect(90.0, 0.0, 100.0, 50.0)];
        assert_eq!(desk_view_after_move(current, closer), Some(current));
    }

    #[test]
    fn desk_view_refits_when_content_leaves() {
        let before = [rect(0.0, 0.0, 100.0, 50.0), rect(100.0, 0.0, 100.0, 50.0)];
        let current = desk_view(before).unwrap();
        let after = [rect(0.0, 0.0, 100.0, 50.0), rect(130.0, 0.0, 100.0, 50.0)];
        assert_eq!(desk_view_after_move(current, after), desk_view(after));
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
