//! Rámečky monitorů (story #29, spec `2026-12-18-ramecky-a-polohy-v-mm-design.md`):
//! uložené u monitoru v orientaci panelu, pro sestavu převedené podle otočení.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::adjacency::Side;
use crate::display::{DisplayIdentity, Rotation};
use crate::setup::{Setup, SetupMember};

/// Rámečky v mm po stranách; `None` = nezadaný.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SideBezels {
    pub left: Option<f64>,
    pub right: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
}

impl SideBezels {
    /// Z orientace panelu (`R0`) do zobrazené orientace displeje otočeného o `rotation`
    /// (po směru hodinových ručiček).
    pub fn standing(self, rotation: Rotation) -> SideBezels {
        match rotation {
            Rotation::R0 => self,
            Rotation::R90 => SideBezels {
                top: self.left,
                right: self.top,
                bottom: self.right,
                left: self.bottom,
            },
            Rotation::R180 => SideBezels {
                left: self.right,
                right: self.left,
                top: self.bottom,
                bottom: self.top,
            },
            Rotation::R270 => SideBezels {
                left: self.top,
                bottom: self.left,
                right: self.bottom,
                top: self.right,
            },
        }
    }

    /// Opačný převod k [`SideBezels::standing`]: ze zobrazené orientace do orientace panelu.
    pub fn panel(self, rotation: Rotation) -> SideBezels {
        let inverse = match rotation {
            Rotation::R0 => Rotation::R0,
            Rotation::R90 => Rotation::R270,
            Rotation::R180 => Rotation::R180,
            Rotation::R270 => Rotation::R90,
        };
        self.standing(inverse)
    }

    /// Rámeček na straně `side`.
    pub fn side(&self, side: Side) -> Option<f64> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
            Side::Top => self.top,
            Side::Bottom => self.bottom,
        }
    }

    /// Rámečky s hodnotou `mm` na straně `side`.
    pub fn with_side(mut self, side: Side, mm: Option<f64>) -> SideBezels {
        match side {
            Side::Left => self.left = mm,
            Side::Right => self.right = mm,
            Side::Top => self.top = mm,
            Side::Bottom => self.bottom = mm,
        }
        self
    }

    /// Žádná strana není zadaná.
    pub fn is_empty(&self) -> bool {
        *self == SideBezels::default()
    }
}

/// Rámečky monitoru uložené v `state.json` (v orientaci panelu).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredMonitor {
    pub identity: DisplayIdentity,
    pub bezels: SideBezels,
}

/// Rámečky členů sestavy v zobrazené orientaci.
pub type MemberBezels = BTreeMap<SetupMember, SideBezels>;

/// Rámečky všech členů sestavy: první identita skupiny, která má záznam, převedená podle
/// svého otočení; člen bez záznamu má nezadané rámečky.
pub fn member_bezels(monitors: &[StoredMonitor], setup: &Setup) -> MemberBezels {
    setup
        .displays
        .iter()
        .map(|d| (d.member.clone(), standing_of(monitors, &d.member)))
        .collect()
}

/// Rámečky člena v zobrazené orientaci (první identita skupiny, která má záznam).
fn standing_of(monitors: &[StoredMonitor], member: &SetupMember) -> SideBezels {
    member
        .identities
        .iter()
        .find_map(|m| {
            monitors
                .iter()
                .find(|s| s.identity == m.identity)
                .map(|s| s.bezels.standing(m.rotation))
        })
        .unwrap_or_default()
}

/// Změní jednu stranu rámečků člena (zobrazená orientace) a ostatní zachová; zápis tak
/// nepřepíše stranu, kterou okno mezitím uložilo jinou změnou.
pub fn set_member_bezel(
    monitors: &mut Vec<StoredMonitor>,
    member: &SetupMember,
    side: Side,
    mm: Option<f64>,
) {
    let bezels = standing_of(monitors, member).with_side(side, mm);
    set_member_bezels(monitors, member, bezels);
}

