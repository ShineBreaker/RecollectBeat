//! Just Reflec gesture and approach templates (K110).

use super::lane_slot_from_x;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReflecRoute {
    Straight,
    Side,
    Border,
}

impl ReflecRoute {
    /// 0x10178850/0x100a2cc0 measure displacement from the start of this contact.
    pub fn from_swipe(dx: f32, dy: f32) -> Option<(Self, bool)> {
        let distance = (dx * dx + dy * dy).sqrt();
        if distance < 40.0 {
            return None;
        }
        // The x87 helper writes radians to f32 before converting with the game's
        // widened single-precision pi (0x10178911..25). This matters on the axes.
        let radians = (f64::from(dy).atan2(f64::from(dx)) as f32) + std::f32::consts::FRAC_PI_2;
        let angle = (f64::from(radians) * 180.0 / f64::from(std::f32::consts::PI)) as f32;
        let (folded, route) = if !(-90.0..=90.0).contains(&angle) {
            let folded = if angle > 90.0 {
                180.0 - angle
            } else {
                -180.0 - angle
            };
            if distance < 50.0 || folded.abs() > 45.0 {
                return None;
            }
            (folded, Self::Border)
        } else {
            (
                angle,
                if angle.abs() <= 30.0 {
                    Self::Straight
                } else {
                    Self::Side
                },
            )
        };
        Some((route, folded >= 0.0))
    }

    /// 0x100a3210 selects the table from the swipe. 0x100a3070 and
    /// 0x100a2f10 address the slots in the destination half's coordinate system.
    pub fn slots(self, target: i32, entry_x: i32, half: usize, right: bool) -> [Option<i32>; 2] {
        let lane = lane_slot_from_x(entry_x, half == 1) - 9;
        let top = (25..=27).contains(&target);
        let diff = if top {
            [-2, 0, 2][(target - 25) as usize] - [-2, -1, -1, 0, 1, 1, 2][lane as usize]
        } else {
            0
        };
        match self {
            Self::Straight => [None, None],
            Self::Border if top => {
                let offset = if right {
                    i32::from(diff > 0)
                } else {
                    -i32::from(diff < 0)
                };
                [Some((28 + lane + offset).clamp(28, 34)), None]
            }
            Self::Border => {
                let column = if right { 15 - target } else { target - 9 };
                let offset = [0, 1, 1, 2, 2, 3, 3]
                    .get(column as usize)
                    .copied()
                    .unwrap_or(0);
                let second = if right {
                    (22 - offset).clamp(17, 20)
                } else {
                    (6 - offset).clamp(1, 4)
                };
                [
                    Some((lane + if right { 29 } else { 27 }).clamp(28, 34)),
                    Some(second),
                ]
            }
            Self::Side if top => {
                let first = if right {
                    (18 + diff).clamp(17, 19)
                } else {
                    (2 - diff).clamp(1, 3)
                };
                [Some(first), None]
            }
            Self::Side => {
                let pair = |right| {
                    let column = if right { target - 9 } else { 15 - target };
                    let offset = [0, 0, 1, 1, 1, 2, 2]
                        .get(column as usize)
                        .copied()
                        .unwrap_or(0);
                    if right {
                        (19 - offset, 8 - offset)
                    } else {
                        (3 - offset, 24 - offset)
                    }
                };
                let (mut first, mut second) = pair(right);
                if half == 1 && matches!(second, 8 | 24) {
                    (first, second) = pair(!right);
                }
                [Some(first), Some(second)]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ReflecRoute::{self, Border, Side, Straight};

    #[test]
    fn swipes_use_contact_distance_and_the_folded_angle() {
        for (dx, dy, expected) in [
            (0., -39., None),
            (0., -40., Some((Straight, true))),
            (-23., -40., Some((Straight, false))),
            (-24., -40., Some((Side, false))),
            (40., 0., Some((Side, true))),
            (0., 49., None),
            (0., 50., Some((Border, true))),
            (-35., 36., Some((Border, false))),
            (36., 35., None),
        ] {
            assert_eq!(ReflecRoute::from_swipe(dx, dy), expected, "{dx}, {dy}");
        }
    }
}
