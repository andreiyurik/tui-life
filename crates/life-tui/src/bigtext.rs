use crate::sun::{Dots, dots_of};

pub const ROWS: usize = 3;
const PIXEL_ROWS: usize = 5;

const GLYPHS: &[(char, &str)] = &[
    ('A', ".#./#.#/###/#.#/#.#"),
    ('B', "##./#.#/##./#.#/##."),
    ('C', ".##/#../#../#../.##"),
    ('D', "##./#.#/#.#/#.#/##."),
    ('E', "###/#../##./#../###"),
    ('F', "###/#../##./#../#.."),
    ('G', ".##/#../#.#/#.#/.##"),
    ('H', "#.#/#.#/###/#.#/#.#"),
    ('I', "#/#/#/#/#"),
    ('J', "..#/..#/..#/#.#/.#."),
    ('K', "#.#/#.#/##./#.#/#.#"),
    ('L', "#../#../#../#../###"),
    ('M', "#...#/##.##/#.#.#/#...#/#...#"),
    ('N', "#..#/##.#/#.##/#..#/#..#"),
    ('O', ".#./#.#/#.#/#.#/.#."),
    ('P', "##./#.#/##./#../#.."),
    ('Q', ".#../#.#./#.#./#.#./.###"),
    ('R', "##./#.#/##./#.#/#.#"),
    ('S', ".##/#../.#./..#/##."),
    ('T', "###/.#./.#./.#./.#."),
    ('U', "#.#/#.#/#.#/#.#/###"),
    ('V', "#.#/#.#/#.#/#.#/.#."),
    ('W', "#...#/#...#/#.#.#/##.##/#...#"),
    ('X', "#.#/#.#/.#./#.#/#.#"),
    ('Y', "#.#/#.#/.#./.#./.#."),
    ('Z', "###/..#/.#./#../###"),
    ('0', "###/#.#/#.#/#.#/###"),
    ('1', ".#/##/.#/.#/.#"),
    ('2', "###/..#/###/#../###"),
    ('3', "###/..#/.##/..#/###"),
    ('4', "#.#/#.#/###/..#/..#"),
    ('5', "###/#../###/..#/###"),
    ('6', "###/#../###/#.#/###"),
    ('7', "###/..#/..#/.#./.#."),
    ('8', "###/#.#/###/#.#/###"),
    ('9', "###/#.#/###/..#/###"),
    (' ', "../../../../.."),
    ('.', "././././#"),
    (',', "./././#/#"),
    (':', "./#/./#/."),
    ('!', "#/#/#/./#"),
    ('?', "##./..#/.#./.../.#."),
    ('-', ".../.../###/.../..."),
    ('–', ".../.../###/.../..."),
    ('+', ".../.#./###/.#./..."),
    ('/', "..#/..#/.#./#../#.."),
    ('\'', "#/#/././."),
    ('’', "#/#/././."),
    ('"', "#.#/#.#/.../.../..."),
    ('(', ".#/#./#./#./.#"),
    (')', "#./.#/.#/.#/#."),
    ('&', ".#../#.#./.#../#.#./.#.#"),
    ('%', "#.#/..#/.#./#../#.#"),
    ('$', ".##/##./.#./.##/##."),
    ('#', "#.#/###/#.#/###/#.#"),
    ('А', ".#./#.#/###/#.#/#.#"),
    ('Б', "###/#../##./#.#/##."),
    ('В', "##./#.#/##./#.#/##."),
    ('Г', "###/#../#../#../#.."),
    ('Ґ', "..#/###/#../#../#.."),
    ('Д', "..##./.#.#./.#.#./.#.#./#####/#...#"),
    ('Е', "###/#../##./#../###"),
    ('Ё', "###/#../##./#../###"),
    ('Є', ".##/#../##./#../.##"),
    ('Ж', "#.#.#/#.#.#/.###./#.#.#/#.#.#"),
    ('З', "##./..#/.#./..#/##."),
    ('И', "#..#/#..#/#.##/##.#/#..#"),
    ('І', "#/#/#/#/#"),
    ('Ї', ".#./.#./.#./.#./.#."),
    ('Й', "#..#/#..#/#.##/##.#/#..#"),
    ('К', "#.#/#.#/##./#.#/#.#"),
    ('Л', "..##/.#.#/.#.#/.#.#/#..#"),
    ('М', "#...#/##.##/#.#.#/#...#/#...#"),
    ('Н', "#.#/#.#/###/#.#/#.#"),
    ('О', ".#./#.#/#.#/#.#/.#."),
    ('П', "###/#.#/#.#/#.#/#.#"),
    ('Р', "##./#.#/##./#../#.."),
    ('С', ".##/#../#../#../.##"),
    ('Т', "###/.#./.#./.#./.#."),
    ('У', "#.#/#.#/.##/..#/##."),
    ('Ф', ".###./#.#.#/#.#.#/.###./..#.."),
    ('Х', "#.#/#.#/.#./#.#/#.#"),
    ('Ц', "#.#./#.#./#.#./#.#./####/...#"),
    ('Ч', "#.#/#.#/.##/..#/..#"),
    ('Ш', "#.#.#/#.#.#/#.#.#/#.#.#/#####"),
    ('Щ', "#.#.#./#.#.#./#.#.#./#.#.#./######/.....#"),
    ('Ъ', "##../.#../.##./.#.#/.##."),
    ('Ы', "#...#/#...#/##..#/#.#.#/##..#"),
    ('Ь', "#../#../##./#.#/##."),
    ('Э', "###./...#/.###/...#/###."),
    ('Ю', "#..#./#.#.#/###.#/#.#.#/#..#."),
    ('Я', ".##/#.#/.##/#.#/#.#"),
    ('—', "...../...../#####/...../....."),
    ('«', "..../.#.#/#.#./.#.#/...."),
    ('»', "..../#.#./.#.#/#.#./...."),
    ('„', ".../.../.../#.#/#.#"),
    ('“', "#.#/#.#/.../.../..."),
    ('”', "#.#/#.#/.../.../..."),
    ('…', "...../...../...../...../#.#.#"),
    (';', "./#/./#/#"),
    ('№', "#..#.###/##.#.#.#/#.##.###/#..#..../#..#.###"),
];

