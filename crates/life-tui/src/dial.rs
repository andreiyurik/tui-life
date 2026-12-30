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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sun,
    Moon,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub shape: Shape,
    pub at: f32,
    pub inside: f32,
    pub radius: f32,
    pub air: f32,
    pub color: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Needle(Needle),
    Body(Body),
}

impl Mark {
    fn depth(&self) -> f32 {
        match self {
            Self::Needle(needle) => needle.longer,
            Self::Body(body) => body.inside + body.radius + body.air,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub bands: Vec<Band>,
    pub gap: f32,
    pub thickness: f32,
}

impl Thread {
    pub fn depth(&self) -> f32 {
        self.gap + self.thickness
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dial {
    pub arc: Arc,
    pub bands: Vec<Band>,
    pub thread: Option<Thread>,
    pub mark: Option<Mark>,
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

    fn point_at(self, share: f32, inside: f32) -> Point {
        let angle = (share * self.sweep - self.sweep / 2.0).to_radians();
        let radius = self.radius() - self.thickness - inside;
        let (center_x, center_y) = self.center();
        (center_x + angle.sin() * radius, center_y - angle.cos() * radius)
    }

    pub fn cell_at(self, share: f32, inside: f32) -> (i32, i32) {
        let (x, y) = self.point_at(share, inside);
        (x.floor() as i32, (y / 2.0).floor() as i32)
    }

    pub fn share_of_cell(self, column: i32, row: i32) -> Option<f32> {
        self.share_of_cell_within(column, row, 0.0)
    }

    pub fn share_of_cell_within(self, column: i32, row: i32, depth: f32) -> Option<f32> {
        let middle = (column as f32 + 0.5, row as f32 * 2.0 + 1.0);
        let away = self.away(middle);
        let is_on_it = away <= self.radius() + 0.5 && away >= self.radius() - self.thickness - depth - 0.5;
        Some(self.turn(middle)).filter(|share| is_on_it && (0.0..=1.0).contains(share))
    }

    fn half_of_needle(self) -> f32 {
        LEAST_HALF_NEEDLE / (self.radius() * self.sweep.to_radians())
    }
}

impl Body {
    fn color_at(&self, arc: Arc, (x, y): Point) -> Option<Option<Rgb>> {
        const BITE_ASIDE: Point = (0.75, -0.3);
        const BITE: f32 = 0.85;
        let (center_x, center_y) = arc.point_at(self.at, self.inside);
        let away = (x - center_x).hypot(y - center_y);
        if away > self.radius + self.air {
            return None;
        }
        let (bite_x, bite_y) = (center_x + self.radius * BITE_ASIDE.0, center_y + self.radius * BITE_ASIDE.1);
        let is_bitten = (x - bite_x).hypot(y - bite_y) < self.radius * BITE;
        match self.shape {
            _ if away > self.radius => Some(None),
            Shape::Moon if is_bitten => (self.air > 0.0).then_some(None),
            Shape::Sun | Shape::Moon => Some(Some(self.color)),
        }
    }
}

fn color_among(bands: &[Band], share: f32) -> Option<Rgb> {
    bands.iter().rev().find(|band| band.from <= share && share <= band.to)?.color_at(share)
}

impl Dial {
    pub fn draw(&self) -> Drawing {
        let arc = self.arc;
        let size = Size { columns: arc.columns, rows: arc.rows() };
        let (outer, inner) = (arc.radius(), arc.radius() - arc.thickness);
        let marked = self.mark.map_or(0.0, |mark| mark.depth());
        let deepest = inner - self.thread.as_ref().map_or(0.0, Thread::depth).max(marked);
        let may_hold = |column: i32, row: i32| {
            let away = arc.away((column as f32 + 0.5, row as f32 * 2.0 + 1.0));
            away <= outer + 1.5 && away >= deepest - 1.5
        };
        let half = arc.half_of_needle();
        let color_at = |y: &f32, x: f32| {
            let (away, share) = (arc.away((x, *y)), arc.turn((x, *y)));
            match self.mark {
                Some(Mark::Needle(needle)) if (share - needle.at).abs() <= half => {
                    return (away <= outer && away >= inner - needle.longer).then_some(needle.color);
                }
                Some(Mark::Body(body)) => {
                    if let Some(color) = body.color_at(arc, (x, *y)) {
                        return color;
                    }
                }
                _ => {}
            }
            if away > outer || !(0.0..=1.0).contains(&share) {
                return None;
            }
            if away >= inner {
                return color_among(&self.bands, share);
            }
            let thread = self.thread.as_ref()?;
            let is_on_it = away <= inner - thread.gap && away >= inner - thread.depth();
            color_among(&thread.bands, share).filter(|_| is_on_it)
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
        let dial = Dial { arc: DAY, bands, thread: None, mark: None, paper: Rgb(0, 0, 0), is_plain: false };
        let drawing = dial.draw();
        let ring = DAY.cell_at(0.25, -DAY.thickness / 2.0);
        let gap = DAY.cell_at(0.5, -DAY.thickness / 2.0);
        assert!(drawing.covers(ring.0, ring.1));
        assert!(!drawing.covers(gap.0, gap.1) && !drawing.covers(27, 13));
    }

    #[test]
    fn a_body_beside_the_ring_hides_none_of_it() {
        let bands = vec![Band::plain(0.0, 1.0, LIT)];
        let body =
            Body { shape: Shape::Sun, at: 0.5, inside: 1.6, radius: 1.1, air: 0.4, color: Rgb(9, 9, 9) };
        let dial = |mark| {
            Dial { arc: DAY, bands: bands.clone(), thread: None, mark, paper: Rgb(0, 0, 0), is_plain: false }
                .draw()
        };
        let (alone, beside) = (dial(None), dial(Some(Mark::Body(body))));
        let ring = DAY.cell_at(0.5, -DAY.thickness / 2.0);
        assert_eq!(alone.paper_at(ring.0, ring.1), beside.paper_at(ring.0, ring.1));
        let sun = DAY.cell_at(0.5, 1.6);
        assert!(beside.covers(sun.0, sun.1) && !alone.covers(sun.0, sun.1 + 1));
    }
}
