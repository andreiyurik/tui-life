use super::{TWO_COLUMNS_FROM, side_by_side};
use crate::canvas::{Area, Canvas, Ink};
use crate::list::{self, Item as Line};
use crate::panel::{fact, panel, wrapped};
use crate::screen::{RowId, Screen};
use life_core::library::{Item, ItemState, ItemType};

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let library = &screen.data.library;
    if library.items.is_empty() {
        paint_start(canvas, area);
        return;
    }
    if area.width < TWO_COLUMNS_FROM {
        paint_list(canvas, area, screen);
        return;
    }
    let [left, right] = side_by_side(area, [56, 44]);
    paint_list(canvas, left, screen);
    let selected = match screen.selected() {
        Some(RowId::Item(reference)) => screen.item(reference),
        _ => None,
    };
    if let Some(item) = selected.or(library.items.first()) {
        paint_item(canvas, right, item);
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Library", "", false);
    let mut y = inner.y;
    for (label, text) in [
        ("Books", "Press a and type book Dune by Frank Herbert"),
        ("Films", "film Arrival"),
        ("Articles", "article https://doi.org/... then i to give it a title"),
        ("Space", "moves an item from want to now to done, and asks for one thing to remember"),
    ] {
        y = fact(canvas, inner, y, label, text) + 1;
    }
}

fn heading(item: &Item) -> &'static str {
    match (item.state, item.item_type) {
        (ItemState::Now, _) => "Now",
        (ItemState::Want, ItemType::Book) => "Books to read",
        (ItemState::Want, ItemType::Film) => "Films to watch",
        (ItemState::Want, ItemType::Article) => "Articles to read",
        (ItemState::Done, _) => "Finished",
    }
}

fn paint_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let library = &screen.data.library;
    let aside = format!("{} finished this year", library.finished_this_year);
    let inner = panel(canvas, area, "Library", &aside, true);
    let mut lines: Vec<Line<'_>> = Vec::new();
    let mut last = "";
    for item in &library.items {
        let heading = heading(item);
        if heading != last {
            if !lines.is_empty() {
                lines.push(Line::Gap);
            }
            lines.push(Line::Heading(heading.to_owned()));
            last = heading;
        }
        lines.push(Line::row(RowId::Item(item.reference.clone()), move |canvas, line| {
            paint_line(canvas, line, item);
        }));
    }
    list::paint(canvas, inner, screen, &lines);
}

fn stars(rating: f64) -> String {
    let full = rating.round().clamp(0.0, 5.0) as usize;
    [["★"].repeat(full), ["☆"].repeat(5 - full)].concat().join(" ")
}

fn paint_line(canvas: &mut Canvas<'_, '_>, line: Area, item: &Item) {
    let palette = canvas.palette;
    let (mark, color) = match item.state {
        ItemState::Now => ("▶", palette.accent),
        ItemState::Want => ("○", palette.muted),
        ItemState::Done => ("×", palette.good),
    };
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let mut end = line.right();
    if let Some(rating) = item.rating {
        end = canvas.right(end, line.y, &stars(rating), Ink::new(palette.warn)) - 2;
    }
    let x = line.x + 3;
    let ink = match item.state {
        ItemState::Now => Ink::new(palette.bright).bold(),
        ItemState::Want => Ink::new(palette.text),
        ItemState::Done => Ink::new(palette.muted),
    };
    let x = canvas.text(x, line.y, &canvas.fit(&item.title, end - x), ink) + 2;
    if let Some(by) = &item.by
        && x + canvas.width_of(by) <= end
    {
        canvas.text(x, line.y, by, Ink::new(palette.muted));
    }
}

fn paint_item(canvas: &mut Canvas<'_, '_>, area: Area, item: &Item) {
    let kind = match item.item_type {
        ItemType::Book => "Book",
        ItemType::Film => "Film",
        ItemType::Article => "Article",
    };
    let state = match item.state {
        ItemState::Want => "on your list",
        ItemState::Now => "in progress",
        ItemState::Done => "finished",
    };
    let inner = panel(canvas, area, kind, state, false);
    let palette = canvas.palette;
    let mut y = inner.y;
    for line in wrapped(canvas, &item.title, inner.width) {
        canvas.text(inner.x, y, &line, Ink::new(palette.bright).bold());
        y += 1;
    }
    if let Some(by) = &item.by {
        canvas.text(inner.x, y, &canvas.fit(by, inner.width), Ink::new(palette.muted));
        y += 1;
    }
    if let Some(rating) = item.rating {
        canvas.text(inner.x, y, &stars(rating), Ink::new(palette.warn));
        y += 1;
    }
    y += 1;
    y = fact(canvas, inner, y, "Why", item.why.as_deref().unwrap_or("Press i and write why you want it"));
    if item.state == ItemState::Done {
        let takeaway = item.takeaway.as_deref().unwrap_or("Press i and write one thing to remember");
        y = fact(canvas, inner, y, "Remember", takeaway);
    }
    if let Some(link) = &item.link {
        y = fact(canvas, inner, y, "Link", link);
    }
    y = fact(canvas, inner, y, "Added", &item.added.strftime("%-d %B %Y").to_string());
    if let Some(day) = item.finished {
        fact(canvas, inner, y, "Finished", &day.strftime("%-d %B %Y").to_string());
    }
}
