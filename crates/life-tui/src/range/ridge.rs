use crate::theme::Rgb;
use life_core::big_goal::{Form, Peak, edge_of_dome, edge_of_fuji};

const SAMPLES: f32 = 8.0;
const STONES: usize = 25;
const ROUGH_PEAK: f32 = 0.02;
const ROUGH_SLOPE: f32 = 0.012;
const SUMMIT: f32 = 0.985;
const STEEP_EDGE: f32 = 3.2;
const LEVEL_STEPS: usize = 300;
const GLOW: f32 = 1.0 / 6.0;

fn face_of(peak: Peak, u: f32, up: f32) -> usize {
    let down = (peak.height - up) / peak.height;
    let ridge = peak.edge_at(down);
    if u < ridge {
        let away = (ridge - u) / (peak.left * down).max(0.02);
        usize::from(away > 0.5 && down > 0.3)
    } else {
        let away = (u - ridge) / (peak.right * down).max(0.02);
        if away > 0.45 && away < 0.85 && down > 0.4 { 1 } else { 2 }
    }
}

pub fn chance(seed: usize, at: usize) -> f32 {
    let mut mixed = (seed as u64 ^ 0x9e37_79b9).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ at as u64 ^ (mixed >> 29)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    (mixed % 10_000) as f32 / 10_000.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paints {
    pub filled: [Rgb; 3],
    pub rock: [Rgb; 3],
    pub snow: Option<[Rgb; 3]>,
    pub glow: Option<Rgb>,
}

impl Paints {
    pub fn plain(colors: [Rgb; 3]) -> Self {
        Self { filled: colors, rock: colors, snow: None, glow: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub middle: f32,
    pub half: f32,
    pub top: f32,
    pub base: f32,
}

pub struct Ridge {
    form: Form,
    place: Place,
    paints: Paints,
    share: f32,
    lean: f32,
    flat: f32,
    rough: [f32; STONES],
    first: i32,
    heights: Vec<f32>,
}

impl Ridge {
    pub fn new(shape: &str, seed: usize, place: Place, paints: Paints, share: f32) -> Self {
        let form = Form::of(shape);
        let lean = form.summit();
        let rough = std::array::from_fn(|at| chance(seed, at) * 2.0 - 1.0);
        let ridge =
            Self { form, place, paints, share, lean, flat: 0.0, rough, first: 0, heights: Vec::new() };
        ridge.measured()
    }

    fn measured(mut self) -> Self {
        let Place { middle, half, .. } = self.place;
        self.first = ((middle - half) * SAMPLES).floor() as i32;
        let last = ((middle + half) * SAMPLES).ceil() as i32;
        self.heights = (self.first..last).map(|at| self.height((at as f32 + 0.5) / SAMPLES)).collect();
        self
    }

    pub fn with_a_level_top(self, half: f32) -> Self {
        let flat = if self.form == Form::Fuji { 0.0 } else { half / self.place.half };
        Self { flat, ..self }.measured()
    }

    pub fn place(&self) -> Place {
        self.place
    }

    pub fn summit(&self) -> f32 {
        self.place.middle + self.lean * self.place.half
    }

    fn rough_at(&self, u: f32) -> f32 {
        let at = ((u + 1.0) / 2.0 * (STONES - 1) as f32).clamp(0.0, (STONES - 1) as f32);
        let before = (at as usize).min(STONES - 2);
        self.rough[before] + (self.rough[before + 1] - self.rough[before]) * (at - before as f32)
    }

    pub fn height(&self, x: f32) -> f32 {
        let u = (x - self.place.middle) / self.place.half;
        if u.abs() > 1.0 {
            return -1.0;
        }
        let height = self.form.height_at(u);
        let roughness = if matches!(self.form, Form::Peaks(_)) { ROUGH_PEAK } else { ROUGH_SLOPE };
        let height = match height > 0.0 && height < SUMMIT {
            true => (height + self.rough_at(u) * roughness).min(0.99),
            false => height,
        };
        match self.flat > 0.0 {
            true => height.max(1.0 - ((u - self.lean).abs() - self.flat).max(0.0) * STEEP_EDGE),
            false => height,
        }
    }

    pub fn left_side_at(&self, height: f32) -> f32 {
        let Place { middle, half, .. } = self.place;
        if height >= SUMMIT {
            return self.summit();
        }
        let step = |at: usize| -1.0 + (self.lean + 1.0) * at as f32 / LEVEL_STEPS as f32;
        let found = (0..=LEVEL_STEPS).map(step).find(|u| self.height(middle + u * half) >= height);
        middle + found.unwrap_or(self.lean) * half
    }

    pub fn right_side_at(&self, height: f32) -> f32 {
        let Place { middle, half, .. } = self.place;
        let step = |at: usize| 1.0 - (1.0 - self.lean) * at as f32 / LEVEL_STEPS as f32;
        let found = (0..=LEVEL_STEPS).map(step).find(|u| self.height(middle + u * half) >= height);
        middle + found.unwrap_or(self.lean) * half
    }

    pub fn row_of(&self, height: f32) -> f32 {
        self.place.base - height * (self.place.base - self.place.top)
    }

    fn face(&self, u: f32, down: f32) -> usize {
        let split = |edge: f32, is_crack: bool| match (u < edge, is_crack) {
            (true, false) => 0,
            (false, false) => 2,
            _ => 1,
        };
        match self.form {
            Form::Fuji => {
                let turn = u.abs() / (0.12 + down * 0.6) * 1.5;
                let is_gully = (turn.fract() - 0.5).abs() < 0.14 * (down * 2.0 - 0.3).clamp(0.0, 1.0);
                split(edge_of_fuji(down), is_gully)
            }
            Form::Dome => {
                let edge = edge_of_dome(down);
                let is_slab = u > -0.62 + down * 0.1
                    && u < -0.36 + down * 0.06
                    && down > 0.28 + (u + 0.49 - down * 0.08).abs() * 1.6;
                let is_low = u > 0.3 + down * 0.1 && down > 0.5;
                split(edge, if u < edge { is_slab } else { is_low })
            }
            Form::Peaks(peaks) => {
                if self.flat > 0.0 && down < 0.2 && u < self.lean {
                    return 0;
                }
                let up = 1.0 - down;
                let rough = self.rough_at(u) * ROUGH_PEAK;
                let front = peaks.iter().rev().find(|peak| peak.height_at(u) + rough >= up);
                front.map_or(2, |peak| face_of(*peak, u, up))
            }
        }
    }

    pub fn color_at(&self, x: f32, row: f32) -> Option<Rgb> {
        let Place { middle, half, top, base } = self.place;
        let sample = usize::try_from((x * SAMPLES).floor() as i32 - self.first).ok()?;
        let down = (row - top) / (base - top);
        let height = *self.heights.get(sample)?;
        if height < 1.0 - down || down >= 1.0 {
            return None;
        }
        let u = (x - middle) / half;
        let face = self.face(u, down);
        if let Some(snow) = self.paints.snow
            && down < 0.2 + 0.16 * ((u * half / 3.0 + 0.3).rem_euclid(1.0) - 0.5).abs()
        {
            return Some(snow[face]);
        }
        let is_filled = self.share > 0.0 && down >= 1.0 - self.share;
        let is_on_the_edge = is_filled && down < 1.0 - self.share + GLOW / (base - top);
        Some(match self.paints.glow {
            Some(glow) if is_on_the_edge => glow,
            _ if is_filled => self.paints.filled[face],
            _ => self.paints.rock[face],
        })
    }
}
