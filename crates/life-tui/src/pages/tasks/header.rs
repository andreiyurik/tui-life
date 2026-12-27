use super::mark_of;
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::screen::{Hit, Screen};
use crate::tasks::Column;
use crate::theme::Rgb;
use life_core::arrange::{GroupKey, Grouping, Sorting};
use life_core::filter::Filter;
use life_core::views::TasksView;

const ROOM_BESIDE_THE_NAMES: i32 = 24;
const LEAST_TITLE: i32 = 14;

fn arranged(screen: &Screen) -> String {
    let arrangement = screen.tasks.arrangement(&screen.data.tasks);
    let sort = arrangement.sort.title().to_lowercase();
    let told = match (arrangement.group, arrangement.sort) {
        (Grouping::Matrix, Sorting::Hand) => return "rules".to_owned(),
        (Grouping::Matrix, _) => return format!("rules, by {sort}"),
        (Grouping::None, Sorting::Hand) => sort,
        (Grouping::None, _) => format!("by {sort}"),
        (group, Sorting::Hand) => format!("by {}", group.title().to_lowercase()),
        (group, sorting) if group.title() == sorting.title() => format!("by {sort}"),
        (group, _) => format!("by {}, then {sort}", group.title().to_lowercase()),
    };
    if screen.tasks.view() == TasksView::Timeline {
        return format!("{}, {told}", screen.tasks.views.timeline().scale.name());
    }
    told
}

fn left_out(screen: &Screen, (muted, warn): (Rgb, Rgb)) -> Option<(String, Rgb, Act)> {
    let (key, count) = screen.tasks.hidden.as_ref()?;
    Some(match key {
        GroupKey::Finished => (format!("{count} done"), muted, Act::Fold),
        GroupKey::Quarter(_) => (format!("{count} in no field"), warn, Act::Fold),
        _ => (format!("{count} to plan"), muted, Act::ToPlan),
    })
}

fn paint_names(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) -> i32 {
    let palette = canvas.palette;
    let shown = screen.tasks.view();
    if screen.tasks.which == Filter::Done {
        return line.right();
    }
    let names = TasksView::ALL.map(|view| (view, format!(" {} ", view.name())));
    let whole: i32 = names.iter().map(|(_, name)| canvas.width_of(name)).sum();
    let has_every_name = line.width >= whole + ROOM_BESIDE_THE_NAMES;
    let mut end = line.right();
    for (view, name) in names.iter().rev().filter(|(view, _)| has_every_name || *view == shown) {
        end -= canvas.width_of(name);
        let area = Area::new(end, line.y, canvas.width_of(name), 1);
        let ink = if *view == shown {
            canvas.fill(area, palette.selection);
            Ink::new(palette.accent).bold()
        } else {
            Ink::new(palette.muted)
        };
        canvas.text(end, line.y, name, ink);
        screen.mark(area, if has_every_name { Hit::TasksView(*view) } else { Hit::Act(Act::NextView) });
    }
    end
}

pub fn paint(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, has_lists_beside: bool) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let mut end = paint_names(canvas, line, screen) - 2;
    let mut x = line.x + 1;
    if !has_lists_beside {
        x = canvas.text(x, line.y, "‹ ", Ink::new(palette.muted));
    }
    let (mark, color) = mark_of(&page.which, palette, screen);
    if matches!(page.which, Filter::List(_) | Filter::Own(_)) {
        x = canvas.text(x, line.y, mark, Ink::new(color)) + 1;
    }
    let title = page.which.title(&screen.data.tasks);
    let needed = canvas.width_of(&title).min(LEAST_TITLE);
    let marked = page.marked_in_order().len();
    let (aside, ink, act) = match marked {
        0 => (arranged(screen), palette.muted, Act::Arrange),
        marked => (format!("{marked} marked"), palette.accent, Act::Close),
    };
    if x + needed + 3 + canvas.width_of(&aside) <= end {
        let start = canvas.right(end, line.y, &aside, Ink::new(ink));
        screen.mark(Area::new(start, line.y, end - start, 1), Hit::Act(act));
        end = start - 2;
    }
    let aside = left_out(screen, (palette.muted, palette.warn));
    let aside = aside.filter(|(text, ..)| x + needed + 2 + canvas.width_of(text) <= end);
    let room = aside.as_ref().map_or(end, |(text, ..)| end - canvas.width_of(text) - 2) - x;
    let color = if page.column == Column::Tasks { palette.accent } else { palette.bright };
    let after = canvas.text(x, line.y, &canvas.fit(&title, room), Ink::new(color).bold());
    screen.mark(Area::new(line.x, line.y, after - line.x, 1), Hit::Column(Column::Lists));
    if let Some((text, color, act)) = aside {
        let start = after + 2;
        let after = canvas.text(start, line.y, &text, Ink::new(color));
        screen.mark(Area::new(start, line.y, after - start, 1), Hit::Act(act));
    }
}
