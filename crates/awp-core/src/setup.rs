//! Sestava: displeje, které jsou právě připojené, a její identita.
//!
//! Identita sestavy pozná tutéž kombinaci monitorů znovu, aby šlo použít uložená pozadí.
//! Nezávisí na `system_id` ani na absolutním `frame`: obojí se mění po odpojení monitoru
//! nebo když se hlavním displejem stane jiný (počátek souřadnic je vždy na hlavním).
//! Zrcadlené displeje se berou jako jeden displej, ten, který nic nezrcadlí.

use serde::{Deserialize, Serialize};

use crate::display::{Display, DisplayIdentity, Rotation};

/// Člen sestavy: jeden displej, nebo zrcadlená skupina brána jako jeden displej.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SetupMember {
    /// Identity všech displejů skupiny, seřazené (jeden displej = jedna položka).
    pub identities: Vec<DisplayIdentity>,
    /// Otočení displeje, který nic nezrcadlí.
    pub rotation: Rotation,
    /// Pořadí mezi členy se shodnými `identities` a `rotation` podle polohy
    /// (zleva doprava, pak shora dolů), jinak 0.
    pub ordinal: u32,
}

/// Identita sestavy: seřazení členové. Stejné monitory = stejná identita.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SetupId(pub Vec<SetupMember>);

/// Displej sestavy (ten ze zrcadlené skupiny, který nic nezrcadlí) a jeho člen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupDisplay {
    pub member: SetupMember,
    pub display: Display,
}

/// Sestava aktuálních displejů.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    /// Seřazené podle `member`.
    pub displays: Vec<SetupDisplay>,
}

impl Setup {
    /// Sestaví sestavu z výpisu displejů. Zrcadlený displej, jehož cíl ve výpisu chybí, se
    /// bere jako samostatný, aby ze sestavy nezmizel.
    pub fn from_displays(displays: &[Display]) -> Setup {
        let is_listed = |id: u32| displays.iter().any(|d| d.system_id == id);
        let primary_of = |d: &Display| d.mirror_of.filter(|&target| is_listed(target));

        let mut members: Vec<SetupDisplay> = displays
            .iter()
            .filter(|d| primary_of(d).is_none())
            .map(|primary| {
                let mut identities: Vec<DisplayIdentity> = displays
                    .iter()
                    .filter(|d| {
                        d.system_id == primary.system_id || primary_of(d) == Some(primary.system_id)
                    })
                    .map(|d| d.identity.clone())
                    .collect();
                identities.sort();
                SetupDisplay {
                    member: SetupMember {
                        identities,
                        rotation: primary.rotation,
                        ordinal: 0,
                    },
                    display: primary.clone(),
                }
            })
            .collect();

        // Stejné monitory očíslovat podle polohy; relativní pořadí posun počátku nemění.
        members.sort_by(|a, b| {
            (&a.member.identities, a.member.rotation)
                .cmp(&(&b.member.identities, b.member.rotation))
                .then(a.display.frame.x.total_cmp(&b.display.frame.x))
                .then(a.display.frame.y.total_cmp(&b.display.frame.y))
        });
        for i in 1..members.len() {
            let (before, rest) = members.split_at_mut(i);
            let prev = &before[i - 1].member;
            let cur = &mut rest[0].member;
            if prev.identities == cur.identities && prev.rotation == cur.rotation {
                cur.ordinal = prev.ordinal + 1;
            }
        }
        Setup { displays: members }
    }

