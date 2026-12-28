use crate::bookcase::{AROUND_A_RATED_TITLE, AROUND_A_TITLE};
use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::theme::{Palette, Rgb};
use life_core::library::{Item, ItemState, ItemType};
use life_core::schema::LIST_COLORS;

const RIBBON: i32 = 4;
const STARS: i32 = 5;
const RAGGED_ENDS: usize = 3;
const AFTER_STARS: i32 = 4;
const PARTS_OF_NAMES: [&str; 8] = ["le", "la", "de", "da", "di", "van", "von", "der"];
const TITLE_AT: i32 = 3;
const LEAST_CONTRAST: f32 = 4.5;
const TITLE_CONTRAST: f32 = 6.0;
const FILM_CONTRAST: f32 = 7.0;
const BLACK: Rgb = Rgb(0, 0, 0);
const WHITE: Rgb = Rgb(255, 255, 255);

#[derive(Clone, Copy)]
pub struct Materials {
    pub wood: Rgb,
    pub light_wood: Rgb,
    film: Rgb,
    hole: Rgb,
    sheet: Rgb,
}

impl Materials {
    pub fn of(palette: &Palette) -> Self {
        let Palette { base, raised, text, warn, muted, .. } = *palette;
        let (film, hole, sheet) = if palette.is_dark() {
            let film = base.mix(BLACK, 0.55);
            (film, film.mix(muted, 0.75), raised.mix(text, 0.3))
        } else {
            let film = text.mix(BLACK, 0.25);
            (film, film.mix(base, 0.8), WHITE)
        };
        Self { wood: raised.mix(warn, 0.3), light_wood: raised.mix(warn, 0.48), film, hole, sheet }
    }
}

#[derive(Clone, Copy)]
struct Look {
    paper: Rgb,
    ink: Rgb,
    aside: Rgb,
    stars: Rgb,
    strong: Rgb,
    hinge: Rgb,
}

impl Look {
    fn new(palette: &Palette, paper: Rgb, ink: (Rgb, f32), tone: Rgb) -> Self {
        let shade = if palette.is_dark() { palette.base } else { tone };
        Self {
            paper,
            ink: ink.0.legible_on(paper, ink.1),
            aside: palette.muted.legible_on(paper, LEAST_CONTRAST),
            stars: palette.warn.legible_on(paper, LEAST_CONTRAST),
            strong: paper.mix(tone, 0.75),
            hinge: paper.mix(shade, 0.42),
        }
    }

    fn standing(palette: &Palette, item: &Item) -> Self {
        let tone = tone(palette, item);
        if item.item_type == ItemType::Article {
            let sheet = Materials::of(palette).sheet;
            return Self::new(palette, sheet, (palette.bright, FILM_CONTRAST), palette.muted);
        }
        let depth = match (item.item_type, item.state) {
            (ItemType::Film, ItemState::Done) => 0.24,
            (ItemType::Film, _) => 0.36,
            (_, ItemState::Done) => 0.3,
            _ => 0.44,
        };
        Self::new(palette, palette.raised.mix(tone, depth), (palette.bright, TITLE_CONTRAST), tone)
    }

    fn lying(palette: &Palette, item: &Item, is_selected: bool) -> Self {
        let tone = tone(palette, item);
        if is_selected {
            let ink = palette.on(palette.accent);
            let look = Self::new(palette, palette.accent, (ink, LEAST_CONTRAST), palette.accent);
            return Self { stars: ink, aside: ink, hinge: palette.accent, strong: palette.accent, ..look };
        }
        let Materials { film, sheet, .. } = Materials::of(palette);
        let shade = (letters(item) / LIST_COLORS.len() % 3) as f32;
        match item.item_type {
            ItemType::Film => {
                let paper = film.mix(tone, 0.07 + 0.06 * shade);
                Self::new(palette, paper, (palette.text, FILM_CONTRAST), tone)
            }
            ItemType::Article => Self::new(palette, sheet, (palette.bright, FILM_CONTRAST), sheet),
            ItemType::Book => {
                let depth = if item.state == ItemState::Done { 0.2 } else { 0.28 };
                let paper = palette.raised.mix(tone, depth + 0.07 * shade);
                Self::new(palette, paper, (palette.text, TITLE_CONTRAST), tone)
            }
        }
    }
}

fn letters(item: &Item) -> usize {
    item.title.bytes().map(usize::from).sum()
}

fn tone(palette: &Palette, item: &Item) -> Rgb {
    palette.lists[letters(item) % LIST_COLORS.len()]
}

pub fn full_stars(rating: Option<f64>) -> usize {
    rating.map_or(0, |rating| rating.round().clamp(0.0, 5.0) as usize)
}

