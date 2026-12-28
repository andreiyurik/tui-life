use crate::canvas::{Area, Canvas, Ink};
use crate::theme::Rgb;
use life_core::money::plain;
use rust_decimal::Decimal;

pub const PANEL_FRAME: i32 = 4;
const SIDE: i32 = 3;
pub const LABEL: i32 = 9;

pub fn card(canvas: &mut Canvas<'_, '_>, area: Area) {
    if area.height < 3 || area.width < 1 {
        return;
    }
    let raised = canvas.palette.raised;
    let width = area.width as usize;
    canvas.text(area.x, area.y, &"▄".repeat(width), Ink::new(raised));
    canvas.fill(Area::new(area.x, area.y + 1, area.width, area.height - 2), raised);
    canvas.text(area.x, area.bottom() - 1, &"▀".repeat(width), Ink::new(raised));
}

pub const fn inside(area: Area) -> Area {
    Area::new(area.x + SIDE, area.y + 3, area.width - 2 * SIDE, area.height - PANEL_FRAME)
}

pub fn panel(canvas: &mut Canvas<'_, '_>, area: Area, title: &str, aside: &str, is_active: bool) -> Area {
    card(canvas, area);
    let inner = inside(area);
    if area.height >= 3 {
        let palette = canvas.palette;
        let color = if is_active { palette.accent } else { palette.text };
        let title = canvas.fit(title, inner.width);
        let after = canvas.text(inner.x, area.y + 1, &title, Ink::new(color).bold());
        if after + 2 + canvas.width_of(aside) <= inner.right() {
            let start = inner.right() - canvas.width_of(aside);
            if is_active || aside.starts_with("press ") {
                canvas.hint(start, area.y + 1, aside, Ink::new(palette.muted));
            } else {
                canvas.text(start, area.y + 1, aside, Ink::new(palette.muted));
            }
        }
    }
    inner
}

pub fn big_number(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, text: &str, from: Rgb, to: Rgb) -> i32 {
    let Some(rows) = crate::bigtext::render(text) else {
        return canvas.text(x, y + 1, text, Ink::new(from).bold());
    };
    if let Some(above) = crate::bigtext::row_above(text) {
        canvas.gradient(x, y - 1, &above, from, to);
    }
    for (index, row) in rows.iter().enumerate() {
        canvas.gradient(x, y + index as i32, row, from, to);
    }
    x + rows[0].chars().count() as i32
}

pub fn fact(canvas: &mut Canvas<'_, '_>, area: Area, y: i32, label: &str, text: &str) -> i32 {
    let ink = Ink::new(canvas.palette.text);
    fact_in(canvas, area, y, label, (text, ink))
}

pub fn fact_or_hint(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    y: i32,
    label: &str,
    written: Option<&str>,
    hint: &str,
) -> i32 {
    match written {
        Some(text) => fact(canvas, area, y, label, text),
        None => told_fact(canvas, area, y, label, hint),
    }
}

pub fn told_fact(canvas: &mut Canvas<'_, '_>, area: Area, y: i32, label: &str, text: &str) -> i32 {
    let ink = Ink::new(canvas.palette.text);
    for (line, row) in wrapped(canvas, text, area.width - LABEL).iter().zip(y..area.bottom()) {
        canvas.hint(area.x + LABEL, row, line, ink);
    }
    fact_in(canvas, area, y, label, (text, ink))
}

pub fn fact_in(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    y: i32,
    label: &str,
    (text, ink): (&str, Ink),
) -> i32 {
    let palette = canvas.palette;
    let mut y = y;
    if y < area.bottom() {
        canvas.text(area.x, y, label, Ink::new(palette.muted));
    }
    for line in wrapped(canvas, text, area.width - LABEL) {
        if y < area.bottom() {
            canvas.text(area.x + LABEL, y, &line, ink);
        }
        y += 1;
    }
    y
}

pub fn wrapped(canvas: &Canvas<'_, '_>, text: &str, width: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if canvas.width_of(line) + 1 + canvas.width_of(word) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(canvas.fit(word, width)),
        }
    }
    lines
}

pub fn compact(amount: Decimal) -> String {
    let value = plain(amount);
    let size = value.abs();
    match size {
        _ if size >= 999_950.0 => format!("{:.1}m", value / 1_000_000.0),
        _ if size >= 99_950.0 => format!("{:.0}k", value / 1000.0),
        _ if size >= 1000.0 => format!("{:.1}k", value / 1000.0),
        _ => format!("{value:.0}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_amounts_become_short() {
        let shown = |amount: i64| compact(Decimal::from(amount));
        assert_eq!([shown(0), shown(950), shown(-12_430)], ["0", "950", "-12.4k"]);
        assert_eq!([shown(250_000), shown(1_240_000)], ["250k", "1.2m"]);
    }
}
