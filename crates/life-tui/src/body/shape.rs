use super::Place;
use crate::theme::{Palette, Rgb};

type Table = &'static [(f32, f32)];

const HEAD: Table = &[
    (0.00, 0.00),
    (0.015, 0.12),
    (0.06, 0.225),
    (0.15, 0.31),
    (0.30, 0.365),
    (0.46, 0.37),
    (0.60, 0.35),
    (0.74, 0.30),
    (0.86, 0.225),
    (0.95, 0.14),
    (1.00, 0.00),
];
const OUTER: Table = &[
    (0.80, 0.18),
    (0.92, 0.215),
    (1.08, 0.222),
    (1.17, 0.26),
    (1.26, 0.38),
    (1.34, 0.57),
    (1.42, 0.77),
    (1.51, 0.91),
    (1.63, 1.00),
    (1.82, 1.055),
    (2.15, 1.10),
    (2.50, 1.16),
    (2.85, 1.225),
    (3.10, 1.295),
    (3.35, 1.345),
    (3.60, 1.36),
    (3.82, 1.36),
    (3.98, 1.405),
    (4.16, 1.42),
    (4.34, 1.395),
    (4.47, 1.335),
    (4.54, 1.25),
];
const ARM_INNER: Table = &[
    (2.02, 0.72),
    (2.15, 0.755),
    (2.50, 0.84),
    (2.85, 0.915),
    (3.10, 0.96),
    (3.40, 1.03),
    (3.70, 1.11),
    (3.86, 1.14),
    (4.00, 1.10),
    (4.14, 1.10),
    (4.24, 1.15),
    (4.40, 1.17),
    (4.56, 1.22),
];
const TORSO: Table = &[
    (1.90, 0.76),
    (2.05, 0.735),
    (2.30, 0.685),
    (2.60, 0.615),
    (2.85, 0.585),
    (3.05, 0.595),
    (3.30, 0.65),
    (3.55, 0.695),
    (3.80, 0.715),
    (4.10, 0.71),
    (4.50, 0.665),
    (4.90, 0.60),
    (5.25, 0.535),
    (5.50, 0.505),
    (5.75, 0.515),
    (6.00, 0.53),
    (6.25, 0.51),
    (6.60, 0.44),
    (6.95, 0.385),
    (7.12, 0.385),
    (7.25, 0.43),
    (7.38, 0.50),
    (7.46, 0.53),
    (7.50, 0.50),
];
const LEG_INNER: Table = &[
    (3.86, 0.0),
    (3.92, 0.025),
    (4.10, 0.04),
    (4.50, 0.065),
    (4.90, 0.11),
    (5.25, 0.16),
    (5.50, 0.18),
    (5.75, 0.175),
    (6.00, 0.17),
    (6.25, 0.185),
    (6.60, 0.215),
    (6.95, 0.23),
    (7.12, 0.225),
    (7.25, 0.205),
    (7.40, 0.195),
    (7.50, 0.21),
];

const ARMS_FROM: f32 = 2.02;
const LEGS_FROM: f32 = 3.86;
const SHOULDER: f32 = 0.70;
const BESIDE_SHOULDER: f32 = 0.72;
const TORSO_AT_THE_ARMPIT: f32 = 0.735;
const SLEEVE_ENDS: f32 = 2.52;
const TROUSERS_FROM: f32 = 3.42;
const HANDS_END: f32 = 4.47;
const SHOES_FROM: f32 = 7.05;
const CHIN: (f32, f32) = (0.95, 1.32);
const FINE_HAIR_FROM_SCALE: f32 = 6.0;
const TAPE_HALF_HEIGHT: f32 = 0.085;

pub const WIDEST: f32 = 1.42;
pub const HEADS: f32 = 7.5;
pub const HEADS_WITH_ROOM: f32 = 7.58;

struct Curve {
    table: Table,
    slopes: Vec<f32>,
}