const SIGNS_ABOVE: &[(char, &str)] = &[('Ё', "#.#"), ('Ї', "#.#"), ('Й', ".##.")];

fn sign_above(character: char) -> Option<&'static str> {
    let upper = character.to_uppercase().next()?;
    SIGNS_ABOVE.iter().find(|(known, _)| *known == upper).map(|(_, shape)| *shape)
}

pub fn row_above(text: &str) -> Option<String> {
    text.chars().find_map(sign_above)?;
    let mut row = String::new();
    for (index, character) in text.chars().enumerate() {
        if index > 0 {
            row.push(' ');
        }
        let columns = glyph(character)?.split('/').next().map_or(0, str::len);
        let sign = sign_above(character).unwrap_or_default();
        row.extend((0..columns).map(|at| if sign.as_bytes().get(at) == Some(&b'#') { '▀' } else { ' ' }));
    }
    Some(row)
}

fn glyph(character: char) -> Option<&'static str> {
    let upper = character.to_uppercase().next()?;
    GLYPHS.iter().find(|(known, _)| *known == upper).map(|(_, shape)| *shape)
}

pub fn width(text: &str) -> Option<usize> {
    let mut total = 0;
    for character in text.chars() {
        total += glyph(character)?.split('/').next().map_or(0, str::len) + 1;
    }
    Some(total.saturating_sub(1))
}

pub fn dots(text: &str) -> Dots {
    dots_of(&text.chars().filter_map(glyph).collect::<Vec<_>>())
}

pub fn render(text: &str) -> Option<[String; ROWS]> {
    let mut pixels = vec![Vec::new(); PIXEL_ROWS + 1];
    for (index, character) in text.chars().enumerate() {
        let shape: Vec<&str> = glyph(character)?.split('/').collect();
        let columns = shape[0].len();
        for (row, line) in pixels.iter_mut().enumerate() {
            if index > 0 {
                line.push(false);
            }
            let source = shape.get(row).copied().unwrap_or_default();
            line.extend((0..columns).map(|column| source.as_bytes().get(column) == Some(&b'#')));
        }
    }
    let rows = std::array::from_fn(|row| {
        let (upper, lower) = (&pixels[row * 2], &pixels[row * 2 + 1]);
        upper
            .iter()
            .zip(lower)
            .map(|(upper, lower)| match (upper, lower) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect()
    });
    Some(rows)
}

pub fn wrap(text: &str, limit: usize, most_lines: usize) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if width(word)? > limit {
            return None;
        }
        let joined = lines.last().map(|line| format!("{line} {word}"));
        match joined {
            Some(joined) if width(&joined)? <= limit => *lines.last_mut()? = joined,
            _ => lines.push(word.to_owned()),
        }
    }
    (!lines.is_empty() && lines.len() <= most_lines).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_rows_of_one_width_and_only_tails_go_lower() {
        for (character, shape) in GLYPHS {
            let rows: Vec<&str> = shape.split('/').collect();
            let has_a_tail = "ДЦЩ".contains(*character);
            assert_eq!(rows.len(), PIXEL_ROWS + usize::from(has_a_tail), "{character}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{character}");
        }
    }

    #[test]
    fn russian_and_ukrainian_have_every_letter_and_no_two_of_them_look_the_same() {
        const ALPHABET: &str = "АБВГҐДЕЁЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ";
        let every = format!("{ALPHABET}{} №«»—?!,.:()0123456789", ALPHABET.to_lowercase());
        assert!(render(&every).is_some());
        for (at, one) in ALPHABET.chars().enumerate() {
            for other in ALPHABET.chars().skip(at + 1) {
                assert_ne!((glyph(one), sign_above(one)), (glyph(other), sign_above(other)), "{one} {other}");
            }
        }
    }

    #[test]
    fn dots_and_breves_stand_in_the_row_above_whole_letters() {
        assert_eq!(row_above("Елка"), None);
        assert_eq!(row_above("еёй").as_deref(), Some("    ▀ ▀  ▀▀ "));
        assert_eq!(row_above("Ёж").unwrap().chars().count(), width("Ёж").unwrap());
        assert_eq!((glyph('Ё'), glyph('Й')), (glyph('Е'), glyph('И')));
    }

    #[test]
    fn rendered_rows_match_the_measured_width() {
        let rows = render("Ship it 27!").unwrap();
        for row in &rows {
            assert_eq!(row.chars().count(), width("Ship it 27!").unwrap());
        }
    }

    #[test]
    fn text_without_glyphs_or_room_is_left_to_plain_text() {
        assert_eq!(render("電話する"), None);
        assert_eq!(wrap("Incomprehensibilities", 20, 3), None);
        assert_eq!(wrap("one two three four five six", 16, 2), None);
        assert_eq!(wrap("Finish the page", 40, 2).unwrap(), ["Finish the", "page"]);
    }
}
