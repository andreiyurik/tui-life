use crate::canvas::{Area, Canvas, Ink};
use crate::panel::wrapped;
use crate::preview::{Preview, Sheet};
use crate::screen::counted;

const WIDEST_COLUMN: i32 = 28;
const BETWEEN_COLUMNS: i32 = 2;
const HEADING_ROWS: i32 = 2;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, shown: Option<&Preview>, from: (usize, usize)) {
    if area.height < 1 {
        return;
    }
    let muted = Ink::new(canvas.palette.muted);
    match shown {
        None => {
            canvas.text(area.x, area.y, "looking…", muted);
        }
        Some(Preview::Picture(_)) => {}
        Some(Preview::Sheet(sheet)) => paint_sheet(canvas, area, sheet, from),
        Some(Preview::Text(lines)) => paint_text(canvas, area, lines, from.0),
        Some(Preview::Nothing(why)) => {
            for (y, line) in (area.y..area.bottom()).zip(wrapped(canvas, why, area.width)) {
                canvas.text(area.x, y, &line, muted);
            }
        }
    }
}

fn is_a_number(cell: &str) -> bool {
    let digits = cell.trim_matches(|letter: char| " %$€₽£+-−".contains(letter));
    digits.starts_with(|letter: char| letter.is_ascii_digit())
        && digits.chars().all(|letter| letter.is_ascii_digit() || " .,\u{a0}".contains(letter))
}

struct Column {
    at: usize,
    width: i32,
    is_numbers: bool,
}

fn columns(canvas: &Canvas<'_, '_>, sheet: &Sheet, first: usize, room: i32) -> Vec<Column> {
    let mut columns: Vec<Column> = Vec::new();
    let mut left = room;
    for at in first..sheet.all_columns {
        let cells = || sheet.rows.iter().filter_map(|row| row.get(at)).filter(|cell| !cell.is_empty());
        let Some(widest) = cells().map(|cell| canvas.width_of(cell)).max() else { continue };
        let below = || cells().skip(1);
        let is_numbers = below().next().is_some() && below().all(|cell| is_a_number(cell));
        let width = widest.min(WIDEST_COLUMN);
        if left < width.min(6) {
            break;
        }
        columns.push(Column { at, width: width.min(left), is_numbers });
        left -= width + BETWEEN_COLUMNS;
    }
    columns
}

fn paint_sheet(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    sheet: &Sheet,
    (from_row, from_column): (usize, usize),
) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let Some((heading, rows)) = sheet.rows.split_first() else {
        canvas.text(area.x, area.y, "The table is empty", muted);
        return;
    };
    let columns = columns(canvas, sheet, from_column, area.width);
    let mut paint_line = |y: i32, cells: &[String], ink: Ink| {
        let mut x = area.x;
        for column in &columns {
            let text = canvas.fit(cells.get(column.at).map_or("", String::as_str), column.width);
            if column.is_numbers {
                canvas.right(x + column.width, y, &text, ink);
            } else {
                canvas.text(x, y, &text, ink);
            }
            x += column.width + BETWEEN_COLUMNS;
        }
        x - BETWEEN_COLUMNS - area.x
    };
    let width = paint_line(area.y, heading, Ink::new(palette.bright).bold());
    let last = area.bottom() - 2;
    for (y, row) in (area.y + HEADING_ROWS..last).zip(rows.iter().skip(from_row)) {
        paint_line(y, row, Ink::new(palette.text));
    }
    let line = "─".repeat(width.clamp(0, area.width) as usize);
    canvas.text(area.x, area.y + 1, &line, Ink::new(palette.raised.mix(palette.text, 0.25)));
    if area.height > HEADING_ROWS + 2 {
        canvas.text(area.x, area.bottom() - 1, &canvas.fit(&size_told(sheet), area.width), muted);
    }
}

fn size_told(sheet: &Sheet) -> String {
    let rows = counted(sheet.all_rows.saturating_sub(1), "row");
    let more = if sheet.has_more { "more than " } else { "" };
    let mut told = format!("{more}{rows}, {}", counted(sheet.all_columns, "column"));
    if let Some(name) = &sheet.name {
        told.push_str(&format!("  ·  {name}"));
    }
    if sheet.others > 0 {
        told.push_str(&format!(" and {}", counted(sheet.others, "more sheet")));
    }
    told
}

fn paint_text(canvas: &mut Canvas<'_, '_>, area: Area, lines: &[String], from: usize) {
    let palette = canvas.palette;
    let mut y = area.y;
    for line in lines.iter().skip(from) {
        let trimmed = line.trim_start();
        let indent = (canvas.width_of(line) - canvas.width_of(trimmed)).min(area.width / 2);
        let heading = trimmed.trim_start_matches('#');
        let is_heading = heading.len() < trimmed.len() && heading.starts_with(' ');
        let point = ["- ", "* ", "+ "].iter().find_map(|mark| trimmed.strip_prefix(mark));
        let (mark, text, ink) = match point {
            _ if is_heading => ("", heading.trim_start(), Ink::new(palette.bright).bold()),
            Some(text) => ("• ", text, Ink::new(palette.text)),
            None => ("", trimmed, Ink::new(palette.text)),
        };
        let x = area.x + indent + canvas.width_of(mark);
        if y < area.bottom() {
            canvas.text(area.x + indent, y, mark, Ink::new(palette.accent));
        }
        let parts = wrapped(canvas, text, area.right() - x);
        for part in &parts {
            if y >= area.bottom() {
                return;
            }
            canvas.text(x, y, part, ink);
            y += 1;
        }
        if parts.is_empty() {
            y += 1;
        }
    }
}