impl Curve {
    fn through(table: Table) -> Self {
        let steps: Vec<f32> = table.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
        let rises: Vec<f32> =
            table.windows(2).zip(&steps).map(|(pair, step)| (pair[1].1 - pair[0].1) / step).collect();
        let last = rises.len() - 1;
        let slope = |at: usize| {
            if at == 0 || at > last {
                return rises[at.min(last)];
            }
            let (before, after) = (rises[at - 1], rises[at]);
            if before * after <= 0.0 {
                return 0.0;
            }
            let (left, right) = (2.0 * steps[at] + steps[at - 1], steps[at] + 2.0 * steps[at - 1]);
            (left + right) / (left / before + right / after)
        };
        Self { table, slopes: (0..table.len()).map(slope).collect() }
    }

    fn at(&self, y: f32) -> Option<f32> {
        let after = self.table.iter().position(|(known, _)| *known >= y)?.max(1);
        let ((from, low), (to, high)) = (self.table[after - 1], self.table[after]);
        if y < from {
            return None;
        }
        let step = to - from;
        let part = (y - from) / step;
        let (square, cube) = (part * part, part * part * part);
        Some(
            (2.0 * cube - 3.0 * square + 1.0) * low
                + (cube - 2.0 * square + part) * step * self.slopes[after - 1]
                + (3.0 * square - 2.0 * cube) * high
                + (cube - square) * step * self.slopes[after],
        )
    }
}

pub struct Outline {
    head: Curve,
    outer: Curve,
    arm: Curve,
    torso: Curve,
    leg: Curve,
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            head: Curve::through(HEAD),
            outer: Curve::through(OUTER),
            arm: Curve::through(ARM_INNER),
            torso: Curve::through(TORSO),
            leg: Curve::through(LEG_INNER),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    y: f32,
    head: Option<f32>,
    outer: f32,
    arm: Option<f32>,
    trunk: f32,
    leg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Head,
    Trunk,
    Arm,
}

impl Outline {
    pub fn slice(&self, y: f32) -> Slice {
        let outer = self.outer.at(y).unwrap_or(0.0);
        let trunk = if y < ARMS_FROM { outer } else { self.torso.at(y).unwrap_or(0.0) };
        Slice {
            y,
            head: self.head.at(y),
            outer,
            arm: self.arm.at(y),
            trunk,
            leg: if y < LEGS_FROM { 0.0 } else { self.leg.at(y).unwrap_or(0.0) },
        }
    }
}

impl Slice {
    pub fn with_even_hands(self, scale: f32) -> Self {
        let half_row = 1.0 / scale;
        let ends = (HANDS_END / half_row).floor() * half_row;
        let is_past = scale < FINE_HAIR_FROM_SCALE && self.y > ends;
        Self { arm: self.arm.filter(|_| !is_past), ..self }
    }

    fn part_at(&self, x: f32) -> Option<Part> {
        let beside = x.abs();
        match () {
            () if self.head.is_some_and(|head| beside < head) => Some(Part::Head),
            () if self.arm.is_some_and(|inner| beside > inner && beside < self.outer) => Some(Part::Arm),
            () if beside < self.trunk && (self.y < LEGS_FROM || beside > self.leg) => Some(Part::Trunk),
            () => None,
        }
    }

    pub fn trunk(&self) -> f32 {
        self.trunk
    }

    pub fn outer(&self) -> f32 {
        self.outer.max(self.trunk)
    }

    pub fn arm(&self) -> Option<(f32, f32)> {
        self.arm.map(|inner| (inner, self.outer)).filter(|(inner, outer)| inner < outer)
    }

