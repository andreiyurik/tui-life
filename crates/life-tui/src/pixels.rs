use crate::canvas::Canvas;
use crate::sun::{Dots, dots_of};
use crate::theme::Rgb;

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

fn glyph(character: char) -> Option<&'static str> {
    DIGITS.iter().find(|(known, _)| *known == character).map(|(_, shape)| *shape)
}

pub fn dots(text: &str) -> Dots {
    dots_of(&text.chars().filter_map(glyph).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_has_the_same_size() {
        const DIGIT_ROWS: usize = 7;
        for (character, shape) in DIGITS {
            let rows: Vec<&str> = shape.split('/').collect();
            assert_eq!(rows.len(), DIGIT_ROWS, "{character}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{character}");
            assert!(!character.is_ascii_digit() || rows[0].len() == 5, "{character}");
        }
    }

    #[test]
    fn a_time_is_as_wide_as_its_digits_and_plain_terminals_get_joined_squares() {
        assert_eq!(["0", "25:00", "1:02:13"].map(|time| dots(time)[0].len()), [5, 25, 33]);
        assert_eq!(Squares::for_terminal("foot"), Squares::Separate);
        assert_eq!(Squares::for_terminal("alacritty"), Squares::Joined);
    }
}
