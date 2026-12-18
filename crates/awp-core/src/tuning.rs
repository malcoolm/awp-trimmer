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
}
