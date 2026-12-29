use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{chip, placed};
use crate::panel::wrapped;
use crate::screen::{Hit, Screen};
use life_core::health::Alarm;

const WIDTH: i32 = 72;
const SIDE: i32 = 3;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(alarm) = screen.alarm else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let width = WIDTH.min(area.width);
    let room = width - 2 * SIDE;
    let parts = [Alarm::AGAIN, Alarm::SIGNS, Alarm::OTHERWISE].map(|text| wrapped(canvas, text, room));
    let chips = [("Enter", "type the second one", true), ("Esc", "saved, close", false)];
    let chips = chips.map(|(key, name, is_again)| chip(key, name, Hit::Alarm(is_again)));
    let chips = placed(canvas, chips.into(), room);
    let words: i32 = parts.iter().map(|part| part.len() as i32).sum();
    let needs = words + chips.len() as i32;
    let gaps = if needs + 8 <= area.height { 1 } else { 0 };
    let height = (needs + 3 + 5 * gaps).min(area.height);
    let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
    let paper = palette.raised.mix(palette.text, 0.08);
    canvas.fill(window, paper);
    let (x, mut y) = (window.x + SIDE, window.y + 1);
    canvas.text(x, y, &alarm.title(), Ink::new(palette.warn.legible_on(paper, 4.5)).bold());
    y += 1 + gaps;
    for part in parts {
        for line in part {
            canvas.text(x, y, &line, Ink::new(palette.bright));
            y += 1;
        }
        y += gaps;
    }
    for row in chips {
        for (across, chip) in row {
            chip.paint(canvas, x + across, y, screen);
        }
        y += 1;
    }
}
