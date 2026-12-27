use crate::canvas::{Area, Canvas, Ink};
use crate::theme::Rgb;
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::money::{MonthFlow, plain};
use life_core::series::{Point, days_between};

const DOTS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
const DASH_ON: i32 = 2;
const DASH_LENGTH: i32 = 5;
const RIDGE: f32 = 0.78;
const BODY_LOW: f32 = 0.07;
const BODY_HIGH: f32 = 0.34;
const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

struct Dots {
    columns: i32,
    rows: i32,
    cells: Vec<u8>,
}

impl Dots {
    fn new(area: Area) -> Self {
        let (columns, rows) = (area.width.max(1), area.height.max(1));
        Self { columns, rows, cells: vec![0; (columns * rows) as usize] }
    }

    fn set(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && x < self.columns * 2 && y < self.rows * 4 {
            let cell = (y / 4 * self.columns + x / 2) as usize;
            self.cells[cell] |= DOTS[(y % 4) as usize][(x % 2) as usize];
        }
    }

    fn line(&mut self, from: (f64, f64), to: (f64, f64), shown: impl Fn(i32) -> bool) {
        let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).ceil().max(1.0) as i32;
        for step in 0..=steps {
            let along = f64::from(step) / f64::from(steps);
            let x = (from.0 + (to.0 - from.0) * along).round() as i32;
            if shown(x) {
                self.set(x, (from.1 + (to.1 - from.1) * along).round() as i32);
            }
        }
    }

    fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area, ink: Ink) {
        for (index, bits) in self.cells.iter().enumerate().filter(|(_, bits)| **bits != 0) {
            let (column, row) = (index as i32 % self.columns, index as i32 / self.columns);
            let symbol = char::from_u32(0x2800 + u32::from(*bits)).unwrap_or(' ');
            canvas.text(area.x + column, area.y + row, symbol.encode_utf8(&mut [0; 4]), ink);
        }
    }
}

pub struct Plot<'a> {
    pub points: &'a [Point],
    pub from: Date,
    pub to: Date,
    pub guide: Option<[Point; 2]>,
    pub level: Option<f64>,
    pub color: Rgb,
}

impl Plot<'_> {
    pub fn range(&self) -> (f64, f64) {
        let shown = self.points.iter().filter(|(day, _)| *day >= self.from && *day <= self.to);
        let guide = self.guide.iter().flatten();
        let values = shown.chain(guide).map(|(_, value)| *value).chain(self.level);
        let (low, high) =
            values.fold((f64::MAX, f64::MIN), |(low, high), value| (low.min(value), high.max(value)));
        match high - low {
            _ if low > high => (0.0, 1.0),
            spread if spread < f64::EPSILON => (low - 1.0, high + 1.0),
            _ => (low, high),
        }
    }
}

pub fn trend(canvas: &mut Canvas<'_, '_>, area: Area, plot: &Plot<'_>) {
    if area.width < 2 || area.height < 1 {
        return;
    }
    let (low, high) = plot.range();
    let days = days_between(plot.from, plot.to).max(1) as f64;
    let along = |day: Date| days_between(plot.from, day) as f64 / days;
    let tops = column_tops(area, plot, &|day| along(day) * f64::from(area.width - 1), (low, high));
    paint_body(canvas, area, &tops, plot.color);

    let (last_x, last_y) = (f64::from(area.width * 2 - 1), f64::from(area.height * 4 - 1));
    let place = |(day, value): Point| (along(day) * last_x, (high - value) / (high - low) * last_y);
    let mut dashes = Dots::new(area);
    let level = plot.level.map(|value| [(plot.from, value), (plot.to, value)]);
    for [start, end] in plot.guide.iter().chain(&level) {
        dashes.line(place(*start), place(*end), |x| x % DASH_LENGTH < DASH_ON);
    }
    dashes.paint(canvas, area, Ink::new(canvas.palette.muted));

    paint_ridge(canvas, area, &tops, plot.color);
}

fn column_tops(
    area: Area,
    plot: &Plot<'_>,
    column_of: &dyn Fn(Date) -> f64,
    (low, high): (f64, f64),
) -> Vec<Option<i32>> {
    let shown: Vec<(f64, f64)> = plot
        .points
        .iter()
        .filter(|(day, _)| *day >= plot.from && *day <= plot.to)
        .map(|(day, value)| (column_of(*day), *value))
        .collect();
    let value_at = |x: f64| -> Option<f64> {
        let next = shown.partition_point(|(place, _)| *place < x);
        match (next.checked_sub(1).map(|index| shown[index]), shown.get(next)) {
            (Some(before), Some(after)) => {
                Some(before.1 + (after.1 - before.1) * (x - before.0) / (after.0 - before.0))
            }
            (None, Some(first)) if first.0 - x < 1.0 => Some(first.1),
            (Some(last), None) if x - last.0 < 1.0 => Some(last.1),
            _ => None,
        }
    };
    let steps = f64::from(area.height * 8 - 1);
    (0..area.width)
        .map(|column| value_at(f64::from(column)))
        .map(|value| value.map(|value| 1 + ((value - low) / (high - low) * steps).round() as i32))
        .collect()
}

