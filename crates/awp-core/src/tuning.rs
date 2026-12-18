//! Stav doladění rozmístění testovacím obrazcem (story #30): obrazec leží přes všechny
//! displeje, uživatel posouvá obrazec na vybraném displeji, dokud nenavazuje; ve skutečnosti
//! se tím opačným směrem posouvá displej v rozložení.

use serde::{Deserialize, Serialize};

use crate::arrange::{normalized, outline, overlaps};
use crate::layout::{PhysicalLayout, RectMm};

/// Základní krok posunu (mm).
pub const STEP_MM: f64 = 1.0;
/// Krok posunu se Shiftem (mm).
pub const STEP_SHIFT_MM: f64 = 10.0;

/// Rozpracované doladění jedné sestavy.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    pub key: String,
    pub names: Vec<String>,
    /// Rozložení při zahájení; vztažné pro posun obrazce.
    pub start: PhysicalLayout,
    /// Rozložení s probíhajícími úpravami.
    pub layout: PhysicalLayout,
    /// Obrys původního rozložení, kam se kreslí obrazec.
    pub outline: RectMm,
    pub selected: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TuningError {
    #[error("Displeje se překrývají")]
    Overlap,
}

impl Tuning {
    pub fn new(key: String, names: Vec<String>, layout: PhysicalLayout) -> Tuning {
        let outline = outline(layout.displays.iter().map(|d| d.rect)).unwrap_or(RectMm {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        });
        Tuning {
            key,
            names,
            start: layout.clone(),
            layout,
            outline,
            selected: None,
            error: None,
        }
    }

    /// Vybere displej; index mimo rozsah se ignoruje.
    pub fn select(&mut self, index: usize) {
        if index < self.layout.displays.len() {
            self.selected = Some(index);
        }
        self.error = None;
    }

    /// Posune obrazec na vybraném displeji o (`dx`, `dy`), tedy displej o (−`dx`, −`dy`).
    pub fn nudge_pattern(&mut self, dx: f64, dy: f64) {
        let Some(index) = self.selected else {
            return;
        };
        if let Some(d) = self.layout.displays.get_mut(index) {
            d.rect.x -= dx;
            d.rect.y -= dy;
        }
        self.error = None;
    }

    /// Posun obrazce displeje od začátku (mm).
    pub fn offset(&self, index: usize) -> (f64, f64) {
        match (
            self.start.displays.get(index),
            self.layout.displays.get(index),
        ) {
            (Some(s), Some(l)) => (s.rect.x - l.rect.x, s.rect.y - l.rect.y),
            _ => (0.0, 0.0),
        }
    }

    /// Rozložení k potvrzení (posunuté k počátku), nebo chyba při překryvu.
    pub fn confirmable(&self) -> Result<PhysicalLayout, TuningError> {
        if overlaps(&self.layout).is_empty() {
            Ok(normalized(&self.layout))
        } else {
            Err(TuningError::Overlap)
        }
    }