pub fn stars(rating: f64) -> String {
    let full = full_stars(Some(rating));
    [["★"].repeat(full), ["☆"].repeat(STARS as usize - full)].concat().concat()
}

fn wrap(canvas: &Canvas<'_, '_>, text: &str, width: i32, most: i32) -> Vec<String> {
    const LEAST_PART: i32 = 4;
    let (width, most) = (width.max(1), most.max(1) as usize);
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut word = word.to_owned();
        loop {
            let line = lines.last_mut().expect("there is always a line");
            let used = if line.is_empty() { 0 } else { canvas.width_of(line) + 1 };
            if used + canvas.width_of(&word) <= width {
                if used > 0 {
                    line.push(' ');
                }
                line.push_str(&word);
                break;
            }
            let is_too_long = canvas.width_of(&word) > width;
            let room = width - used - 1;
            if is_too_long && (used == 0 || room >= LEAST_PART) && room > 0 {
                let mut part = String::new();
                for character in word.chars() {
                    part.push(character);
                    if canvas.width_of(&part) > room {
                        part.pop();
                        break;
                    }
                }
                if part.is_empty() {
                    break;
                }
                word = word[part.len()..].to_owned();
                if used > 0 {
                    line.push(' ');
                }
                line.push_str(&part);
                line.push('-');
            } else if used == 0 {
                line.push_str(&canvas.fit(&word, width));
                break;
            }
            lines.push(String::new());
        }
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            while canvas.width_of(last) >= width {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

fn wrap_beside_ribbon(
    canvas: &Canvas<'_, '_>,
    title: &str,
    (width, beside_ribbon): (i32, i32),
    most: i32,
) -> (i32, Vec<String>) {
    let lines = wrap(canvas, title, width, most);
    if canvas.width_of(&lines[0]) <= beside_ribbon {
        return (0, lines);
    }
    let is_whole = |lines: &[String]| !lines.iter().any(|line| line.ends_with('…'));
    let below = wrap(canvas, title, width, most - 1);
    if most > 1 && (is_whole(&below) || !is_whole(&lines)) {
        return (1, below);
    }
    (0, wrap(canvas, title, beside_ribbon, most))
}

fn last_name(name: &str) -> Option<String> {
    let mut words = name.split_whitespace().rev();
    let last = words.next()?;
    let before = words.next().filter(|word| PARTS_OF_NAMES.contains(&word.to_lowercase().as_str()));
    Some(before.map_or(last.to_owned(), |before| format!("{before} {last}")))
}

fn names_on_cover(item: &Item) -> Option<String> {
    let by = item.by.as_deref()?.replace(" and ", ",").replace('&', ",");
    let names: Vec<String> = by.split(',').filter_map(last_name).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn paint_foot(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), width: i32, item: &Item, look: &Look) {
    if let Some(rating) = item.rating {
        canvas.text(x, y, &stars(rating), Ink::new(look.stars));
    } else if let Some(name) = names_on_cover(item) {
        canvas.text(x, y, &canvas.fit(&name, width), Ink::new(look.aside));
    }
}

fn paint_title(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), lines: &[String], ink: Ink) {
    for (row, line) in lines.iter().enumerate() {
        canvas.text(x, y + row as i32, line, ink);
    }
}

fn paint_book(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item) {
    let look = Look::standing(&canvas.palette, item);
    let alarm = canvas.palette.alarm;
    let (width, halves) = (area.width, area.height * 2);
    let is_low = area.height < 8;
    let room = if is_low { area.height - 2 } else { area.height - 3 };
    let is_now = item.state == ItemState::Now;
    let beside_ribbon = if is_now { width - 5 } else { width - 3 };
    let (shift, lines) = wrap_beside_ribbon(canvas, &item.title, (width - 3, beside_ribbon), room);
    let top = 1 + shift;
    let end = top + lines.len() as i32;
    let foot = area.height - if is_low { 1 } else { 2 };
    let mut cover = Mosaic::new(width, area.height, look.paper);
    cover.fill((0, 1), (0, halves), look.hinge);
    match letters(item) % 3 {
        0 => cover.fill((1, width), (0, 1), look.strong),
        1 if !is_low && end + 1 < foot => {
            cover.fill((2, width - 3), (end * 2 + 1, end * 2 + 2), look.strong);
        }
        2 if !is_low => cover.fill((1, width), (halves - 1, halves), look.strong),
        _ => {}
    }
    if is_now {
        cover.fill((width - 2, 1), (0, RIBBON), alarm);
    }
    cover.paint(canvas, area, 0);
    paint_title(canvas, (area.x + 2, area.y + top), &lines, Ink::new(look.ink).bold());
    if end <= foot {
        paint_foot(canvas, (area.x + 2, area.y + foot), width - 2, item, &look);
    }
}

fn paint_film(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item) {
    let palette = canvas.palette;
    let look = Look::standing(&palette, item);
    let Materials { film, hole, .. } = Materials::of(&palette);
    let (width, halves) = (area.width, area.height * 2);
    let is_now = item.state == ItemState::Now;
    let first = if area.height > 6 { 2 } else { 1 };
    let foot = area.height - 2;
    let has_foot = item.rating.is_some() || item.by.is_some();
    let room = foot - first + i32::from(!has_foot);
    let lines = wrap(canvas, &item.title, width - 4 - 2 * i32::from(is_now), room);
    let mut frame = Mosaic::new(width, area.height, film);
    frame.fill((1, width - 2), (2, halves - 2), look.paper);
    for x in (1..width - 1).step_by(2) {
        frame.fill((x, 1), (0, 1), hole);
        frame.fill((x, 1), (halves - 1, halves), hole);
    }
    if is_now {
        frame.fill((width - 3, 1), (2, 2 + RIBBON), palette.alarm);
    }
    frame.paint(canvas, area, 0);
    paint_title(canvas, (area.x + 2, area.y + first), &lines, Ink::new(look.ink).bold());
    if first + lines.len() as i32 <= foot {
        paint_foot(canvas, (area.x + 2, area.y + foot), width - 4, item, &look);
    }
}

fn paint_article(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item) {
    let palette = canvas.palette;
    let look = Look::standing(&palette, item);
    let width = area.width;
    let is_now = item.state == ItemState::Now;
    let fold = look.paper.mix(if palette.is_dark() { palette.base } else { palette.muted }, 0.45);
    let mut sheet = Mosaic::new(width, area.height, look.paper);
    sheet.fill((width - 2, 2), (0, 2), palette.raised);
    sheet.fill((width - 2, 1), (1, 2), fold);
    if is_now {
        sheet.fill((width - 4, 1), (0, RIBBON), palette.alarm);
    }
    sheet.paint(canvas, area, 0);
    let rated = i32::from(item.rating.is_some());
    let beside_ribbon = if is_now { width - 6 } else { width - 2 };
    let room = area.height - 2 - rated;
    let (shift, lines) = wrap_beside_ribbon(canvas, &item.title, (width - 2, beside_ribbon), room);
    paint_title(canvas, (area.x + 1, area.y + 1 + shift), &lines, Ink::new(look.ink));
    if item.rating.is_some() {
        paint_foot(canvas, (area.x + 1, area.bottom() - 1), width - 2, item, &look);
    }
    let faint = Ink::new(look.paper.mix(look.ink, 0.3));
    let last = area.bottom() - 2 - rated;
    for y in area.y + 2 + shift + lines.len() as i32..=last {
        let length = if y < last { width - 3 } else { (width - 3) / 2 };
        canvas.text(area.x + 1, y, &"─".repeat(length as usize), faint);
    }
}

pub fn paint_standing(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item) {
    match item.item_type {
        ItemType::Book => paint_book(canvas, area, item),
        ItemType::Film => paint_film(canvas, area, item),
        ItemType::Article => paint_article(canvas, area, item),
    }
}

pub fn paint_frame(canvas: &mut Canvas<'_, '_>, area: Area) {
    let ink = Ink::new(canvas.palette.accent);
    canvas.text(area.x - 1, area.y - 1, "▗", ink);
    canvas.text(area.x, area.y - 1, &"▄".repeat(area.width as usize), ink);
    canvas.text(area.right(), area.y - 1, "▖", ink);
    for y in area.y..area.bottom() {
        canvas.text(area.x - 1, y, "▐", ink);
        canvas.text(area.right(), y, "▌", ink);
    }
}

pub fn paint_lying(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item, is_selected: bool) {
    let palette = canvas.palette;
    let look = Look::lying(&palette, item, is_selected);
    let seed = letters(item);
    let has_stars = item.rating.is_some() && area.width > AROUND_A_RATED_TITLE;
    let around = if has_stars { AROUND_A_RATED_TITLE } else { AROUND_A_TITLE };
    let shift = seed as i32 % 2;
    let ragged = area.width - (seed / 2 % RAGGED_ENDS) as i32;
    let whole = canvas.width_of(&item.title) + AROUND_A_TITLE;
    let end = if has_stars { ragged } else { ragged.max(whole.min(area.width)) };
    let slab = Area::new(area.x + shift, area.y, end - shift, 1);
    canvas.fill(slab, look.paper);
    let ends = [slab.x, slab.right() - 1];
    match item.item_type {
        ItemType::Film if !is_selected => {
            let Materials { film, hole, .. } = Materials::of(&palette);
            for x in ends {
                canvas.halves(Area::new(x, slab.y, 1, 1), (film, hole));
            }
        }
        ItemType::Article => {}
        _ => {
            canvas.fill(Area::new(ends[0], slab.y, 1, 1), look.hinge);
            canvas.fill(Area::new(ends[1], slab.y, 1, 1), look.strong);
        }
    }
    if item.state == ItemState::Now {
        canvas.fill(Area::new(ends[1], slab.y, 1, 1), palette.alarm);
    }
    let x = area.x + TITLE_AT;
    let room = if has_stars { area.width - around } else { slab.right() - 2 - x };
    let is_bold = is_selected || item.state == ItemState::Now;
    let ink = if is_bold { Ink::new(look.ink).bold() } else { Ink::new(look.ink) };
    canvas.text(x, slab.y, &canvas.fit(&item.title, room), ink);
    if let Some(rating) = item.rating.filter(|_| has_stars) {
        canvas.text(area.right() - AFTER_STARS - STARS, slab.y, &stars(rating), Ink::new(look.stars));
    }
    if is_selected {
        let ink = Ink::new(palette.accent);
        canvas.text(slab.x - 1, slab.y, "▐", ink);
        canvas.text(slab.right(), slab.y, "▌", ink);
    }
}

pub fn paint_empty_place(canvas: &mut Canvas<'_, '_>, area: Area, text: &str) {
    let palette = canvas.palette;
    let ink = Ink::new(palette.muted);
    if area.height < 4 {
        canvas.text(area.x, area.bottom() - 1, &format!("+ {text}"), ink);
        return;
    }
    let line = "╌".repeat(area.width as usize - 2);
    canvas.text(area.x, area.y, &format!("╭{line}╮"), ink);
    canvas.text(area.x, area.bottom() - 1, &format!("╰{line}╯"), ink);
    for y in area.y + 1..area.bottom() - 1 {
        canvas.text(area.x, y, "┆", ink);
        canvas.text(area.right() - 1, y, "┆", ink);
    }
    let middle = area.bottom() - (area.height + 1) / 2 - 1;
    canvas.text(area.x + (area.width - 1) / 2, middle, "+", Ink::new(palette.accent).bold());
    canvas.centered(area, middle + 1, text, ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const LIGHT: &str = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\n\
        red = \"#d20f39\"\nyellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";

    fn item(item_type: ItemType, state: ItemState, title: String) -> Item {
        Item {
            reference: String::new(),
            item_type,
            title,
            state,
            added: date(2026, 12, 1),
            by: None,
            link: None,
            why: None,
            takeaway: None,
            rating: Some(4.0),
            finished: None,
        }
    }

    #[test]
    fn every_title_author_and_rating_is_readable_on_its_paper_in_both_themes() {
        for palette in [Palette::default(), Palette::from_colors(LIGHT).unwrap()] {
            for item_type in [ItemType::Book, ItemType::Film, ItemType::Article] {
                for state in [ItemState::Now, ItemState::Want, ItemState::Done] {
                    for number in 0..24 {
                        let item = item(item_type, state, "a".repeat(number));
                        for look in [
                            Look::standing(&palette, &item),
                            Look::lying(&palette, &item, false),
                            Look::lying(&palette, &item, true),
                        ] {
                            for ink in [look.ink, look.aside, look.stars] {
                                assert!(ink.contrast(look.paper) >= LEAST_CONTRAST, "{item:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_cover_shows_the_whole_last_name_of_every_author() {
        let by = |name: &str| Item {
            by: Some(name.to_owned()),
            ..item(ItemType::Book, ItemState::Want, String::new())
        };
        let shown = |name| names_on_cover(&by(name)).unwrap_or_default();
        assert_eq!([shown("Frank Herbert"), shown("Ursula K. Le Guin")], ["Herbert", "Le Guin"]);
        assert_eq!([shown("Plato"), shown("  ")], ["Plato", ""]);
        assert_eq!(
            [shown("Andrew Hunt and David Thomas"), shown("Ann Lee & Bo Li")],
            ["Hunt, Thomas", "Lee, Li"]
        );
    }

    #[test]
    fn a_rating_is_five_stars_whatever_was_saved() {
        assert_eq!(["★★★★★", "★★★★☆", "☆☆☆☆☆"], [stars(9.0), stars(3.6), stars(-1.0)]);
        assert_eq!((full_stars(None), full_stars(Some(5.0))), (0, 5));
    }
}
