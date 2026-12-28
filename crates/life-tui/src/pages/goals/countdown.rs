use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{chip, placed};
use crate::habits::Shelf;
use crate::keys::Act;
use crate::list::{Item, shelf_item};
use crate::panel::{big_number, fact, panel};
use crate::screen::{Hit, RowId, Screen};
use life_core::countdown::{Countdown, CountdownType, Shown};
use life_core::money::capitalized;

pub fn items(screen: &Screen) -> Vec<Item<'_>> {
    let countdowns = &screen.data.countdowns;
    let mut items: Vec<Item<'_>> = countdowns.active.iter().map(item).collect();
    if countdowns.archived.is_empty() {
        return items;
    }
    let is_open = screen.habits.is_open(Shelf::Countdowns);
    if !items.is_empty() {
        items.push(Item::Gap);
    }
    let text = format!("{} archived", countdowns.archived.len());
    items.push(shelf_item(Shelf::Countdowns, text, is_open));
    items.extend(countdowns.archived.iter().filter(|_| is_open).map(item));
    items
}

fn item(countdown: &Countdown) -> Item<'_> {
    Item::row(RowId::Countdown(countdown.reference.clone()), move |canvas, line| {
        let palette = canvas.palette;
        let is_quiet = !countdown.is_active() || countdown.is_over();
        let (sign, color) = match () {
            () if is_quiet => ("◇", palette.muted),
            () if countdown.pinned => ("★", palette.accent),
            () => ("◆", palette.accent),
        };
        canvas.text(line.x, line.y, sign, Ink::new(color));
        let is_today = countdown.is_today() && !is_quiet;
        let when = Ink::new(if is_today { palette.accent } else { palette.muted });
        let end = canvas.right(line.right(), line.y, &countdown.when(), when) - 2;
        let title = canvas.fit(&countdown.label(), end - line.x - 3);
        canvas.text(
            line.x + 3,
            line.y,
            &title,
            Ink::new(if is_quiet { palette.muted } else { palette.text }),
        );
    })
}

fn beside_the_number(countdown: &Countdown) -> [String; 2] {
    let days = countdown.days_left.or(countdown.days_passed).unwrap_or_default();
    let count = if days == 1 { "day" } else { "days" };
    let first = match () {
        () if countdown.is_today() => countdown.label(),
        () if countdown.counts_up() && countdown.days_left.is_some() => format!("{count} until it starts"),
        () if countdown.counts_up() => count.to_owned(),
        () if countdown.is_over() => format!("{count} ago"),
        () => format!("{count} to go"),
    };
    [first, countdown.about()]
}

fn shown_told(countdown: &Countdown) -> String {
    match countdown.show {
        _ if !countdown.is_active() => "No, it is archived".to_owned(),
        _ if countdown.is_over() => "No longer, the day has passed".to_owned(),
        _ if countdown.pinned => "Always and first, it is pinned".to_owned(),
        Shown::Always => "Always".to_owned(),
        Shown::OnTheDay => "Only on the day".to_owned(),
        Shown::DaysBefore(1) => "From the day before".to_owned(),
        Shown::DaysBefore(days) => format!("From {days} days before"),
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, countdown: &Countdown) {
    let aside = match countdown.countdown_type {
        CountdownType::Day => "",
        other => other.name(),
    };
    let inner = panel(canvas, area, &countdown.title, aside, false);
    if inner.height < 1 {
        return;
    }
    let palette = canvas.palette;
    let days = countdown.days_left.or(countdown.days_passed).unwrap_or_default();
    let number = if countdown.is_today() { "TODAY".to_owned() } else { days.to_string() };
    let color = if countdown.is_over() { palette.muted } else { palette.accent };
    let after = big_number(canvas, inner.x, inner.y, &number, color, color.mix(palette.bright, 0.4)) + 3;
    for (row, (text, color)) in
        beside_the_number(countdown).into_iter().zip([palette.bright, palette.muted]).enumerate()
    {
        let text = canvas.fit(&text, inner.right() - after);
        canvas.text(after, inner.y + row as i32, &text, Ink::new(color));
    }
    let mut y = inner.y + 4;
    let label = countdown.label();
    if label != countdown.title && !countdown.is_today() {
        y = fact(canvas, inner, y, "Then", &label);
    }
    y = fact(canvas, inner, y, "Day", &countdown.day.told());
    if let Some(repeat) = &countdown.repeat {
        y = fact(canvas, inner, y, "Repeats", &capitalized(&repeat.told()));
    }
    y = fact(canvas, inner, y, "Cockpit", &shown_told(countdown));
    if !countdown.remind.is_empty() {
        let reminders: Vec<String> = countdown.remind.iter().map(|reminder| reminder.told()).collect();
        y = fact(canvas, inner, y, "Reminds", &reminders.join(", "));
    }
    let chips = vec![
        chip("!", if countdown.pinned { "not pinned" } else { "pin" }, Hit::Act(Act::Star)),
        chip("i", "edit", Hit::Act(Act::Edit)),
        chip("dd", "archive or remove", Hit::Act(Act::Drop)),
    ];
    for (row, line) in placed(canvas, chips, inner.width).into_iter().enumerate() {
        let y = y + 1 + row as i32;
        for (x, chip) in line.into_iter().filter(|_| y < inner.bottom()) {
            chip.paint(canvas, inner.x + x, y, screen);
        }
    }
}
