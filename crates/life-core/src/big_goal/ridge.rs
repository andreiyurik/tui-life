const TURNS_ON_A_SIDE: usize = 9;
const ROUGHNESS: f32 = 0.3;
const EDGE_SWINGS: f32 = 0.8;

type Curve = &'static [(f32, f32)];

const FUJI: Curve = &[
    (-1.0, 0.0),
    (-0.72, 0.13),
    (-0.5, 0.31),
    (-0.3, 0.6),
    (-0.16, 0.92),
    (-0.12, 1.0),
    (-0.04, 0.97),
    (0.05, 0.985),
    (0.13, 1.0),
    (0.18, 0.92),
    (0.32, 0.59),
    (0.52, 0.31),
    (0.75, 0.12),
    (1.0, 0.0),
];
const DOME: Curve = &[
    (-1.0, 0.0),
    (-0.85, 0.22),
    (-0.68, 0.5),
    (-0.5, 0.74),
    (-0.33, 0.9),
    (-0.17, 0.98),
    (0.0, 1.0),
    (0.09, 0.97),
    (0.14, 0.88),
    (0.17, 0.62),
    (0.22, 0.46),
    (0.42, 0.33),
    (0.66, 0.17),
    (1.0, 0.0),
];
const ZIGZAG: Curve =
    &[(0.0, 0.0), (0.15, 0.07), (0.3, -0.05), (0.42, 0.1), (0.6, -0.02), (0.75, 0.12), (1.0, 0.04)];
const EDGE_OF_FUJI: Curve = &[(0.0, 0.0), (0.2, 0.05), (0.4, -0.04), (0.6, 0.09), (0.8, 0.0), (1.0, 0.08)];
const EDGE_OF_DOME: Curve = &[(0.0, 0.0), (0.2, 0.02), (0.45, 0.07), (0.6, 0.0), (0.8, 0.1), (1.0, 0.04)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub at: f32,
    pub height: f32,
    pub left: f32,
    pub right: f32,
}

const fn peak(at: f32, height: f32, left: f32, right: f32) -> Peak {
    Peak { at, height, left, right }
}

impl Peak {
    pub fn height_at(self, u: f32) -> f32 {
        let side = if u < self.at { (self.at - u) / self.left } else { (u - self.at) / self.right };
        self.height * (1.0 - side)
    }

    pub fn edge_at(self, down: f32) -> f32 {
        self.at + along(ZIGZAG, down) * (self.left + self.right) * EDGE_SWINGS * self.height
    }

    fn side(self, reach: f32) -> impl DoubleEndedIterator<Item = Point> {
        (1..=TURNS_ON_A_SIDE).map(move |turn| {
            let down = turn as f32 / TURNS_ON_A_SIDE as f32;
            let rough = if turn == TURNS_ON_A_SIDE { 0.0 } else { along(ZIGZAG, down) * ROUGHNESS };
            (self.at + reach * down, (self.height * (1.0 - down) + rough * self.height).min(self.height))
        })
    }

    fn slope(self) -> Slope {
        let top = std::iter::once((self.at, self.height));
        let edge = |down: f32| (self.edge_at(down), self.height * (1.0 - down));
        Slope {
            outline: self.side(-self.left).rev().chain(top).chain(self.side(self.right)).collect(),
            edge: turns_down().map(edge).collect(),
        }
    }
}

const HORN: [Peak; 3] = [peak(0.12, 1.0, 0.86, 0.4), peak(0.52, 0.46, 0.4, 0.46), peak(-0.42, 0.4, 0.5, 0.5)];
const SHOULDERS: [Peak; 3] =
    [peak(0.0, 1.0, 0.62, 0.62), peak(-0.46, 0.66, 0.52, 0.5), peak(0.5, 0.58, 0.44, 0.48)];
const TWIN: [Peak; 3] =
    [peak(0.24, 1.0, 0.62, 0.72), peak(-0.3, 0.8, 0.68, 0.56), peak(0.02, 0.36, 0.5, 0.5)];
const ALP: [Peak; 3] = [peak(-0.12, 1.0, 0.72, 0.8), peak(0.42, 0.6, 0.5, 0.56), peak(-0.52, 0.4, 0.46, 0.5)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Fuji,
    Dome,
    Peaks([Peak; 3]),
}

fn along(curve: Curve, at: f32) -> f32 {
    let (first, last) = (curve[0], curve[curve.len() - 1]);
    if at <= first.0 {
        return first.1;
    }
    for pair in curve.windows(2) {
        let [(from, low), (to, high)] = [pair[0], pair[1]];
        if at <= to {
            return low + (high - low) * (at - from) / (to - from);
        }
    }
    last.1
}

pub type Point = (f32, f32);

#[derive(Clone, Debug, PartialEq)]
pub struct Slope {
    pub outline: Vec<Point>,
    pub edge: Vec<Point>,
}

fn turns_down() -> impl Iterator<Item = f32> {
    (0..=TURNS_ON_A_SIDE).map(|turn| turn as f32 / TURNS_ON_A_SIDE as f32)
}

impl Form {
    pub fn of(shape: &str) -> Self {
        match shape {
            "fuji" => Self::Fuji,
            "dome" => Self::Dome,
            "horn" => Self::Peaks(HORN),
            "shoulders" => Self::Peaks(SHOULDERS),
            "twin" => Self::Peaks(TWIN),
            _ => Self::Peaks(ALP),
        }
    }

    pub fn summit(self) -> f32 {
        if let Self::Peaks([first, ..]) = self { first.at } else { 0.0 }
    }

    pub fn height_at(self, u: f32) -> f32 {
        match self {
            Self::Fuji => along(FUJI, u),
            Self::Dome => along(DOME, u),
            Self::Peaks(peaks) => peaks.iter().map(|peak| peak.height_at(u)).fold(-1.0, f32::max),
        }
    }

    pub fn slopes(self) -> Vec<Slope> {
        let whole = |curve: Curve, edge_at: fn(f32) -> f32| {
            let edge = turns_down().map(|down| (edge_at(down), 1.0 - down)).collect();
            vec![Slope { outline: curve.to_vec(), edge }]
        };
        match self {
            Self::Fuji => whole(FUJI, edge_of_fuji),
            Self::Dome => whole(DOME, edge_of_dome),
            Self::Peaks(peaks) => {
                let mut peaks = peaks.to_vec();
                peaks.sort_by(|one, other| one.height.total_cmp(&other.height));
                peaks.into_iter().map(Peak::slope).collect()
            }
        }
    }
}

pub fn edge_of_fuji(down: f32) -> f32 {
    0.02 + along(EDGE_OF_FUJI, down)
}

pub fn edge_of_dome(down: f32) -> f32 {
    0.06 + along(EDGE_OF_DOME, down)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::big_goal::SHAPES;

    #[test]
    fn every_mountain_goes_from_left_to_right_and_reaches_its_top_where_its_summit_is() {
        for shape in SHAPES {
            let form = Form::of(shape);
            let slopes = form.slopes();
            let highest = slopes.last().unwrap();
            assert!(highest.outline.iter().any(|(_, height)| *height == 1.0), "{shape}");
            assert!(form.height_at(form.summit()) > 0.9, "{shape}");
            for slope in &slopes {
                assert!(slope.outline.windows(2).all(|pair| pair[0].0 < pair[1].0), "{shape}");
                assert!(slope.outline.iter().all(|(x, height)| x.abs() <= 1.0 && *height <= 1.0), "{shape}");
                assert_eq!(slope.edge.last().unwrap().1, 0.0, "{shape}");
            }
        }
    }
}