    /// Identita sestavy.
    pub fn id(&self) -> SetupId {
        SetupId(self.displays.iter().map(|d| d.member.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{Display, DisplayIdentity, PixelSize, PointRect, Rotation};

    const BUILTIN: DisplayIdentity = DisplayIdentity {
        vendor: 1552,
        model: 41052,
        serial: 4_251_086_178,
    };
    const DELL_L: DisplayIdentity = DisplayIdentity {
        vendor: 4268,
        model: 41180,
        serial: 809_846_082,
    };
    const DELL_R: DisplayIdentity = DisplayIdentity {
        vendor: 4268,
        model: 53466,
        serial: 808_465_996,
    };
    const NO_SERIAL: DisplayIdentity = DisplayIdentity {
        vendor: 4268,
        model: 41180,
        serial: 0,
    };

    #[allow(clippy::too_many_arguments)]
    fn disp(
        system_id: u32,
        identity: DisplayIdentity,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        rotation: Rotation,
        mirror_of: Option<u32>,
    ) -> Display {
        Display {
            system_id,
            identity,
            name: format!("Displej {system_id}"),
            builtin: false,
            pixel_size: PixelSize {
                width: 1920,
                height: 1080,
            },
            frame: PointRect {
                x,
                y,
                width: w,
                height: h,
            },
            rotation,
            physical_mm: None,
            mirror_of,
        }
    }

    /// Notebook otevřený, oba Delly nad ním (počátek na notebooku).
    fn three(builtin_id: u32, left_id: u32, right_id: u32, dx: f64, dy: f64) -> Vec<Display> {
        vec![
            disp(
                builtin_id,
                BUILTIN,
                dx,
                dy,
                1512.0,
                982.0,
                Rotation::R0,
                None,
            ),
            disp(
                left_id,
                DELL_L,
                dx,
                dy - 1080.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
            disp(
                right_id,
                DELL_R,
                dx + 1920.0,
                dy - 1080.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
        ]
    }

    #[test]
    fn same_monitors_in_other_order_and_ids_give_same_id() {
        let a = Setup::from_displays(&three(1, 2, 3, 0.0, 0.0));
        let mut shifted = three(3, 1, 2, -1920.0, 1080.0);
        shifted.reverse();
        let b = Setup::from_displays(&shifted);
        assert_eq!(a.id(), b.id());
    }

    #[test]
    fn rotation_changes_id() {
        let a = Setup::from_displays(&three(1, 2, 3, 0.0, 0.0));
        let mut rotated = three(1, 2, 3, 0.0, 0.0);
        rotated[2].rotation = Rotation::R90;
        let b = Setup::from_displays(&rotated);
        assert_ne!(a.id(), b.id());
    }

    #[test]
    fn mirror_group_counts_as_one_display() {
        let s = Setup::from_displays(&[
            disp(2, DELL_L, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, Some(3)),
            disp(3, DELL_R, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
        ]);
        assert_eq!(s.displays.len(), 1);
        assert_eq!(s.displays[0].display.system_id, 3);
        assert_eq!(s.displays[0].member.identities, vec![DELL_L, DELL_R]);
    }

    #[test]
    fn mirror_direction_does_not_change_id() {
        let a = Setup::from_displays(&[
            disp(2, DELL_L, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, Some(3)),
            disp(3, DELL_R, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
        ]);
        let b = Setup::from_displays(&[
            disp(2, DELL_L, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
            disp(3, DELL_R, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, Some(2)),
        ]);
        assert_eq!(a.id(), b.id());
    }

    #[test]
    fn mirror_target_missing_keeps_display() {
        let s = Setup::from_displays(&[disp(
            2,
            DELL_L,
            0.0,
            0.0,
            1920.0,
            1080.0,
            Rotation::R0,
            Some(99),
        )]);
        assert_eq!(s.displays.len(), 1);
    }

    fn twins(left_id: u32, right_id: u32, dx: f64) -> Vec<Display> {
        vec![
            disp(
                left_id,
                NO_SERIAL,
                dx,
                0.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
            disp(
                right_id,
                NO_SERIAL,
                dx + 1920.0,
                0.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
        ]
    }

    #[test]
    fn identical_monitors_without_serial_are_told_apart_by_position() {
        let s = Setup::from_displays(&twins(5, 6, 0.0));
        let mut ordinals: Vec<u32> = s.displays.iter().map(|d| d.member.ordinal).collect();
        ordinals.sort_unstable();
        assert_eq!(ordinals, vec![0, 1]);
        let first = s.displays.iter().find(|d| d.member.ordinal == 0).unwrap();
        assert_eq!(first.display.frame.x, 0.0);
    }

    #[test]
    fn identical_monitors_keep_ordinal_after_origin_shift() {
        let a = Setup::from_displays(&twins(5, 6, 0.0));
        let b = Setup::from_displays(&twins(6, 5, -1920.0));
        assert_eq!(a.id(), b.id());
        let first = b.displays.iter().find(|d| d.member.ordinal == 0).unwrap();
        assert_eq!(first.display.frame.x, -1920.0);
    }

    #[test]
    fn closed_lid_is_a_different_setup() {
        let open = Setup::from_displays(&three(1, 2, 3, 0.0, 0.0));
        let closed = Setup::from_displays(&three(1, 2, 3, 0.0, 0.0)[1..]);
        assert_ne!(open.id(), closed.id());
    }

    #[test]
    fn empty_displays_give_empty_setup() {
        let s = Setup::from_displays(&[]);
        assert!(s.displays.is_empty());
        assert_eq!(s.id(), SetupId(vec![]));
    }

    #[test]
    fn setup_id_roundtrips_through_json() {
        let id = Setup::from_displays(&three(1, 2, 3, 0.0, 0.0)).id();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<SetupId>(&json).unwrap(), id);
    }
}
