use std::f32::consts::{FRAC_PI_3, TAU};

type Point = (f32, f32);

fn along_lines(points: &[Point], steps: usize) -> Vec<Point> {
    let between = |pair: &[Point]| {
        let [(x, y), (to_x, to_y)] = [pair[0], pair[1]];
        (0..steps).map(move |at| {
            let part = at as f32 / steps as f32;
            (x + (to_x - x) * part, y + (to_y - y) * part)
        })
    };
    points.windows(2).flat_map(between).collect()
}

pub fn ring(count: usize, radius: f32) -> Vec<Point> {
    let point = |at: usize| (at as f32 * TAU / count as f32).sin_cos();
    (0..count).map(point).map(|(y, x)| (x * radius, y * radius)).collect()
}

pub fn outline_of_sign(sign: &str) -> Vec<Point> {
    match sign {
        "house" => [
            along_lines(&[(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0)], 15),
            along_lines(&[(0.75, 0.0), (0.75, 0.9), (-0.75, 0.9), (-0.75, 0.0)], 11),
            along_lines(&[(-0.2, 0.9), (-0.2, 0.4), (0.2, 0.4), (0.2, 0.9)], 3),
        ]
        .concat(),
        "motorcycle" => {
            let spoke = |at: usize| {
                let (y, x) = (at as f32 * FRAC_PI_3).sin_cos();
                [0.36, 0.5, 0.64, 0.78].map(|far| (x * far, y * far))
            };
            [ring(44, 1.0), ring(10, 0.22), (0..6).flat_map(spoke).collect()].concat()
        }
        "play" => along_lines(&[(-0.7, -1.0), (1.0, 0.0), (-0.7, 1.0), (-0.7, -1.0)], 20),
        "speech" => {
            let dots = vec![(-0.5, 0.0), (0.0, 0.0), (0.5, 0.0), (-0.75, 1.0), (-0.95, 1.25)];
            [ring(44, 1.0), dots].concat()
        }
        "race" => (-3..=3)
            .flat_map(|x: i32| (-2..=2).map(move |y: i32| (x, y)))
            .filter(|(x, y)| (x + y).rem_euclid(2) == 0)
            .map(|(x, y)| (x as f32 / 3.0, y as f32 / 3.0))
            .collect(),
        "sail" => [
            along_lines(&[(0.0, -1.0), (0.8, 0.4), (0.0, 0.4), (0.0, -1.0)], 10),
            along_lines(&[(-0.15, -0.7), (-0.8, 0.4), (-0.15, 0.4)], 9),
            along_lines(&[(-1.0, 0.6), (1.0, 0.6), (0.6, 1.0), (-0.6, 1.0), (-1.0, 0.6)], 8),
        ]
        .concat(),
        "tree" => {
            let crown = ring(40, 0.8).into_iter().map(|(x, y)| (x, y - 0.3));
            crown.chain(along_lines(&[(0.0, 0.0), (0.0, 1.1), (0.3, 1.1)], 7)).collect()
        }
        "note" => {
            let head = |x: f32, y: f32| ring(12, 0.28).into_iter().map(move |(dx, dy)| (x + dx, y + dy));
            let stems = along_lines(&[(-0.35, 0.7), (-0.35, -0.9), (0.85, -0.9), (0.85, 0.5)], 14);
            stems.into_iter().chain(head(-0.62, 0.7)).chain(head(0.58, 0.5)).collect()
        }
        "book" => {
            let page = |side: f32| {
                let corners = [(0.0, -0.6), (side, -0.8), (side, 0.6), (0.0, 0.8)];
                [
                    along_lines(&corners, 11),
                    along_lines(&[(side * 0.25, -0.2), (side * 0.8, -0.3)], 5),
                    along_lines(&[(side * 0.25, 0.2), (side * 0.8, 0.1)], 5),
                ]
                .concat()
            };
            [page(-1.0), page(1.0)].concat()
        }
        _ => [ring(22, 1.0), ring(12, 0.55)].concat(),
    }
}