    pub fn view(&self) -> TuningView {
        // Členové sestavy jsou navzájem různí, takže člena lze přiřadit k indexu displeje.
        let overlapping = overlaps(&self.layout);
        TuningView {
            key: self.key.clone(),
            names: self.names.clone(),
            layout: self.layout.clone(),
            outline: self.outline,
            selected: self.selected,
            overlapping: self
                .layout
                .displays
                .iter()
                .enumerate()
                .filter(|(_, d)| overlapping.contains(&d.member))
                .map(|(i, _)| i)
                .collect(),
            offsets: (0..self.layout.displays.len())
                .map(|i| self.offset(i))
                .collect(),
            error: self.error.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuningView {
    pub key: String,
    pub names: Vec<String>,
    pub layout: PhysicalLayout,
    pub outline: RectMm,
    pub selected: Option<usize>,
    pub overlapping: Vec<usize>,
    pub offsets: Vec<(f64, f64)>,
    pub error: Option<String>,
}

/// Jedna složka posunu: znaménko (+ nebo −, nula bez něj), desetinná čárka, bez zbytečných
/// desetinných míst.
fn signed_mm(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    let sign = if rounded > 0.0 { '+' } else { '\u{2212}' };
    let text = format!("{}", rounded.abs()).replace('.', ",");
    format!("{sign}{text}")
}

/// Text posunu obrazce, např. „posunuto o x +3 mm, y −1 mm“.
pub fn offset_text(dx: f64, dy: f64) -> String {
    format!("posunuto o x {} mm, y {} mm", signed_mm(dx), signed_mm(dy))
}

/// Rozteč mřížky obrazce (mm).
pub const GRID_MM: f64 = 50.0;
/// Rozteč kružnic obrazce (mm).
pub const CIRCLE_STEP_MM: f64 = 100.0;

/// Jeden tah testovacího obrazce; souřadnice jsou v mm na stole.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Stroke {
    Grid { from: (f64, f64), to: (f64, f64) },
    Diagonal { from: (f64, f64), to: (f64, f64) },
    Circle { center: (f64, f64), radius: f64 },
}

/// Největší přijatelný rozměr obdélníku (mm); větší vstup se bere za neplatný, aby se
/// cykly přes mřížku a kružnice nemohly neúměrně protáhnout.
const MAX_EXTENT_MM: f64 = 100_000.0;

fn is_valid(r: RectMm) -> bool {
    [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())
        && r.width > 0.0
        && r.height > 0.0
        && r.width <= MAX_EXTENT_MM
        && r.height <= MAX_EXTENT_MM
        && r.x.abs() <= MAX_EXTENT_MM
        && r.y.abs() <= MAX_EXTENT_MM
}

/// Protíná úsečka obdélník (včetně hran a případu, kdy leží celá uvnitř)? Liang–Barsky.
fn segment_hits(from: (f64, f64), to: (f64, f64), r: RectMm) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let checks = [
        (-dx, from.0 - r.x),
        (dx, r.x + r.width - from.0),
        (-dy, from.1 - r.y),
        (dy, r.y + r.height - from.1),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

/// Svislé nebo vodorovné čáry mřížky: násobky `GRID_MM` v rozsahu [`start`, `end`].
fn grid_values(start: f64, end: f64) -> impl Iterator<Item = f64> {
    let first = (start / GRID_MM).ceil() as i64;
    let last = (end / GRID_MM).floor() as i64;
    (first..=last).map(|k| k as f64 * GRID_MM)
}

/// Tahy obrazce, které protínají `area` (obdélník displeje); `outline` je obrys všech
/// displejů na začátku doladění. Obrazec je vázaný na souřadnice stolu, takže posun `area`
/// jím nehne. Při neplatném vstupu (nulový, záporný či nekonečný rozměr) vrací prázdný seznam.
pub fn pattern(outline: RectMm, area: RectMm) -> Vec<Stroke> {
    if !is_valid(outline) || !is_valid(area) {
        return Vec::new();
    }
    let mut strokes = Vec::new();
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    for x in grid_values(area.x, right) {
        strokes.push(Stroke::Grid {
            from: (x, area.y),
            to: (x, bottom),
        });
    }
    for y in grid_values(area.y, bottom) {
        strokes.push(Stroke::Grid {
            from: (area.x, y),
            to: (right, y),
        });
    }
    let (ox2, oy2) = (outline.x + outline.width, outline.y + outline.height);
    for (from, to) in [
        ((outline.x, outline.y), (ox2, oy2)),
        ((ox2, outline.y), (outline.x, oy2)),
    ] {
        if segment_hits(from, to, area) {
            strokes.push(Stroke::Diagonal { from, to });
        }
    }
    let center = (
        outline.x + outline.width / 2.0,
        outline.y + outline.height / 2.0,
    );
    let nearest = {
        let dx = (area.x - center.0).max(0.0).max(center.0 - right);
        let dy = (area.y - center.1).max(0.0).max(center.1 - bottom);
        dx.hypot(dy)
    };
    let farthest = {
        let dx = (center.0 - area.x).abs().max((center.0 - right).abs());
        let dy = (center.1 - area.y).abs().max((center.1 - bottom).abs());
        dx.hypot(dy)
    };
    let first = ((nearest / CIRCLE_STEP_MM).ceil() as i64).max(1);
    let last = (farthest / CIRCLE_STEP_MM).floor() as i64;
    for k in first..=last {
        strokes.push(Stroke::Circle {
            center,
            radius: k as f64 * CIRCLE_STEP_MM,
        });
    }
    strokes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutDisplay;
    use crate::setup::SetupMember;

    fn member(i: u32) -> SetupMember {
        SetupMember {
            identities: Vec::new(),
            ordinal: i,
        }
    }

    fn two() -> PhysicalLayout {
        let d = |i: u32, x: f64| LayoutDisplay {
            member: member(i),
            rect: RectMm {
                x,
                y: 0.0,
                width: 500.0,
                height: 300.0,
            },
        };
        PhysicalLayout {
            displays: vec![d(0, 0.0), d(1, 515.0)],
        }
    }

    fn tuning() -> Tuning {
        Tuning::new("k".into(), vec!["A".into(), "B".into()], two())
    }

    #[test]
    fn new_has_no_selection_and_start_outline() {
        let t = tuning();
        assert_eq!(t.selected, None);
        assert_eq!(
            t.outline,
            RectMm {
                x: 0.0,
                y: 0.0,
                width: 1015.0,
                height: 300.0
            }
        );
    }

    #[test]
    fn nudge_without_selection_does_nothing() {
        let mut t = tuning();
        t.nudge_pattern(5.0, 5.0);
        assert_eq!(t.layout, t.start);
    }

    #[test]
    fn nudge_up_moves_display_down() {
        let mut t = tuning();
        t.select(1);
        t.nudge_pattern(0.0, -1.0);
        assert_eq!(t.layout.displays[1].rect.y, 1.0);
    }

    #[test]
    fn nudge_keeps_other_displays() {
        let mut t = tuning();
        t.select(1);
        t.nudge_pattern(10.0, 0.0);
        assert_eq!(t.layout.displays[0], t.start.displays[0]);
        assert_eq!(t.layout.displays[1].rect.x, 505.0);
    }

    #[test]
    fn select_out_of_range_is_ignored() {
        let mut t = tuning();
        t.select(5);
        assert_eq!(t.selected, None);
    }

    #[test]
    fn select_clears_error() {
        let mut t = tuning();
        t.error = Some("chyba".into());
        t.select(0);
        assert_eq!(t.error, None);
    }

    #[test]
    fn offset_is_pattern_shift() {
        let mut t = tuning();
        t.select(1);
        t.nudge_pattern(3.0, -1.0);
        assert_eq!(t.offset(1), (3.0, -1.0));
        assert_eq!(t.offset(0), (0.0, 0.0));
    }

    #[test]
    fn confirm_normalizes() {
        let mut t = tuning();
        t.layout.displays[0].rect.x = -20.0;
        t.layout.displays[1].rect.x = 600.0;
        let l = t.confirmable().unwrap();
        let min_x = l
            .displays
            .iter()
            .map(|d| d.rect.x)
            .fold(f64::INFINITY, f64::min);
        assert_eq!(min_x, 0.0);
        assert_eq!(l.displays[1].rect.x - l.displays[0].rect.x, 620.0);
    }

    #[test]
    fn confirm_rejects_overlap() {
        let mut t = tuning();
        t.select(1);
        t.nudge_pattern(100.0, 0.0);
        assert_eq!(t.confirmable(), Err(TuningError::Overlap));
        assert_eq!(t.view().overlapping, vec![0, 1]);
    }

    #[test]
    fn nudge_clears_error() {
        let mut t = tuning();
        t.error = Some("chyba".into());
        t.select(0);
        t.nudge_pattern(1.0, 0.0);
        assert_eq!(t.error, None);
    }

    #[test]
    fn offset_text_formats_sign_and_comma() {
        assert_eq!(offset_text(3.0, -1.0), "posunuto o x +3 mm, y \u{2212}1 mm");
        assert_eq!(offset_text(0.5, 0.0), "posunuto o x +0,5 mm, y 0 mm");
    }

    #[test]
    fn overlapping_leaves_out_third_display() {
        let mut layout = two();
        let mut third = layout.displays[1].clone();
        third.member = member(2);
        third.rect.x = 2000.0;
        layout.displays.push(third);
        let mut t = Tuning::new("k".into(), vec![], layout);
        t.select(1);
        t.nudge_pattern(100.0, 0.0);
        assert_eq!(t.view().overlapping, vec![0, 1]);
    }

    #[test]
    fn offset_text_rounds_to_tenths() {
        assert_eq!(offset_text(-0.04, 10.25), "posunuto o x 0 mm, y +10,3 mm");
    }

    #[test]
    fn nudge_moves_only_first_display_when_selected() {
        let mut t = tuning();
        t.select(0);
        t.nudge_pattern(2.0, 0.0);
        assert_eq!(t.layout.displays[0].rect.x, -2.0);
        assert_eq!(t.layout.displays[1], t.start.displays[1]);
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> RectMm {
        RectMm {
            x,
            y,
            width,
            height,
        }
    }

    fn grid_xs(strokes: &[Stroke]) -> Vec<f64> {
        strokes
            .iter()
            .filter_map(|s| match s {
                Stroke::Grid { from, to } if from.0 == to.0 => Some(from.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn grid_lines_inside_area() {
        let strokes = pattern(rect(0.0, 0.0, 1000.0, 300.0), rect(60.0, 0.0, 100.0, 40.0));
        assert_eq!(grid_xs(&strokes), vec![100.0, 150.0]);
        assert!(strokes.contains(&Stroke::Grid {
            from: (100.0, 0.0),
            to: (100.0, 40.0)
        }));
        assert!(strokes.contains(&Stroke::Grid {
            from: (60.0, 0.0),
            to: (160.0, 0.0)
        }));
        let ys: Vec<f64> = strokes
            .iter()
            .filter_map(|s| match s {
                Stroke::Grid { from, to } if from.1 == to.1 => Some(from.1),
                _ => None,
            })
            .collect();
        assert_eq!(ys, vec![0.0]);
    }

    #[test]
    fn pattern_is_anchored() {
        let o = rect(0.0, 0.0, 1000.0, 300.0);
        let a = pattern(o, rect(60.0, 0.0, 100.0, 40.0));
        let b = pattern(o, rect(67.0, 0.0, 100.0, 40.0));
        assert_eq!(grid_xs(&a), vec![100.0, 150.0]);
        assert_eq!(grid_xs(&b), vec![100.0, 150.0]);
    }

    #[test]
    fn grid_includes_edges_on_grid_lines() {
        let strokes = pattern(rect(0.0, 0.0, 1000.0, 300.0), rect(50.0, 0.0, 50.0, 40.0));
        assert_eq!(grid_xs(&strokes), vec![50.0, 100.0]);
    }

    #[test]
    fn grid_handles_negative_coordinates() {
        let strokes = pattern(
            rect(-200.0, 0.0, 1000.0, 300.0),
            rect(-120.0, 0.0, 100.0, 40.0),
        );
        assert_eq!(grid_xs(&strokes), vec![-100.0, -50.0]);
    }

    fn diagonals(strokes: &[Stroke]) -> usize {
        strokes
            .iter()
            .filter(|s| matches!(s, Stroke::Diagonal { .. }))
            .count()
    }

    fn radii(strokes: &[Stroke]) -> Vec<f64> {
        strokes
            .iter()
            .filter_map(|s| match s {
                Stroke::Circle { radius, .. } => Some(*radius),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn diagonal_missing_area_inside_outline_is_skipped() {
        // Obdélník uvnitř obrysu, ale mezi oběma úhlopříčkami.
        let strokes = pattern(rect(0.0, 0.0, 1000.0, 300.0), rect(450.0, 0.0, 100.0, 20.0));
        assert_eq!(diagonals(&strokes), 0);
    }

    #[test]
    fn diagonal_crossing_area_without_endpoint_inside() {
        let strokes = pattern(
            rect(0.0, 0.0, 1000.0, 300.0),
            rect(400.0, 100.0, 200.0, 100.0),
        );
        assert_eq!(diagonals(&strokes), 2);
    }

    #[test]
    fn circle_with_center_inside_area() {
        // Střed (500, 150) leží uvnitř; nejvzdálenější roh je ve vzdálenosti ≈ 111,8.
        let strokes = pattern(
            rect(0.0, 0.0, 1000.0, 300.0),
            rect(400.0, 100.0, 200.0, 100.0),
        );
        assert_eq!(radii(&strokes), vec![100.0]);
    }

    #[test]
    fn circle_on_farthest_bound_is_included() {
        // Nejvzdálenější roh (200, 100) od středu (500, 500): přesně 500.
        let strokes = pattern(
            rect(0.0, 0.0, 1000.0, 1000.0),
            rect(200.0, 100.0, 100.0, 100.0),
        );
        assert_eq!(radii(&strokes).last(), Some(&500.0));
    }

    #[test]
    fn circle_on_nearest_bound_is_included() {
        // Nejbližší roh (800, 900) od středu (500, 500): přesně 500.
        let strokes = pattern(
            rect(0.0, 0.0, 1000.0, 1000.0),
            rect(800.0, 900.0, 100.0, 100.0),
        );
        assert_eq!(radii(&strokes).first(), Some(&500.0));
    }

    #[test]
    fn huge_rects_are_invalid() {
        let o = rect(0.0, 0.0, 1000.0, 300.0);
        assert!(pattern(o, rect(0.0, 0.0, 1e300, 100.0)).is_empty());
        assert!(pattern(rect(0.0, 0.0, 1000.0, 1e300), o).is_empty());
        assert!(pattern(o, rect(1e300, 0.0, 100.0, 100.0)).is_empty());
    }

    #[test]
    fn diagonals_are_outline_corners() {
        let o = rect(0.0, 0.0, 1000.0, 300.0);
        let strokes = pattern(o, o);
        assert!(strokes.contains(&Stroke::Diagonal {
            from: (0.0, 0.0),
            to: (1000.0, 300.0)
        }));
        assert!(strokes.contains(&Stroke::Diagonal {
            from: (1000.0, 0.0),
            to: (0.0, 300.0)
        }));
    }

    #[test]
    fn diagonal_outside_area_is_skipped() {
        let strokes = pattern(
            rect(0.0, 0.0, 1000.0, 300.0),
            rect(5000.0, 5000.0, 100.0, 100.0),
        );
        assert!(!strokes.iter().any(|s| matches!(s, Stroke::Diagonal { .. })));
    }

    #[test]
    fn circles_crossing_area_only() {
        let strokes = pattern(rect(0.0, 0.0, 1000.0, 300.0), rect(0.0, 0.0, 100.0, 100.0));
        let circles: Vec<&Stroke> = strokes
            .iter()
            .filter(|s| matches!(s, Stroke::Circle { .. }))
            .collect();
        assert_eq!(
            circles,
            vec![&Stroke::Circle {
                center: (500.0, 150.0),
                radius: 500.0
            }]
        );
    }

    #[test]
    fn degenerate_input_gives_empty_pattern() {
        let o = rect(0.0, 0.0, 1000.0, 300.0);
        assert!(pattern(o, rect(0.0, 0.0, 0.0, 100.0)).is_empty());
        assert!(pattern(o, rect(0.0, 0.0, f64::NAN, 100.0)).is_empty());
        assert!(pattern(rect(0.0, 0.0, -1.0, 300.0), o).is_empty());
    }
}
