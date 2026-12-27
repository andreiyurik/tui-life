use crate::calendar::WaitingRow;
use crate::canvas::{Area, Canvas, Ink};
use crate::details::settled;
use crate::keys::Act;
use crate::pages::tasks::{box_of, mark_of, paint_ends, paint_row, when_shown};
use crate::panel::card;
use crate::screen::{Hit, Screen};
use crate::tasks::Column;
use crate::timegrid::Place;

const TOP: i32 = 2;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_alone: bool) {
    let palette = canvas.palette;
    let page = &screen.calendar;
    let mut inner = Area::new(area.x + 2, area.y, area.width - 4, area.height);
    if is_alone {
        card(canvas, area);
        inner = Area::new(area.x + 3, area.y + 1, area.width - 6, area.height - 2);
    }
    let is_target =
        page.draft.as_ref().is_some_and(|draft| draft.is_held() && draft.over == Some(Place::ToPlan));
    if is_target {
        canvas.fill(area, palette.base.mix(palette.accent, 0.3));
    }
    let color = if page.column == Column::Lists { palette.accent } else { palette.bright };
    let mut x = inner.x;
    if is_alone {
        x = canvas.text(x, inner.y, "‹ ", Ink::new(palette.muted));
    }
    x = canvas.text(x, inner.y, "To plan", Ink::new(color).bold());
    let count = screen.waiting_count();
    if count > 0 {
        canvas.text(x + 2, inner.y, &count.to_string(), Ink::new(palette.muted));
    }
    let start = canvas.right(inner.right(), inner.y, "×", Ink::new(palette.muted));
    screen.mark(Area::new(start - 1, inner.y, 3, 1), Hit::Act(Act::ToPlan));
    if is_alone {
        screen.mark(Area::new(inner.x, inner.y, start - inner.x - 2, 1), Hit::Column(Column::Tasks));
    }
    let list = Area::new(inner.x, inner.y + TOP, inner.width, inner.height - TOP);
    if page.waiting.is_empty() {
        let texts = ["Every task has a day.", "Drag one here", "to take its day away."];
        for (index, text) in texts.iter().enumerate() {
            let color = if index == 0 { palette.text } else { palette.muted };
            let y = list.y + 1 + index as i32;
            if y < list.bottom() {
                canvas.text(list.x, y, &canvas.fit(text, list.width), Ink::new(color));
            }
        }
    }
    paint_rows(canvas, list, screen);
    screen.mark(area, Hit::Place(Place::ToPlan));
    screen.mark(area, Hit::Column(Column::Lists));
}

fn paint_rows(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let page = &screen.calendar;
    let chosen = page.waiting_at();
    let at = page.waiting.iter().position(|row| Some(&row.id()) == chosen);
    let at = at.map(|at| (at as i32, at as i32 + 1));
    let total = page.waiting.len() as i32;
    let offset = settled(&page.scrolls[Column::Lists as usize], area.height, total, at);
    for (y, row) in (area.y..area.bottom()).zip(page.waiting.iter().skip(offset as usize)) {
        let line = Area::new(area.x, y, area.width, 1);
        let id = row.id();
        paint_row(canvas, line, screen, Column::Lists, Some(&id) == chosen);
        match row {
            WaitingRow::List { filter, title, count, is_folded } => {
                let (_, color) = mark_of(filter, palette, screen);
                canvas.text(line.x, y, if *is_folded { "▸" } else { "▾" }, Ink::new(palette.muted));
                let end = canvas.right(line.right(), y, &count.to_string(), Ink::new(palette.muted)) - 1;
                let title = canvas.fit(title, end - line.x - 3);
                canvas.text(line.x + 2, y, &title, Ink::new(color).bold());
            }
            WaitingRow::Task(entry) => {
                let (mark, ink) = box_of(palette, entry, false);
                canvas.text(line.x + 2, y, mark, ink);
                screen.mark(Area::new(line.x + 1, y, 3, 1), Hit::Box(entry.reference.clone()));
                let x = line.x + 4;
                let mut end = line.right();
                if let Some((when, is_late)) = when_shown(entry, screen, None)
                    && canvas.width_of(&when) + 2 + canvas.width_of(&entry.text).min(12) <= end - x
                {
                    let color = if is_late { palette.warn } else { palette.cool };
                    end = canvas.right(end, y, &when, Ink::new(color)) - 2;
                }
                canvas.text(x, y, &canvas.fit(&entry.text, end - x), Ink::new(palette.text));
            }
        }
        screen.mark_row(Area::new(line.x - 2, y, line.width + 4, 1), id);
    }
    paint_ends(canvas, area, offset, total);
}
