use super::pieces::{full_stars, paint_standing, stars};
use crate::bookcase::{Bookcase, OnLibrary, Rack, Thought};
use crate::canvas::{Area, Canvas, Ink};
use crate::panel::{LABEL, fact, fact_in, panel, wrapped};
use crate::screen::{Hit, Screen};
use crate::theme::Rgb;
use life_core::library::{Item, ItemState, ItemType};

const STATES: [(&str, ItemState); 3] =
    [("Want", ItemState::Want), ("Now", ItemState::Now), ("Finished", ItemState::Done)];
const STARS: u8 = 5;
const BUTTON_WIDTH: i32 = 10;

fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

fn written(item: &Item, thought: Thought) -> Option<&str> {
    thought.of(item).filter(|text| !text.is_empty())
}

fn asked(thought: Thought) -> &'static str {
    match thought {
        Thought::Why => "Press i and write why you want it",
        Thought::Takeaway => "Press i and write one thing to remember",
    }
}

fn paint_button(
    canvas: &mut Canvas<'_, '_>,
    screen: &Screen,
    area: Area,
    what: (&str, ItemState),
    is_on: bool,
) {
    let palette = canvas.palette;
    let (paper, ink) = if is_on {
        (palette.accent, Ink::new(palette.on(palette.accent)).bold())
    } else {
        (palette.raised.mix(palette.text, 0.1), Ink::new(palette.text))
    };
    canvas.fill(area, paper);
    canvas.text(area.x + 1, area.y, what.0, ink);
    screen.mark(area, Hit::Library(OnLibrary::Put(what.1)));
}

fn mark_stars(screen: &Screen, x: i32, y: i32, step: i32) {
    for star in 0..STARS {
        let area = Area::new(x + i32::from(star) * step, y, step, 1);
        screen.mark(area, Hit::Library(OnLibrary::Rate(star + 1)));
    }
}

fn paint_rating(canvas: &mut Canvas<'_, '_>, screen: &Screen, inner: Area, y: i32, item: &Item) {
    let palette = canvas.palette;
    canvas.text(inner.x, y, "Rating", Ink::new(palette.muted));
    let x = inner.x + LABEL;
    for star in 0..STARS {
        let is_full = usize::from(star) < full_stars(item.rating);
        let (mark, color): (&str, Rgb) = if is_full { ("★", palette.warn) } else { ("☆", palette.muted) };
        canvas.text(x + i32::from(star) * 2, y, mark, Ink::new(color));
    }
    mark_stars(screen, x, y, 2);
}

pub fn paint_details(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    bookcase: &Bookcase<'_>,
    item: &Item,
) {
    let kind = match item.item_type {
        ItemType::Book => "Book",
        ItemType::Film => "Film",
        ItemType::Article => "Article",
    };
    let inner = panel(canvas, area, kind, "", false);
    let palette = canvas.palette;
    let (width, height) = bookcase.sizes.of_one(item.item_type);
    let cover = Area::new(inner.x, inner.y, width, height);
    paint_standing(canvas, cover, item);
    for (index, what) in STATES.into_iter().enumerate() {
        let gap = (inner.width - width - BUTTON_WIDTH).clamp(0, 3);
        let button = Area::new(cover.right() + gap, inner.y + index as i32 * 2, BUTTON_WIDTH, 1);
        paint_button(canvas, screen, button, what, item.state == what.1);
    }
    let mut y = cover.bottom() + 1;
    for line in wrapped(canvas, &item.title, inner.width) {
        if y < inner.bottom() {
            canvas.text(inner.x, y, &line, Ink::new(palette.bright).bold());
        }
        y += 1;
    }
    let (by, ink) = match &item.by {
        Some(by) => (by.as_str(), Ink::new(palette.muted)),
        None => ("no author", Ink::new(palette.muted).italic()),
    };
    if y < inner.bottom() {
        canvas.text(inner.x, y, &canvas.fit(by, inner.width), ink);
    }
    y += 2;
    if y < inner.bottom() {
        paint_rating(canvas, screen, inner, y, item);
    }
    y += 2;
    let thoughts: &[(&str, Thought)] = if item.state == ItemState::Done {
        &[("Remember", Thought::Takeaway), ("Why", Thought::Why)]
    } else if written(item, Thought::Takeaway).is_some() {
        &[("Why", Thought::Why), ("Remember", Thought::Takeaway)]
    } else {
        &[("Why", Thought::Why)]
    };
    for &(label, thought) in thoughts {
        let start = y;
        let told = match written(item, thought) {
            Some(text) => (text, Ink::new(palette.text)),
            None => (asked(thought), Ink::new(palette.muted)),
        };
        y = fact_in(canvas, inner, y, label, told);
        let lines = y.min(inner.bottom()) - start;
        if lines > 0 {
            let place = Area::new(inner.x, start, inner.width, lines);
            screen.mark(place, Hit::Library(OnLibrary::Write(thought)));
        }
        y += 1;
    }
    if let Some(link) = item.link.as_deref().filter(|_| y < inner.bottom()) {
        let color = if is_web(link) { palette.accent } else { palette.text };
        let shown = canvas.fit(link, inner.width - LABEL);
        fact_in(canvas, inner, y, "Link", (&shown, Ink::new(color)));
        if is_web(link) {
            screen.mark(Area::new(inner.x, y, inner.width, 1), Hit::Library(OnLibrary::OpenLink));
        }
        y += 2;
    }
    let day = |day: jiff::civil::Date| day.strftime("%-d %B %Y").to_string();
    y = fact(canvas, inner, y, "Added", &day(item.added));
    if let Some(finished) = item.finished {
        fact(canvas, inner, y, "Finished", &day(finished));
    }
}

