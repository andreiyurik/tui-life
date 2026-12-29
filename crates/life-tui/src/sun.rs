use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::theme::{Palette, Rgb};
use crate::{bigtext, pixels};

const SAMPLES: i32 = 4;
const EMPTY: f32 = 0.13;
const TOWARD_ALARM: f32 = 0.55;
const COOL_TOWARD_ACCENT: f32 = 0.6;
const LIGHT_TOP: f32 = 0.5;
const LIGHT_LOW: f32 = 0.8;
const LARGE_DIGITS: f32 = 3.6;
const DIMMED: f32 = 0.5;
const COLUMNS_A_SCALE: i32 = 28;
const COLUMNS_FOR_THE_NEXT_SCALE: i32 = 8;
const AIR_BESIDE_DIGITS: f32 = 2.0;
const PAUSE: [&str; 3] = ["#.#", "#.#", "#.#"];
const RISING: [&str; 3] = ["..#..", ".###.", "#####"];
pub const LEAST_ROWS: i32 = 12;
pub const MOST_ROWS: i32 = 44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Warm,
    Cool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Paused,
    Rising,
}

impl Sign {
    fn dots(self) -> Dots {
        let shape = match self {
            Self::Paused => PAUSE,
            Self::Rising => RISING,
        };
        shape.iter().map(|row| row.chars().map(|dot| dot == '#').collect()).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun<'a> {
    pub level: f32,
    pub light: Light,
    pub is_dimmed: bool,
    pub sign: Option<Sign>,
    pub time: &'a str,
}

pub type Dots = Vec<Vec<bool>>;

pub fn dots_of(shapes: &[&str]) -> Dots {
    let rows = shapes.iter().map(|shape| shape.split('/').count()).max().unwrap_or_default();
    let mut dots = vec![Vec::new(); rows];
    for (index, shape) in shapes.iter().enumerate() {
        for (line, source) in dots.iter_mut().zip(shape.split('/')) {
            if index > 0 {
                line.push(false);
            }
            line.extend(source.chars().map(|dot| dot == '#'));
        }
    }
    dots
}

struct Stamp {
    dots: Dots,
    scale: i32,
    x: i32,
    y: i32,
}

impl Stamp {
    fn new(dots: Dots, scale: i32) -> Self {
        Self { dots, scale, x: 0, y: 0 }
    }

    fn width(&self) -> i32 {
        self.dots.first().map_or(0, |row| row.len() as i32) * self.scale
    }

    fn height(&self) -> i32 {
        self.dots.len() as i32 * self.scale
    }

    fn placed(self, size: i32, y: i32) -> Self {
        Self { x: (size - self.width()) / 2, y: y - y % 2, ..self }
    }

    fn fits(&self, size: i32) -> bool {
        let radius = size as f32 / 2.0;
        let (half_width, half_height) = (self.width() as f32 / 2.0, self.height() as f32 / 2.0);
        (half_width + AIR_BESIDE_DIGITS).hypot(half_height) <= radius
    }

    fn covers(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x - self.x, y - self.y);
        x >= 0
            && y >= 0
            && self.dots.get((y / self.scale) as usize).and_then(|row| row.get((x / self.scale) as usize))
                == Some(&true)
    }
}

fn digits(time: &str, size: i32) -> Option<Stamp> {
    let scale = ((size + COLUMNS_FOR_THE_NEXT_SCALE) / COLUMNS_A_SCALE).max(1);
    let large = (2..=scale).rev().map(|scale| Stamp::new(bigtext::dots(time), scale));
    let small = [Stamp::new(pixels::dots(time), 1), Stamp::new(bigtext::dots(time), 1)];
    let stamp = large.chain(small).find(|stamp| stamp.width() > 0 && stamp.fits(size))?;
    let y = (size - stamp.height()) / 2;
    Some(stamp.placed(size, y))
}

fn colors(palette: Palette, light: Light, is_dimmed: bool) -> (Rgb, Rgb) {
    let on_dark = palette.is_dark();
    let (top, low) = match light {
        Light::Warm if on_dark => (palette.warn, palette.warn.mix(palette.alarm, TOWARD_ALARM)),
        Light::Warm => (palette.lists[1], palette.lists[1]),
        Light::Cool => (palette.cool, palette.cool.mix(palette.accent, COOL_TOWARD_ACCENT)),
    };
    let (top, low) = match on_dark {
        true => (top, low),
        false => (palette.base.mix(top, LIGHT_TOP), palette.base.mix(low, LIGHT_LOW)),
    };
    if is_dimmed { (top.mix(palette.base, DIMMED), low.mix(palette.base, DIMMED)) } else { (top, low) }
}

fn ink_on(palette: Palette, paper: Rgb) -> Rgb {
    let is_clear = |ink: &Rgb| ink.contrast(paper) >= LARGE_DIGITS;
    [palette.bright, palette.base].into_iter().find(is_clear).unwrap_or_else(|| palette.on(paper))
}

