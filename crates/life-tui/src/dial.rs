use crate::raster::{Drawing, Size, draw};
use crate::theme::Rgb;

const EDGE: f32 = 0.4;
const LEAST_HALF_NEEDLE: f32 = 0.55;

type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub columns: i32,
    pub sweep: f32,
    pub thickness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub from: f32,
    pub to: f32,
    pub colors: Option<(Rgb, Rgb)>,
}

impl Band {
    pub fn plain(from: f32, to: f32, color: Rgb) -> Self {
        Self { from, to, colors: Some((color, color)) }
    }

    pub fn gap(at: f32, half: f32) -> Self {
        Self { from: at - half, to: at + half, colors: None }
    }

    fn color_at(&self, share: f32) -> Option<Rgb> {
        let (first, last) = self.colors?;
        let way = (share - self.from) / (self.to - self.from).max(f32::EPSILON);
        Some(first.mix(last, way.clamp(0.0, 1.0)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needle {
    pub at: f32,
    pub longer: f32,
    pub color: Rgb,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dial {
    pub arc: Arc,
    pub bands: Vec<Band>,
    pub needle: Option<Needle>,
    pub paper: Rgb,
    pub is_plain: bool,
}

impl Arc {
    fn radius(self) -> f32 {
        self.columns as f32 / 2.0 - EDGE
    }

    fn center(self) -> Point {
        let half = self.columns as f32 / 2.0;
        (half, half)
    }

    pub fn rows(self) -> i32 {
        let lowest = self.center().1 - self.radius() * (self.sweep / 2.0).to_radians().cos();
        (lowest / 2.0).ceil() as i32
    }

    fn away(self, (x, y): Point) -> f32 {
        let (center_x, center_y) = self.center();
        (x - center_x).hypot(y - center_y)
    }

    fn turn(self, (x, y): Point) -> f32 {
        let (center_x, center_y) = self.center();
        ((x - center_x).atan2(center_y - y).to_degrees() + self.sweep / 2.0) / self.sweep
    }

    pub fn cell_at(self, share: f32, inside: f32) -> (i32, i32) {
        let angle = (share * self.sweep - self.sweep / 2.0).to_radians();
        let radius = self.radius() - self.thickness - inside;
        let (center_x, center_y) = self.center();
        let (x, y) = (center_x + angle.sin() * radius, center_y - angle.cos() * radius);
        (x.floor() as i32, (y / 2.0).floor() as i32)
    }

    pub fn share_of_cell(self, column: i32, row: i32) -> Option<f32> {
        let middle = (column as f32 + 0.5, row as f32 * 2.0 + 1.0);
        let away = self.away(middle);
        let is_on_it = away <= self.radius() + 0.5 && away >= self.radius() - self.thickness - 0.5;
        Some(self.turn(middle)).filter(|share| is_on_it && (0.0..=1.0).contains(share))
    }

    fn half_of_needle(self) -> f32 {
        LEAST_HALF_NEEDLE / (self.radius() * self.sweep.to_radians())
    }
}

impl Dial {
    pub fn draw(&self) -> Drawing {
        let arc = self.arc;
        let size = Size { columns: arc.columns, rows: arc.rows() };
        let (outer, inner) = (arc.radius(), arc.radius() - arc.thickness);
        let deepest = inner - self.needle.map_or(0.0, |needle| needle.longer);
        let may_hold = |column: i32, row: i32| {
            let away = arc.away((column as f32 + 0.5, row as f32 * 2.0 + 1.0));
            away <= outer + 1.5 && away >= deepest - 1.5
        };
        let half = arc.half_of_needle();
        let color_at = |y: &f32, x: f32| {
            let away = arc.away((x, *y));
            if away > outer || away < deepest {
                return None;
            }
            let share = arc.turn((x, *y));
            if let Some(needle) = self.needle
                && (share - needle.at).abs() <= half
            {
                return Some(needle.color);
            }
            if away < inner || !(0.0..=1.0).contains(&share) {
                return None;
            }
            let band = self.bands.iter().rev().find(|band| band.from <= share && share <= band.to)?;
            band.color_at(share)
        };
        draw(size, |_, _| self.paper, self.is_plain, may_hold, |y| y, color_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Arc = Arc { columns: 54, sweep: 200.0, thickness: 3.4 };
    const LIT: Rgb = Rgb(120, 160, 250);

    #[test]
    fn a_dial_takes_the_rows_that_its_ends_need() {
        let rows = |columns: i32, sweep: f32| Arc { columns, sweep, thickness: 2.0 }.rows();
        assert_eq!([rows(54, 200.0), rows(30, 200.0), rows(11, 210.0)], [16, 9, 4]);
    }

    #[test]
    fn cells_know_their_share_and_the_middle_is_empty() {
        let along: Vec<f32> = (0..=10).map(|part| part as f32 / 10.0).collect();
        for share in along {
            let (column, row) = DAY.cell_at(share, -DAY.thickness / 2.0);
            let read = DAY.share_of_cell(column, row).unwrap();
            assert!((read - share).abs() < 0.03, "{share} {read}");
        }
        assert_eq!(DAY.share_of_cell(27, 13), None);
    }

    #[test]
    fn only_the_ring_is_drawn_and_a_gap_stays_empty() {
        let bands = vec![Band::plain(0.0, 1.0, LIT), Band::gap(0.5, 0.05)];
        let dial = Dial { arc: DAY, bands, needle: None, paper: Rgb(0, 0, 0), is_plain: false };
        let drawing = dial.draw();
        let ring = DAY.cell_at(0.25, -DAY.thickness / 2.0);
        let gap = DAY.cell_at(0.5, -DAY.thickness / 2.0);
        assert!(drawing.covers(ring.0, ring.1));
        assert!(!drawing.covers(gap.0, gap.1) && !drawing.covers(27, 13));
    }
}