fn paint_hidden_racks(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    bookcase: &Bookcase<'_>,
) -> i32 {
    let told = |rack: &Rack<'_>, sign: &str| {
        (format!("{} {} {sign}", rack.title(), rack.items.len()), OnLibrary::Reveal(rack.rack_type))
    };
    let below = bookcase.rack_below().map(|rack| told(rack, "↓"));
    let above = bookcase.rack_above().map(|rack| told(rack, "↑"));
    let mut end = area.right();
    for (text, what) in below.into_iter().chain(above) {
        let start = end - canvas.width_of(&text);
        if start < area.x {
            break;
        }
        canvas.text(start, area.y, &text, Ink::new(canvas.palette.accent));
        screen.mark(Area::new(start, area.y, end - start, 1), Hit::Library(what));
        end = start - 3;
    }
    end
}

pub fn paint_caption(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    bookcase: &Bookcase<'_>,
    item: Option<&Item>,
) {
    let palette = canvas.palette;
    let second = Area::new(area.x, area.y + 1, area.width, 1);
    let end = paint_hidden_racks(canvas, second, screen, bookcase);
    let Some(item) = item else {
        let text = canvas.fit("Press a and type: book Dune by Frank Herbert", area.width);
        canvas.hint(area.x, area.y, &text, Ink::new(palette.text));
        let text = canvas.fit("Or click an empty place", end - area.x);
        canvas.text(second.x, second.y, &text, Ink::new(palette.muted));
        return;
    };
    let mut right = area.right();
    for what in STATES.into_iter().rev() {
        let width = canvas.width_of(what.0) + 2;
        if right - width < area.x + area.width / 2 {
            break;
        }
        right -= width;
        paint_button(canvas, screen, Area::new(right, area.y, width, 1), what, item.state == what.1);
        right -= 1;
    }
    let title = canvas.fit(&item.title, right - 1 - area.x);
    let x = canvas.text(area.x, area.y, &title, Ink::new(palette.bright).bold()) + 2;
    if let Some(by) = &item.by
        && right - 1 - x > 4
    {
        canvas.text(x, area.y, &canvas.fit(by, right - 1 - x), Ink::new(palette.muted));
    }
    let mut x = second.x;
    if item.state == ItemState::Done || item.rating.is_some() {
        let color = if item.rating.is_some() { palette.warn } else { palette.muted };
        mark_stars(screen, x, second.y, 1);
        x = canvas.text(x, second.y, &stars(item.rating.unwrap_or_default()), Ink::new(color)) + 2;
    }
    let is_done = item.state == ItemState::Done;
    let first = if is_done { Thought::Takeaway } else { Thought::Why };
    let (text, color) = match written(item, first) {
        Some(text) => (text, palette.text),
        None => (asked(first), palette.muted),
    };
    let end = canvas.text(x, second.y, &canvas.fit(text, end - x), Ink::new(color));
    screen.mark(Area::new(x, second.y, end - x, 1), Hit::Library(OnLibrary::Write(first)));
}