/// Zapíše rámečky zadané v zobrazené orientaci všem identitám člena (zrcadlená skupina);
/// monitor bez zadané strany ze seznamu odstraní.
pub fn set_member_bezels(
    monitors: &mut Vec<StoredMonitor>,
    member: &SetupMember,
    standing: SideBezels,
) {
    for m in &member.identities {
        monitors.retain(|s| s.identity != m.identity);
        let bezels = standing.panel(m.rotation);
        if !bezels.is_empty() {
            monitors.push(StoredMonitor {
                identity: m.identity.clone(),
                bezels,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adjacency::Side;
    use crate::display::Rotation;
    use crate::fixtures::*;
    use crate::setup::Setup;
    use crate::store::State;

    const ALL: [Rotation; 4] = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];

    fn sample() -> SideBezels {
        SideBezels {
            left: Some(1.0),
            right: Some(2.0),
            top: Some(3.0),
            bottom: Some(4.0),
        }
    }

    #[test]
    fn r0_keeps_sides() {
        assert_eq!(sample().standing(Rotation::R0), sample());
    }

    #[test]
    fn r90_moves_left_to_top() {
        assert_eq!(
            sample().standing(Rotation::R90),
            SideBezels {
                top: Some(1.0),
                right: Some(3.0),
                bottom: Some(2.0),
                left: Some(4.0),
            }
        );
    }

    #[test]
    fn bezels_round_trip_through_rotation() {
        for r in ALL {
            assert_eq!(sample().standing(r).panel(r), sample(), "{r:?}");
        }
    }

    #[test]
    fn member_without_record_has_no_bezels() {
        let setup = verified_setup();
        let bezels = member_bezels(&[], &setup);
        assert_eq!(bezels.len(), setup.displays.len());
        assert!(bezels.values().all(SideBezels::is_empty));
    }

    #[test]
    fn set_then_read_in_other_rotation() {
        let mut rotated = dell(2, DELL_L, 0.0, 0.0);
        rotated.rotation = Rotation::R90;
        let portrait = Setup::from_displays(&[rotated]);
        let mut monitors = Vec::new();
        let standing = sample();
        set_member_bezels(&mut monitors, &portrait.displays[0].member, standing);
        // V sestavě na výšku se čte zpět, jak bylo zadáno.
        let read = member_bezels(&monitors, &portrait);
        assert_eq!(read[&portrait.displays[0].member], standing);
        // Na šířku vyjdou strany panelu.
        let landscape = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
        let read = member_bezels(&monitors, &landscape);
        assert_eq!(
            read[&landscape.displays[0].member],
            standing.panel(Rotation::R90)
        );
    }

    #[test]
    fn mirrored_group_writes_all_identities() {
        let mut copy = dell(3, DELL_R, 0.0, 0.0);
        copy.mirror_of = Some(2);
        let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0), copy]);
        assert_eq!(setup.displays.len(), 1);
        let mut monitors = Vec::new();
        set_member_bezels(&mut monitors, &setup.displays[0].member, sample());
        let ids: Vec<_> = monitors.iter().map(|m| m.identity.clone()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&DELL_L) && ids.contains(&DELL_R));
    }

    #[test]
    fn clearing_all_sides_removes_monitor() {
        let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
        let member = &setup.displays[0].member;
        let mut monitors = Vec::new();
        set_member_bezels(&mut monitors, member, sample());
        set_member_bezels(&mut monitors, member, SideBezels::default());
        assert!(monitors.is_empty());
    }

    #[test]
    fn rewriting_replaces_record() {
        let setup = Setup::from_displays(&[dell(2, DELL_L, 0.0, 0.0)]);
        let member = &setup.displays[0].member;
        let mut monitors = Vec::new();
        set_member_bezels(&mut monitors, member, sample());
        let only_left = SideBezels {
            left: Some(9.0),
            ..SideBezels::default()
        };
        set_member_bezels(&mut monitors, member, only_left);
        assert_eq!(monitors.len(), 1);
        assert_eq!(monitors[0].bezels, only_left);
    }

    #[test]
    fn with_side_replaces_one_side() {
        assert_eq!(
            sample().with_side(Side::Top, None),
            SideBezels {
                top: None,
                ..sample()
            }
        );
    }

    #[test]
    fn setting_one_side_keeps_others() {
        // Dvě rychlé změny po sobě: druhá nesmí smazat první.
        let mut rotated = dell(2, DELL_L, 0.0, 0.0);
        rotated.rotation = Rotation::R90;
        let setup = Setup::from_displays(&[rotated]);
        let member = &setup.displays[0].member;
        let mut monitors = Vec::new();
        set_member_bezel(&mut monitors, member, Side::Left, Some(5.0));
        set_member_bezel(&mut monitors, member, Side::Right, Some(6.0));
        let read = member_bezels(&monitors, &setup);
        assert_eq!(read[member].left, Some(5.0));
        assert_eq!(read[member].right, Some(6.0));
        set_member_bezel(&mut monitors, member, Side::Left, None);
        set_member_bezel(&mut monitors, member, Side::Right, None);
        assert!(monitors.is_empty());
    }

    #[test]
    fn state_without_monitors_loads_and_omits_field() {
        let state: State = serde_json::from_str(r#"{"version":1,"setups":[]}"#).unwrap();
        assert!(state.monitors.is_empty());
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("monitors"), "{json}");
    }
}
