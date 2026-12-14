//! Sestava: displeje, které jsou právě připojené, a její identita.
//!
//! Identita sestavy pozná tutéž kombinaci monitorů znovu, aby šlo použít uložená pozadí.
//! Nezávisí na `system_id` ani na absolutním `frame`: obojí se mění po odpojení monitoru
//! nebo když se hlavním displejem stane jiný (počátek souřadnic je vždy na hlavním).
//! Zrcadlené displeje se berou jako jeden displej, ten, který nic nezrcadlí.

use serde::{Deserialize, Serialize};

use crate::display::{Display, DisplayIdentity, Rotation};

/// Identita jednoho displeje včetně jeho otočení (otočený monitor je jiná sestava).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MemberIdentity {
    pub identity: DisplayIdentity,
    pub rotation: Rotation,
}

/// Člen sestavy: jeden displej, nebo zrcadlená skupina brána jako jeden displej.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SetupMember {
    /// Identity a otočení všech displejů skupiny, seřazené (jeden displej = jedna položka).
    pub identities: Vec<MemberIdentity>,
    /// Pořadí mezi členy se shodnými `identities` podle polohy, jinak 0.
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
    /// Sestaví sestavu z výpisu displejů. Každý displej skončí v právě jednom členovi:
    /// zrcadlený displej, jehož cíl ve výpisu chybí, je samostatný; řetěz zrcadlení patří
    /// displeji na jeho konci; cyklus (např. zachycený uprostřed přepínání směru) patří
    /// displeji s nejmenší identitou v cyklu.
    pub fn from_displays(displays: &[Display]) -> Setup {
        let roots: Vec<u32> = displays.iter().map(|d| mirror_root(displays, d)).collect();

        let mut members: Vec<SetupDisplay> = displays
            .iter()
            .zip(&roots)
            .filter(|(d, root)| d.system_id == **root)
            .map(|(primary, _)| {
                let mut identities: Vec<MemberIdentity> = displays
                    .iter()
                    .zip(&roots)
                    .filter(|(_, root)| **root == primary.system_id)
                    .map(|(d, _)| MemberIdentity {
                        identity: d.identity.clone(),
                        rotation: d.rotation,
                    })
                    .collect();
                identities.sort();
                SetupDisplay {
                    member: SetupMember {
                        identities,
                        ordinal: 0,
                    },
                    display: primary.clone(),
                }
            })
            .collect();

        members.sort_by(|a, b| a.member.identities.cmp(&b.member.identities));
        for group in members.chunk_by_mut(|a, b| a.member.identities == b.member.identities) {
            number_by_position(group);
        }
        members.sort_by(|a, b| a.member.cmp(&b.member));
        Setup { displays: members }
    }

    /// Identita sestavy.
    pub fn id(&self) -> SetupId {
        SetupId(self.displays.iter().map(|d| d.member.clone()).collect())
    }
}

/// `system_id` displeje, za který člen vystupuje: konec řetězu `mirror_of` (jen přes
/// displeje ve výpisu); v cyklu displej s nejmenší identitou (a `system_id`) v cyklu.
fn mirror_root(displays: &[Display], start: &Display) -> u32 {
    let by_id = |id: u32| displays.iter().find(|d| d.system_id == id);
    let mut path: Vec<&Display> = vec![start];
    let mut current = start;
    while let Some(next) = current.mirror_of.and_then(by_id) {
        if let Some(pos) = path.iter().position(|d| d.system_id == next.system_id) {
            return path[pos..]
                .iter()
                .min_by(|a, b| (&a.identity, a.system_id).cmp(&(&b.identity, b.system_id)))
                .map_or(next.system_id, |d| d.system_id);
        }
        path.push(next);
        current = next;
    }
    current.system_id
}