fn coverage(x: i32, y: i32, size: i32) -> f32 {
    let radius = size as f32 / 2.0;
    let center = |at: i32| at as f32 + 0.5 - radius;
    let distance = center(x).hypot(center(y));
    if distance <= radius - 1.0 {
        return 1.0;
    }
    if distance >= radius + 1.0 {
        return 0.0;
    }
    let at = |cell: i32, sample: i32| cell as f32 + (sample as f32 + 0.5) / SAMPLES as f32 - radius;
    let inside = (0..SAMPLES * SAMPLES)
        .filter(|sample| at(x, sample % SAMPLES).hypot(at(y, sample / SAMPLES)) <= radius)
        .count();
    inside as f32 / (SAMPLES * SAMPLES) as f32
}

fn chord(row: i32, size: i32) -> (i32, i32) {
    let is_inside = |x: &i32| coverage(*x, row * 2, size).max(coverage(*x, row * 2 + 1, size)) > 0.0;
    let start = (0..size).find(is_inside).unwrap_or_default();
    (start, size - 2 * start)
}

impl Sun<'_> {
    fn write_plainly(&self, canvas: &mut Canvas<'_, '_>, line: Area, (light, empty): (Rgb, Rgb)) {
        let palette = canvas.palette;
        let paper = if self.level > 0.5 { light } else { empty };
        let width = canvas.width_of(self.time);
        let plate = Area::new(line.x + (line.width - width) / 2 - 1, line.y, width + 2, 1);
        canvas.fill(plate, paper);
        let before = canvas.legible_on(Some(paper));
        canvas.text(plate.x + 1, plate.y, self.time, Ink::new(palette.on(paper)).bold());
        canvas.legible_on(before);
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, x: i32, y: i32, rows: i32) -> Vec<Area> {
        let size = rows * 2;
        let palette = canvas.palette;
        let (top, low) = colors(palette, self.light, self.is_dimmed);
        let empty = palette.base.mix(low, EMPTY);
        let ink_on_light = ink_on(palette, top.mix(low, 0.5));
        let ink_on_empty = ink_on(palette, empty);
        let digits = digits(self.time, size);
        let sign = self.sign.zip(digits.as_ref()).map(|(sign, digits)| {
            let below = digits.y + digits.height() + 2 * digits.scale;
            Stamp::new(sign.dots(), digits.scale).placed(size, below)
        });
        let mut mosaic = Mosaic::new(size, rows, palette.base);
        for half in 0..size {
            let surface = (1.0 - self.level.clamp(0.0, 1.0)) * size as f32;
            let filled = (half as f32 + 1.0 - surface).clamp(0.0, 1.0);
            let light = top.mix(low, (half as f32 + 0.5) / size as f32);
            let color = empty.mix(light, filled);
            let ink = if filled > 0.5 { ink_on_light } else { ink_on_empty };
            for column in 0..size {
                let share = coverage(column, half, size);
                if share == 0.0 {
                    continue;
                }
                let is_written = [&digits, &sign].into_iter().flatten().any(|it| it.covers(column, half));
                let color = if is_written { ink } else { palette.base.mix(color, share) };
                mosaic.fill((column, 1), (half, half + 1), color);
            }
        }
        mosaic.paint(canvas, Area::new(x, y, size, rows), 0);
        if digits.is_none() {
            self.write_plainly(canvas, Area::new(x, y + rows / 2, size, 1), (top.mix(low, 0.5), empty));
        }
        let row_of = |row: i32| {
            let (start, width) = chord(row, size);
            Area::new(x + start, y + row, width, 1)
        };
        (0..rows).map(row_of).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALE: &str = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\norange = \"#fe640b\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";

    #[test]
    fn digits_stand_out_on_every_part_of_every_sun() {
        for palette in [Palette::default(), Palette::from_colors(PALE).unwrap()] {
            for (light, is_dimmed) in
                [(Light::Warm, false), (Light::Warm, true), (Light::Cool, false), (Light::Cool, true)]
            {
                let (top, low) = colors(palette, light, is_dimmed);
                let ink = ink_on(palette, top.mix(low, 0.5));
                let around_the_middle = [0.3, 0.5, 0.75].map(|at| top.mix(low, at));
                for paper in around_the_middle {
                    assert!(ink.contrast(paper) >= 3.0, "{light:?} {is_dimmed} {}", ink.contrast(paper));
                }
                let empty = palette.base.mix(low, EMPTY);
                assert!(ink_on(palette, empty).contrast(empty) >= 7.0);
            }
        }
    }

    #[test]
    fn a_time_with_hours_fits_the_sun_of_a_small_window_too() {
        for (rows, time) in [(LEAST_ROWS, "25:00"), (18, "1:02:13"), (18, "+1:02:13"), (28, "+1:02:13")] {
            let stamp = digits(time, rows * 2).unwrap_or_else(|| panic!("{time} in {rows}"));
            assert!(stamp.x > 0 && stamp.y > 0 && stamp.y % 2 == 0, "{time} in {rows}");
        }
        let wide = |rows, time| digits(time, rows * 2).unwrap().width();
        assert_eq!([wide(18, "25:00"), wide(28, "25:00"), wide(44, "25:00")], [25, 34, 51]);
    }

    #[test]
    fn a_sun_is_round_and_its_rows_widen_toward_the_middle() {
        let widths: Vec<i32> = (0..18).map(|row| chord(row, 36).1).collect();
        assert_eq!(widths[8], 36);
        assert!(widths[0] < 20 && widths.iter().eq(widths.iter().rev()));
        assert!(widths[..9].is_sorted());
    }
}
