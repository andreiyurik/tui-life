use crate::canvas::{Area, Canvas, Mosaic};
use crate::theme::{Palette, Rgb};

pub const DIGIT_ROWS: i32 = 7;
pub const PICTURE_ROWS: i32 = 9;
pub const SMALL_PICTURE_ROWS: i32 = (PICTURE_ROWS + 1) / 2;
pub const SMALL_PICTURE_COLUMNS: i32 = 11;
pub const SQUARE: i32 = 2;
const GAP_ABOVE: char = '▇';
const GAP_ABOVE_AND_BESIDE: char = '\u{1fb7e}';
const WHOLE: char = '█';
const GAP_BESIDE: char = '▉';
const TERMINALS_WITHOUT_CORNERS: &[&str] = &["alacritty", "linux", "xterm-color", "screen"];

const DIGITS: &[(char, &str)] = &[
    ('0', ".###./#...#/#...#/#...#/#...#/#...#/.###."),
    ('1', "..#../.##../..#../..#../..#../..#../.###."),
    ('2', ".###./#...#/....#/..##./.#.../#..../#####"),
    ('3', ".###./#...#/....#/..##./....#/#...#/.###."),
    ('4', "#...#/#...#/#...#/#####/....#/....#/....#"),
    ('5', "#####/#..../####./....#/....#/#...#/.###."),
    ('6', ".###./#..../#..../####./#...#/#...#/.###."),
    ('7', "#####/....#/...#./..#../..#../..#../..#.."),
    ('8', ".###./#...#/#...#/.###./#...#/#...#/.###."),
    ('9', ".###./#...#/#...#/.####/....#/....#/.###."),
    (':', "././#/./#/./."),
    ('+', ".../.../.#./###/.#./.../..."),
];