/// Očísluje stejné monitory podle polohy. Řadí se podél osy, ve které jsou od sebe
/// nejdál (vedle sebe zleva doprava, nad sebou shora dolů), aby drobný posun na druhé ose
/// pořadí neprohodil; relativní pořadí nemění ani posun počátku souřadnic.
fn number_by_position(group: &mut [SetupDisplay]) {
    let center = |d: &SetupDisplay| {
        let f = &d.display.frame;
        (f.x + f.width / 2.0, f.y + f.height / 2.0)
    };
    let spread = |axis: fn((f64, f64)) -> f64| {
        let values = group.iter().map(|d| axis(center(d)));
        let max = values.clone().fold(f64::MIN, f64::max);
        let min = values.fold(f64::MAX, f64::min);
        max - min
    };
    let horizontal = spread(|c| c.0) >= spread(|c| c.1);
    group.sort_by(|a, b| {
        let (ca, cb) = (center(a), center(b));
        if horizontal {
            ca.0.total_cmp(&cb.0).then(ca.1.total_cmp(&cb.1))
        } else {
            ca.1.total_cmp(&cb.1).then(ca.0.total_cmp(&cb.0))
        }
    });
    for (ordinal, d) in (0_u32..).zip(group.iter_mut()) {
        d.member.ordinal = ordinal;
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
            native_pixels: None,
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
        assert_eq!(
            s.displays[0].member.identities,
            vec![mi(DELL_L), mi(DELL_R)]
        );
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
        assert_eq!(s.displays[0].display.system_id, 2);
        assert_eq!(s.displays[0].member.identities, vec![mi(DELL_L)]);
    }

    fn mi(identity: DisplayIdentity) -> MemberIdentity {
        MemberIdentity {
            identity,
            rotation: Rotation::R0,
        }
    }

    fn mirrored(system_id: u32, identity: DisplayIdentity, mirror_of: Option<u32>) -> Display {
        disp(
            system_id,
            identity,
            0.0,
            0.0,
            1920.0,
            1080.0,
            Rotation::R0,
            mirror_of,
        )
    }

    #[test]
    fn mirror_group_of_three_counts_as_one_display() {
        let s = Setup::from_displays(&[
            mirrored(1, BUILTIN, Some(3)),
            mirrored(2, DELL_L, Some(3)),
            mirrored(3, DELL_R, None),
        ]);
        assert_eq!(s.displays.len(), 1);
        assert_eq!(
            s.displays[0].member.identities,
            vec![mi(BUILTIN), mi(DELL_L), mi(DELL_R)]
        );
    }

    #[test]
    fn mirror_cycle_keeps_both_displays_as_one_group() {
        let s = Setup::from_displays(&[mirrored(2, DELL_L, Some(3)), mirrored(3, DELL_R, Some(2))]);
        assert_eq!(s.displays.len(), 1);
        assert_eq!(
            s.displays[0].member.identities,
            vec![mi(DELL_L), mi(DELL_R)]
        );
    }

    #[test]
    fn mirror_chain_keeps_every_display() {
        let s = Setup::from_displays(&[
            mirrored(1, BUILTIN, Some(2)),
            mirrored(2, DELL_L, Some(3)),
            mirrored(3, DELL_R, None),
        ]);
        assert_eq!(s.displays.len(), 1);
        assert_eq!(s.displays[0].display.system_id, 3);
        assert_eq!(
            s.displays[0].member.identities,
            vec![mi(BUILTIN), mi(DELL_L), mi(DELL_R)]
        );
    }

    #[test]
    fn self_mirror_keeps_display() {
        let s = Setup::from_displays(&[mirrored(2, DELL_L, Some(2))]);
        assert_eq!(s.displays.len(), 1);
        assert_eq!(s.displays[0].member.identities, vec![mi(DELL_L)]);
    }

    #[test]
    fn rotation_of_mirroring_display_is_part_of_id() {
        let mut rotated = mirrored(2, DELL_L, Some(3));
        rotated.rotation = Rotation::R90;
        let a = Setup::from_displays(&[mirrored(2, DELL_L, Some(3)), mirrored(3, DELL_R, None)]);
        let b = Setup::from_displays(&[rotated.clone(), mirrored(3, DELL_R, None)]);
        assert_ne!(a.id(), b.id());
        // Obrácený směr zrcadlení se stejným otočením každého displeje = stejná identita.
        let mut rotated_primary = mirrored(2, DELL_L, None);
        rotated_primary.rotation = Rotation::R90;
        let c = Setup::from_displays(&[rotated_primary, mirrored(3, DELL_R, Some(2))]);
        assert_eq!(b.id(), c.id());
    }

    #[test]
    fn stacked_twins_keep_ordinal_after_small_horizontal_nudge() {
        let top_right_of_bottom = Setup::from_displays(&[
            disp(
                5,
                NO_SERIAL,
                5.0,
                -1080.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
            disp(6, NO_SERIAL, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
        ]);
        let top_left_of_bottom = Setup::from_displays(&[
            disp(
                5,
                NO_SERIAL,
                -5.0,
                -1080.0,
                1920.0,
                1080.0,
                Rotation::R0,
                None,
            ),
            disp(6, NO_SERIAL, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
        ]);
        for s in [top_right_of_bottom, top_left_of_bottom] {
            let first = s.displays.iter().find(|d| d.member.ordinal == 0).unwrap();
            assert_eq!(first.display.system_id, 5, "horní monitor má pořadí 0");
        }
    }

    #[test]
    fn twins_with_different_rotations_both_get_ordinal_zero() {
        let s = Setup::from_displays(&[
            disp(5, NO_SERIAL, 0.0, 0.0, 1920.0, 1080.0, Rotation::R0, None),
            disp(
                6,
                NO_SERIAL,
                1920.0,
                0.0,
                1080.0,
                1920.0,
                Rotation::R90,
                None,
            ),
        ]);
        assert!(s.displays.iter().all(|d| d.member.ordinal == 0));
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