    fn turned(&self, x: f32, part: Part) -> f32 {
        let (y, beside, side) = (self.y, x.abs(), x.signum());
        let across = |inner: f32, outer: f32| {
            side * (beside - (outer + inner) / 2.0) / ((outer - inner) / 2.0).max(0.01)
        };
        let turned = match (part, self.arm) {
            (Part::Head, _) => x / self.head.unwrap_or_default().max(0.01),
            (Part::Arm, Some(inner)) => across(inner, self.outer),
            _ if y < ARMS_FROM => {
                let upper = ((y - 1.40) / (ARMS_FROM - 1.40)).clamp(0.0, 1.0);
                let width = self.trunk / 0.7 * (1.0 - upper) + TORSO_AT_THE_ARMPIT * upper;
                let trunk = (x / width.max(0.01)).clamp(-1.0, 1.0);
                let shoulder =
                    ((y - 1.5) / 0.5).clamp(0.0, 1.0) * ((beside - SHOULDER) / 0.08).clamp(0.0, 1.0);
                let outward = across(BESIDE_SHOULDER, self.outer).clamp(-1.0, 1.0);
                trunk * (1.0 - shoulder) + outward * shoulder
            }
            _ => {
                let legs = ((y - 3.75) / 0.9).clamp(0.0, 1.0);
                x / self.trunk.max(0.01) * (1.0 - legs) + across(self.leg, self.trunk) * legs
            }
        };
        turned.clamp(-1.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cloth {
    shade: Rgb,
    light: Rgb,
}

impl Cloth {
    fn lit(self, light: f32) -> Rgb {
        self.shade.mix(self.light, light)
    }
}

pub struct Wardrobe {
    skin: Cloth,
    shirt: Cloth,
    trousers: Cloth,
    hair: Cloth,
}

impl Wardrobe {
    pub fn of(palette: Palette) -> Self {
        let Palette { base, text, accent, muted, .. } = palette;
        let cloth = |shade, light| Cloth { shade, light };
        if palette.is_dark() {
            return Self {
                skin: cloth(base.mix(accent, 0.24), text.mix(accent, 0.30).mix(base, 0.14)),
                shirt: cloth(base.mix(accent, 0.20), base.mix(accent, 0.76)),
                trousers: cloth(base.mix(accent, 0.20), base.mix(accent, 0.34).mix(text, 0.22)),
                hair: cloth(base.mix(accent, 0.12), base.mix(text, 0.42)),
            };
        }
        Self {
            skin: cloth(text.mix(accent, 0.35), base.mix(accent, 0.22)),
            shirt: cloth(text.mix(accent, 0.45), base.mix(accent, 0.48)),
            trousers: cloth(text.mix(accent, 0.12), muted.mix(accent, 0.42)),
            hair: cloth(text, text.mix(base, 0.30)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tape {
    pub place: Place,
    pub color: Rgb,
}

pub struct Dressed<'a> {
    pub wardrobe: &'a Wardrobe,
    pub scale: f32,
    pub tape: Option<Tape>,
    pub paper: Rgb,
}

impl Dressed<'_> {
    pub fn color_at(&self, slice: &Slice, x: f32) -> Option<Rgb> {
        let part = slice.part_at(x)?;
        let turned = slice.turned(x, part);
        let mut light = (0.90 * (1.0 - turned * turned).sqrt() - 0.42 * turned).clamp(0.0, 1.0);
        if part == Part::Trunk && slice.y > CHIN.0 && slice.y < CHIN.1 {
            light *= 0.72 + 0.28 * ((slice.y - 1.0) / 0.3).clamp(0.0, 1.0);
        }
        if let Some(tape) = self.tape.filter(|tape| self.is_under_the_tape(slice, x, part, tape.place)) {
            let shade = tape.color.mix(self.paper, 0.35);
            return Some(shade.mix(tape.color, 0.35 + 0.75 * light));
        }
        let Wardrobe { skin, shirt, trousers, hair } = self.wardrobe;
        Some(match part {
            Part::Head if self.is_hair(slice.y, x) => hair.lit(light),
            Part::Head => skin.lit(0.12 + 0.80 * light),
            _ if is_shirt(slice.y, x, part) => shirt.lit(0.10 + 0.85 * light),
            Part::Trunk if slice.y >= TROUSERS_FROM => {
                let deeper = if slice.y >= SHOES_FROM { 0.92 } else { 1.0 };
                trousers.lit((0.10 + 0.85 * light) * deeper)
            }
            _ => skin.lit(0.12 + 0.80 * light),
        })
    }

    fn is_hair(&self, y: f32, x: f32) -> bool {
        const TEMPLE: f32 = 0.27;
        if self.scale < FINE_HAIR_FROM_SCALE {
            return y < 0.36;
        }
        let beside = (x.abs() - TEMPLE).max(0.0) * 3.4;
        y < TEMPLE + 0.05 * (x * 9.0).cos() + beside
    }

    fn is_under_the_tape(&self, slice: &Slice, x: f32, part: Part, place: Place) -> bool {
        let Some(y) = place.height_on_body() else { return false };
        let is_small = self.scale < FINE_HAIR_FROM_SCALE;
        let (y, half_height, sag) = if is_small {
            let row = (y * self.scale / 2.0).floor();
            ((row * 2.0 + 1.0) / self.scale, 1.0 / self.scale, 0.0)
        } else {
            (y, TAPE_HALF_HEIGHT, if matches!(place, Place::Arm | Place::Thigh) { 0.05 } else { 0.10 })
        };
        if (slice.y - y).abs() > half_height + sag {
            return false;
        }
        let beside = x.abs();
        let (offset, half) = match (place, part) {
            (Place::Arm, Part::Arm) if x > 0.0 => {
                let inner = slice.arm.unwrap_or(slice.outer);
                (beside - (inner + slice.outer) / 2.0, (slice.outer - inner) / 2.0)
            }
            (Place::Thigh, Part::Trunk) if x < 0.0 => {
                (beside - (slice.leg + slice.trunk) / 2.0, (slice.trunk - slice.leg) / 2.0)
            }
            (Place::Arm | Place::Thigh, _) => return false,
            (_, Part::Trunk) => (x, slice.trunk),
            _ => return false,
        };
        let around = (1.0 - (offset / half.max(0.01)).powi(2)).max(0.0).sqrt();
        (slice.y - (y + sag * around - sag * 0.5)).abs() < half_height
    }
}

fn is_shirt(y: f32, x: f32, part: Part) -> bool {
    let neckline = 1.30 + 0.16 * (1.0 - (x / 0.36).powi(2)).max(0.0).sqrt();
    let is_sleeve = part == Part::Arm || x.abs() > 0.76;
    y > neckline && y < if is_sleeve { SLEEVE_ENDS } else { TROUSERS_FROM }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_goes_through_its_points_and_never_bulges_between_them() {
        for table in [HEAD, OUTER, ARM_INNER, TORSO, LEG_INNER] {
            let curve = Curve::through(table);
            for pair in table.windows(2) {
                let ((from, low), (to, high)) = (pair[0], pair[1]);
                assert!((curve.at(from).unwrap() - low).abs() < 1e-4);
                for step in 0..=20 {
                    let width = curve.at(from + (to - from) * step as f32 / 20.0).unwrap_or(high);
                    assert!(width >= low.min(high) - 1e-4 && width <= low.max(high) + 1e-4);
                }
            }
        }
    }

    #[test]
    fn a_body_has_one_head_two_arms_and_two_legs() {
        let outline = Outline::default();
        let parts = |y: f32| {
            let slice = outline.slice(y);
            let mut found = Vec::new();
            for step in -160..=160 {
                let part = slice.part_at(step as f32 / 100.0);
                if found.last() != Some(&part) {
                    found.push(part);
                }
            }
            found.into_iter().flatten().collect::<Vec<_>>()
        };
        assert_eq!(parts(0.4), [Part::Head]);
        assert_eq!(parts(2.85), [Part::Arm, Part::Trunk, Part::Arm]);
        assert_eq!(parts(5.5), [Part::Trunk, Part::Trunk]);
        assert!(parts(7.6).is_empty());
    }
}