fn body_shade(canvas: &Canvas<'_, '_>, area: Area, row: i32, color: Rgb) -> Rgb {
    let height = row as f32 / area.height as f32;
    canvas.palette.raised.mix(color, BODY_LOW + (BODY_HIGH - BODY_LOW) * height)
}

fn paint_body(canvas: &mut Canvas<'_, '_>, area: Area, tops: &[Option<i32>], color: Rgb) {
    for (column, top) in tops.iter().enumerate() {
        for row in 0..(top.unwrap_or(0) - 1).div_euclid(8) {
            let shade = body_shade(canvas, area, row, color);
            canvas.fill(Area::new(area.x + column as i32, area.bottom() - 1 - row, 1, 1), shade);
        }
    }
}

fn paint_ridge(canvas: &mut Canvas<'_, '_>, area: Area, tops: &[Option<i32>], color: Rgb) {
    let last = tops.iter().rposition(Option::is_some);
    for (column, top) in tops.iter().enumerate() {
        let Some(top) = *top else { continue };
        let is_now = Some(column) == last && area.height > 2;
        let ridge = if is_now { canvas.palette.bright } else { canvas.palette.raised.mix(color, RIDGE) };
        let beside = [column.checked_sub(1), Some(column + 1)];
        let lowest_beside = beside.into_iter().flatten().filter_map(|index| *tops.get(index)?).min();
        let ridge_end = (top - 8).min(lowest_beside.unwrap_or(top)).max(0);
        let x = area.x + column as i32;
        let top_row = (top - 1) / 8;
        for row in ridge_end / 8..=top_row {
            let y = area.bottom() - 1 - row;
            if row == top_row {
                canvas.text(x, y, EIGHTHS[(top - row * 8) as usize], Ink::new(ridge));
                continue;
            }
            canvas.fill(Area::new(x, y, 1, 1), ridge);
            let body = (ridge_end - row * 8).clamp(0, 8) as usize;
            if body > 0 {
                let shade = body_shade(canvas, area, row, color);
                canvas.text(x, y, EIGHTHS[body], Ink::new(shade));
            }
        }
    }
}

pub fn labelled_trend(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    plot: &Plot<'_>,
    label: impl Fn(f64) -> String,
) {
    if area.height < 3 {
        return;
    }
    let (low, high) = plot.range();
    let labels = [label(high), label(low)];
    let width = labels.iter().map(|label| canvas.width_of(label)).max().unwrap_or(0);
    let muted = Ink::new(canvas.palette.muted);
    let chart = Area::new(area.x + width + 2, area.y, area.width - width - 2, area.height - 1);
    canvas.right(area.x + width, chart.y, &labels[0], muted);
    canvas.right(area.x + width, chart.bottom() - 1, &labels[1], muted);
    trend(canvas, chart, plot);
    time_axis(canvas, chart, plot.from, plot.to);
}

fn time_axis(canvas: &mut Canvas<'_, '_>, chart: Area, from: Date, to: Date) {
    let days = days_between(from, to).max(1);
    let marks: Vec<(Date, String)> = if days > 75 {
        let every = if days > 400 { 3 } else { 1 };
        from.first_of_month()
            .series(every.months())
            .skip(1)
            .take_while(|day| *day <= to)
            .map(|day| (day, day.strftime("%b").to_string()))
            .collect()
    } else {
        from.series(7.days())
            .take_while(|day| *day <= to)
            .map(|day| (day, day.strftime("%-d %b").to_string()))
            .collect()
    };
    let mut free_from = chart.x;
    for (day, label) in marks {
        let x = chart.x + (days_between(from, day) * i64::from(chart.width - 1) / days) as i32;
        if x >= free_from && x + canvas.width_of(&label) <= chart.right() {
            free_from = canvas.text(x, chart.bottom(), &label, Ink::new(canvas.palette.muted)) + 2;
        }
    }
}

