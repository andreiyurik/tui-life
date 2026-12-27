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
];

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
    fn every_glyph_is_five_rows_of_one_width() {
        for (character, shape) in GLYPHS {
            let rows: Vec<&str> = shape.split('/').collect();
            assert_eq!(rows.len(), PIXEL_ROWS, "{character}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{character}");
        }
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
        assert_eq!(render("Подзвонити"), None);
        assert_eq!(wrap("Incomprehensibilities", 20, 3), None);
        assert_eq!(wrap("one two three four five six", 16, 2), None);
        assert_eq!(wrap("Finish the page", 40, 2).unwrap(), ["Finish the", "page"]);
    }
}