const BURNING: [&str; 3] = [".o.", "oOo", "oOo"];
const FLICKERING: [&str; 3] = ["o..", "oOo", "oOo"];
const SMOKE: [&str; 3] = [".~.", "..~", ".~."];
const LONGEST_WAX: f64 = 5.0;
const CUP: [[&str; PICTURE_ROWS as usize]; 2] = [
    [
        "...~...~...",
        "....~...~..",
        "...~...~...",
        "...........",
        ".#######...",
        ".########..",
        ".#######.#.",
        ".########..",
        "..#####....",
    ],
    [
        "....~...~..",
        "...~...~...",
        "....~...~..",
        "...........",
        ".#######...",
        ".########..",
        ".#######.#.",
        ".########..",
        "..#####....",
    ],
];
const EVENING: [&str; PICTURE_ROWS as usize] = [
    "...........",
    "....ooo....",
    "...oOOOo...",
    "..oOOOOOo..",
    "..oOOOOOo..",
    "===========",
    "..=======..",
    "....===....",
    ".....=.....",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Squares {
    #[default]
    Separate,
    Joined,
}

impl Squares {
    pub fn for_terminal(name: &str) -> Self {
        let is_plain = TERMINALS_WITHOUT_CORNERS.iter().any(|plain| name.starts_with(plain));
        if is_plain { Self::Joined } else { Self::Separate }
    }

    pub fn paint(self, canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), color: Rgb, paper: Rgb) {
        match self {
            Self::Separate => {
                canvas.cell(x, y, GAP_ABOVE, color, paper);
                canvas.cell(x + 1, y, GAP_ABOVE_AND_BESIDE, paper, color);
            }
            Self::Joined => {
                canvas.cell(x, y, WHOLE, color, paper);
                canvas.cell(x + 1, y, GAP_BESIDE, color, paper);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    Candle { left: f64, is_lit: bool },
    Cup,
    Evening,
}

type Pixel = (i32, i32, Rgb);

fn glyph(character: char) -> Option<&'static str> {
    DIGITS.iter().find(|(known, _)| *known == character).map(|(_, shape)| *shape)
}

fn columns(shape: &str) -> i32 {
    shape.split('/').next().map_or(0, |row| row.len() as i32)
}

pub fn width_of(text: &str) -> i32 {
    let pixels: i32 = text.chars().filter_map(glyph).map(|shape| columns(shape) + 1).sum();
    ((pixels - 1) * SQUARE).max(0)
}

pub const fn picture_width() -> i32 {
    SMALL_PICTURE_COLUMNS * SQUARE
}

pub fn paint_digits(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, text: &str, color: Rgb, squares: Squares) {
    let paper = canvas.palette.base;
    let mut x = x;
    for shape in text.chars().filter_map(glyph) {
        for (row, line) in shape.split('/').enumerate() {
            for (column, _) in line.chars().enumerate().filter(|(_, pixel)| *pixel == '#') {
                squares.paint(canvas, (x + column as i32 * SQUARE, y + row as i32), color, paper);
            }
        }
        x += (columns(shape) + 1) * SQUARE;
    }
}

fn wax(palette: Palette) -> Rgb {
    if palette.is_dark() { palette.text.mix(palette.warn, 0.3) } else { palette.base.mix(palette.warn, 0.45) }
}

fn color_of(palette: Palette, pixel: char) -> Option<Rgb> {
    Some(match pixel {
        'o' => palette.warn.mix(palette.alarm, 0.4),
        'O' => palette.warn,
        '#' => palette.cool,
        '=' => palette.cool,
        'W' => wax(palette),
        'H' => palette.muted,
        '~' => palette.muted,
        _ => return None,
    })
}

fn put(pixels: &mut Vec<Pixel>, palette: Palette, (x, y): (i32, i32), rows: &[&str]) {
    for (row, line) in rows.iter().enumerate() {
        let colored =
            line.chars().enumerate().filter_map(|(at, pixel)| Some((at, color_of(palette, pixel)?)));
        pixels.extend(colored.map(|(at, color)| (x + at as i32, y + row as i32, color)));
    }
}

fn pixels_of(picture: Picture, palette: Palette, is_odd: bool) -> Vec<Pixel> {
    let mut pixels = Vec::new();
    match picture {
        Picture::Cup => put(&mut pixels, palette, (0, 0), &CUP[usize::from(is_odd)]),
        Picture::Evening => put(&mut pixels, palette, (0, 0), &EVENING),
        Picture::Candle { left, is_lit } => {
            let wax = (left.clamp(0.0, 1.0) * LONGEST_WAX).ceil() as i32;
            let holder = PICTURE_ROWS - 1;
            let above = match (is_lit, is_odd) {
                (true, false) => &BURNING,
                (true, true) => &FLICKERING,
                (false, _) => &SMOKE,
            };
            put(&mut pixels, palette, (4, holder - wax - 3), above);
            for row in holder - wax..holder {
                put(&mut pixels, palette, (4, row), &["WWW"]);
            }
            put(&mut pixels, palette, (2, holder - 1), &[".......H", "HHHHHHHH"]);
        }
    }
    pixels
}

pub fn paint_picture(
    canvas: &mut Canvas<'_, '_>,
    (x, y): (i32, i32),
    picture: Picture,
    is_odd: bool,
    squares: Squares,
) {
    let paper = canvas.palette.base;
    for (column, row, color) in pixels_of(picture, canvas.palette, is_odd) {
        squares.paint(canvas, (x + column * SQUARE, y + row), color, paper);
    }
}

pub fn paint_small_picture(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), picture: Picture, is_odd: bool) {
    let mut mosaic = Mosaic::new(SMALL_PICTURE_COLUMNS, SMALL_PICTURE_ROWS, canvas.palette.base);
    for (column, row, color) in pixels_of(picture, canvas.palette, is_odd) {
        mosaic.fill((column, 1), (row, row + 1), color);
    }
    mosaic.paint(canvas, Area::new(x, y, SMALL_PICTURE_COLUMNS, SMALL_PICTURE_ROWS), 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_has_the_same_size_and_every_picture_fits_its_frame() {
        for (character, shape) in DIGITS {
            let rows: Vec<&str> = shape.split('/').collect();
            assert_eq!(rows.len(), DIGIT_ROWS as usize, "{character}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{character}");
            assert!(!character.is_ascii_digit() || rows[0].len() == 5, "{character}");
        }
        let candles = [0.0, 0.01, 0.5, 1.0].map(|left| Picture::Candle { left, is_lit: left > 0.0 });
        for picture in candles.into_iter().chain([Picture::Cup, Picture::Evening]) {
            for (x, y, _) in pixels_of(picture, Palette::default(), true) {
                assert!((0..SMALL_PICTURE_COLUMNS).contains(&x) && (0..PICTURE_ROWS).contains(&y));
            }
        }
    }

    #[test]
    fn a_candle_burns_down_with_the_round() {
        let height = |left| {
            let candle = Picture::Candle { left, is_lit: true };
            let wax = color_of(Palette::default(), 'W').unwrap();
            pixels_of(candle, Palette::default(), false).iter().filter(|(_, _, color)| *color == wax).count()
        };
        assert_eq!([1.0, 0.5, 0.1, 0.0].map(height), [15, 9, 3, 0]);
    }

    #[test]
    fn a_time_is_as_wide_as_its_squares_and_plain_terminals_get_joined_ones() {
        assert_eq!([width_of("0"), width_of("25:00"), width_of("1:02:13")], [10, 50, 66]);
        assert_eq!(Squares::for_terminal("foot"), Squares::Separate);
        assert_eq!(Squares::for_terminal("alacritty"), Squares::Joined);
    }
}