pub fn month_columns(canvas: &mut Canvas<'_, '_>, area: Area, months: &[MonthFlow]) {
    const NARROW_GROUP: i32 = 7;
    const WIDE_GROUP: i32 = 13;
    if area.height < 3 || months.is_empty() {
        return;
    }
    let palette = canvas.palette;
    let shown = ((area.width + 2) / NARROW_GROUP).max(1) as usize;
    let months = &months[months.len().saturating_sub(shown)..];
    let highest =
        months.iter().map(|month| plain(month.income.max(month.spent))).fold(f64::EPSILON, f64::max);
    let bars = area.height - 1;
    let group = ((area.width + 2) / months.len() as i32).clamp(NARROW_GROUP, WIDE_GROUP);
    let bar = (group - 3) / 2;
    for (index, month) in months.iter().enumerate() {
        let x = area.x + index as i32 * group;
        for (offset, amount, color) in [(0, month.income, palette.good), (bar + 1, month.spent, palette.warn)]
        {
            let eighths = (plain(amount) / highest * f64::from(bars * 8)).round() as i32;
            for row in 0..bars {
                let filled = (eighths - row * 8).clamp(0, 8) as usize;
                if filled > 0 {
                    let shade = palette.raised.mix(color, 0.55 + 0.45 * row as f32 / bars as f32);
                    let text = EIGHTHS[filled].repeat(bar as usize);
                    canvas.text(x + offset, area.y + bars - 1 - row, &text, Ink::new(shade));
                }
            }
        }
        canvas.text(x, area.bottom() - 1, &month.month.strftime("%b").to_string(), Ink::new(palette.muted));
    }
}

pub struct Column {
    pub value: u32,
    pub label: String,
    pub color: Rgb,
}

pub fn group_width(area: Area, count: usize) -> i32 {
    const WIDEST_GROUP: i32 = 11;
    (area.width / count.max(1) as i32).clamp(1, WIDEST_GROUP)
}

pub fn columns(canvas: &mut Canvas<'_, '_>, area: Area, columns: &[Column], told: Option<fn(u32) -> String>) {
    if area.height < 2 || columns.is_empty() {
        return;
    }
    let palette = canvas.palette;
    let group = group_width(area, columns.len());
    let bar = (group / 2).clamp(1, 4);
    let highest = columns.iter().map(|column| column.value).max().unwrap_or_default().max(1);
    let fits = |told: &fn(u32) -> String| {
        columns.iter().all(|column| canvas.width_of(&told(column.value)) < group) && area.height >= 4
    };
    let told = told.filter(fits);
    let base = area.bottom() - 2;
    let rows = area.height - 1 - i32::from(told.is_some());
    let mut free_from = area.x;
    for (index, column) in columns.iter().enumerate() {
        let x = area.x + index as i32 * group;
        let share = f64::from(column.value) / f64::from(highest);
        let eighths = (share * f64::from(rows * 8)).round() as i32;
        let eighths = if column.value > 0 { eighths.max(1) } else { 0 };
        for row in 0..rows {
            let filled = (eighths - row * 8).clamp(0, 8) as usize;
            if filled > 0 {
                let shade = palette.raised.mix(column.color, 0.55 + 0.45 * row as f32 / rows as f32);
                canvas.text(x, base - row, &EIGHTHS[filled].repeat(bar as usize), Ink::new(shade));
            }
        }
        if eighths == 0 {
            canvas.text(x, base, &EIGHTHS[1].repeat(bar as usize), Ink::new(palette.faint));
        } else if let Some(told) = told {
            let top = base - (eighths - 1) / 8 - 1;
            canvas.text(x, top, &told(column.value), Ink::new(palette.muted));
        }
        if !column.label.is_empty() && x >= free_from {
            free_from = canvas.text(x, area.bottom() - 1, &column.label, Ink::new(palette.muted)) + 1;
        }
    }
}

pub fn level_marks(shares: &[f64]) -> String {
    shares.iter().map(|share| EIGHTHS[1 + (share.clamp(0.0, 1.0) * 7.0).round() as usize]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn the_range_covers_points_guide_and_level_but_only_the_shown_days() {
        let points = [(date(2026, 1, 1), 500.0), (date(2026, 12, 1), 80.0), (date(2026, 12, 20), 82.0)];
        let plot = |points, level| Plot {
            points,
            from: date(2026, 11, 1),
            to: date(2026, 12, 27),
            guide: None,
            level,
            color: Rgb(0, 0, 0),
        };
        assert_eq!(plot(&points[..], Some(78.0)).range(), (78.0, 82.0));
        assert_eq!(plot(&points[1..2], None).range(), (79.0, 81.0));
        assert_eq!(plot(&[], None).range(), (0.0, 1.0));
    }

    #[test]
    fn columns_rise_from_the_lowest_to_the_highest_value_and_stop_at_the_last_day() {
        let points = [(date(2026, 12, 1), 10.0), (date(2026, 12, 5), 30.0)];
        let (from, to) = (points[0].0, date(2026, 12, 9));
        let plot = Plot { points: &points, from, to, guide: None, level: None, color: Rgb(0, 0, 0) };
        let area = Area::new(0, 0, 9, 2);
        let tops = column_tops(area, &plot, &|day| days_between(from, day) as f64, plot.range());
        assert_eq!(tops[..5], [Some(1), Some(5), Some(9), Some(12), Some(16)]);
        assert_eq!(tops[5..], [None; 4]);
    }

    #[test]
    fn level_marks_grow_with_the_share() {
        assert_eq!(level_marks(&[0.0, 0.5, 1.0, 7.0]), "▁▅██");
    }
}
