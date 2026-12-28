use super::{clear, fitting, tone};
use crate::body::{Asks, Place, Typed};
use crate::canvas::{Area, Canvas, Ink};
use crate::panel::{big_number, wrapped};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Rgb;
use jiff::civil::{Date, Weekday};
use life_core::capture::trimmed;
use life_core::health::MeasureNow;
use life_core::series::{Point, days_between};
use life_core::text::{signed, value_text};

pub const WIDE_FROM: i32 = 40;
const TALL_FROM: i32 = 18;
const FARTHEST_ROWS: i32 = 4;
const LEAST_ROWS_TO_THIN_OUT: usize = 6;
const ROWS_OF_THE_FORECAST: i32 = 2;
const ROWS_OF_THE_SUM: i32 = 3;
const WIDTH_OF_A_FIELD: i32 = 14;
const ROOM_FOR_A_VALUE: i32 = 7;
const NEEDS_A_YEAR_AFTER_DAYS: i64 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Week,
    Month,
    Quarter,
    Year,
}

impl Span {
    const ALL: [Self; 4] = [Self::Week, Self::Month, Self::Quarter, Self::Year];

    fn name(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::Month => "month",
            Self::Quarter => "quarter",
            Self::Year => "year",
        }
    }

    fn holds_both(self, one: Date, other: Date) -> bool {
        let quarter = |day: Date| (day.month() - 1) / 3;
        match self {
            Self::Week => {
                let monday = |day: Date| {
                    day.tomorrow().and_then(|next| next.nth_weekday(-1, Weekday::Monday)).unwrap_or(day)
                };
                monday(one) == monday(other)
            }
            Self::Month => one.first_of_month() == other.first_of_month(),
            Self::Quarter => one.year() == other.year() && quarter(one) == quarter(other),
            Self::Year => one.year() == other.year(),
        }
    }

    fn last_of_each(self, points: &[Point]) -> Vec<Point> {
        let is_last =
            |at: usize| points.get(at + 1).is_none_or(|(next, _)| !self.holds_both(points[at].0, *next));
        (0..points.len()).filter(|at| is_last(*at)).map(|at| points[at]).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Rows {
    points: Vec<Point>,
    older: usize,
    kept: Option<Span>,
    left_out: usize,
}

impl Rows {
    fn that_fit(points: &[Point], room: usize) -> Self {
        let count = points.len();
        if count <= room {
            return Self { points: points.to_vec(), older: 0, kept: None, left_out: 0 };
        }
        let room = room.saturating_sub(1).max(1);
        Self::with_older_ones(points, room).unwrap_or_else(|| {
            let left_out = count - room.min(count);
            Self { points: points[left_out..].to_vec(), older: 0, kept: None, left_out }
        })
    }

    fn with_older_ones(points: &[Point], room: usize) -> Option<Self> {
        if room < LEAST_ROWS_TO_THIN_OUT {
            return None;
        }
        let (count, for_both) = (points.len(), room - 1);
        let older = |span: Span, latest: usize| {
            let from = points[count - latest].0;
            let lasts = span.last_of_each(points);
            lasts.into_iter().filter(|(day, _)| *day < from).collect::<Vec<_>>()
        };
        let fits = |span: Span, latest: usize| older(span, latest).len() + latest <= for_both;
        let least = for_both / 2;
        let span = Span::ALL.into_iter().find(|span| fits(*span, least)).unwrap_or(Span::Year);
        let latest = (least..=for_both).rev().find(|latest| fits(span, *latest)).unwrap_or(least);
        let mut shown = older(span, latest);
        shown.drain(..shown.len().saturating_sub(for_both - latest));
        let older = shown.len();
        shown.extend(&points[count - latest..]);
        let left_out = count - shown.len();
        (older > 0).then_some(Self { points: shown, older, kept: Some(span), left_out })
    }

    fn told(&self) -> Vec<String> {
        match self.kept.map(Span::name) {
            Some(span) => vec![
                format!("Above the gap, the last of each {span}"),
                format!("Above the gap, by {span}"),
                format!("Above, by {span}"),
            ],
            None if self.left_out > 0 => {
                let left_out = self.left_out;
                vec![
                    format!("{left_out} earlier values are not shown"),
                    format!("{left_out} earlier not shown"),
                ]
            }
            None => Vec::new(),
        }
    }
}

struct Chart {
    area: Area,
    rows: Rows,
    days: Vec<String>,
    days_width: i32,
    step: i32,
}

impl Chart {
    fn of(area: Area, measure: &MeasureNow, today: Date) -> Option<Self> {
        let for_forecast = if measure.reaches_on.is_some() { ROWS_OF_THE_FORECAST } else { 0 };
        let room = area.height - 1 - for_forecast;
        if room < 1 {
            return None;
        }
        let rows = Rows::that_fit(&measure.points, room as usize);
        let count = rows.points.len() as i32 + i32::from(rows.older > 0);
        let step = ((room - 1 - ROWS_OF_THE_SUM) / (count - 1).max(1)).clamp(1, FARTHEST_ROWS);
        let days: Vec<String> = rows
            .points
            .iter()
            .enumerate()
            .map(|(at, (day, _))| day_told(*day, today, at < rows.older))
            .chain(measure.reaches_on.map(|day| day_told(day, today, true)))
            .collect();
        let days_width = days.iter().map(|day| day.chars().count() as i32).max().unwrap_or(0).max(6);
        Some(Self { area, rows, days, days_width, step })
    }

    fn wall(&self) -> i32 {
        self.area.x + self.days_width + 2
    }

    fn row(&self, at: usize) -> i32 {
        let gap = usize::from(self.rows.older > 0 && at >= self.rows.older);
        self.area.y + 1 + (at + gap) as i32 * self.step
    }

    fn last(&self) -> usize {
        self.rows.points.len() - 1
    }

    fn field(&self, at: usize) -> Area {
        let x = self.wall() + 2;
        Area::new(x, self.row(at), (self.area.right() - x).clamp(1, WIDTH_OF_A_FIELD), 1)
    }
}

fn rows_of_heading(area: Area) -> i32 {
    if area.width >= WIDE_FROM && area.height >= TALL_FROM { 6 } else { 3 }
}

pub fn field_area(area: Area, screen: &Screen, place: Place, day: Date) -> Option<Area> {
    let measure = screen.measured(place).filter(|_| !screen.is_worked_out(place))?;
    let heading = rows_of_heading(area);
    let area = Area { y: area.y + heading, height: area.height - heading, ..area };
    let chart = Chart::of(area, measure, screen.data.today.day)?;
    let at = chart.rows.points.iter().position(|(shown, _)| *shown == day)?;
    Some(chart.field(at))
}

fn day_told(day: Date, today: Date, is_one_of_many: bool) -> String {
    let format = match () {
        () if days_between(day, today).abs() <= NEEDS_A_YEAR_AFTER_DAYS => "%-d %b",
        () if is_one_of_many => "%b %Y",
        () => "%-d %b %y",
    };
    day.strftime(format).to_string()
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, place: Place) {
    match screen.measured(place) {
        Some(measure) => paint_measure(canvas, area, screen, place, measure),
        None => paint_first_step(canvas, area, screen, place),
    }
}

fn mark_target(screen: &Screen, place: Place, area: Area) {
    screen.mark(area, Hit::Ask(Typed { place, asks: Asks::Target }));
}

fn paint_measure(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    place: Place,
    measure: &MeasureNow,
) {
    let y = if rows_of_heading(area) > 3 {
        paint_large_heading(canvas, area, screen, place, measure)
    } else {
        paint_small_heading(canvas, area, screen, place, measure)
    };
    let mut bottom = area.bottom();
    if screen.is_worked_out(place) {
        let lines = wrapped(canvas, "Worked out from the tape, about 3 points either way", area.width);
        if bottom - y > lines.len() as i32 + 5 {
            bottom -= lines.len() as i32 + 1;
            for (row, line) in lines.iter().enumerate() {
                canvas.text(
                    area.x,
                    bottom + 1 + row as i32,
                    line,
                    clear(canvas.palette.muted, canvas.palette.base),
                );
            }
        }
    }
    paint_what_remains(canvas, Area { y, height: bottom - y, ..area }, screen, place, measure);
}

fn way_left(measure: &MeasureNow, has_units: bool) -> Option<String> {
    let target = measure.target?;
    let left = measure.left_to_target(measure.value)?;
    let unit = if has_units { &measure.unit } else { "" };
    let past = (measure.value - target).abs();
    Some(match () {
        () if left > 0.0 => format!("{} to go to {}", value_text(rounded(left), unit), trimmed(target)),
        () if past > 0.0 => {
            format!("{} past your target {}", value_text(rounded(past), unit), trimmed(target))
        }
        () => format!("On your target of {}", value_text(target, unit)),
    })
}

fn pace_told(pace: f64, unit: &str) -> String {
    match signed(pace).as_str() {
        "0" => "steady".to_owned(),
        pace => format!("{pace}{unit} a week"),
    }
}

fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn paint_target(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    place: Place,
    texts: &[String],
    color: Rgb,
) {
    if let Some(text) = fitting(canvas, area.width, texts) {
        let end = canvas.text(area.x, area.y, text, clear(color, canvas.palette.base));
        mark_target(screen, place, Area::new(area.x, area.y, end - area.x, 1));
    }
}

fn paint_large_heading(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    place: Place,
    measure: &MeasureNow,
) -> i32 {
    let palette = canvas.palette;
    canvas.text(area.x, area.y, place.title(), clear(palette.accent, palette.base).bold());
    let tinted = palette.bright.mix(palette.accent, 0.55);
    let after = big_number(canvas, area.x, area.y + 2, &trimmed(measure.value), palette.bright, tinted);
    let x = canvas.text(after + 1, area.y + 4, &measure.unit, clear(palette.muted, palette.base)) + 3;
    let line = |y: i32| Area::new(x, y, area.right() - x, 1);
    match (way_left(measure, true), way_left(measure, false)) {
        (Some(whole), Some(short)) => {
            paint_target(canvas, line(area.y + 2), screen, place, &[whole, short], palette.bright);
        }
        _ => {
            let texts = ["+ target".to_owned()];
            paint_target(canvas, line(area.y + 2), screen, place, &texts, palette.muted);
        }
    }
    if let Some(pace) = measure.per_week {
        let text = pace_told(pace, &format!(" {}", measure.unit));
        canvas.text(x, area.y + 3, &canvas.fit(&text, area.right() - x), clear(palette.muted, palette.base));
    }
    area.y + rows_of_heading(area)
}

fn paint_small_heading(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    place: Place,
    measure: &MeasureNow,
) -> i32 {
    let palette = canvas.palette;
    canvas.text(area.x, area.y, place.title(), clear(palette.accent, palette.base).bold());
    let value = value_text(measure.value, &measure.unit);
    canvas.right(area.right(), area.y, &value, Ink::new(palette.bright).bold());
    let line = Area::new(area.x, area.y + 1, area.width, 1);
    if let (Some(whole), Some(short)) = (way_left(measure, true), way_left(measure, false)) {
        paint_target(canvas, line, screen, place, &[whole, short], palette.muted);
        return area.y + rows_of_heading(area);
    }
    let mut x = area.x;
    if let Some(pace) = measure.per_week {
        x = canvas.text(x, line.y, &pace_told(pace, ""), clear(palette.muted, palette.base)) + 3;
    }
    let rest = Area::new(x, line.y, area.right() - x, 1);
    paint_target(canvas, rest, screen, place, &["+ target".to_owned()], palette.muted);
    area.y + rows_of_heading(area)
}

fn paint_what_remains(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    place: Place,
    measure: &MeasureNow,
) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let Some(chart) = Chart::of(area, measure, today) else { return };
    let Chart { rows, days, days_width, .. } = &chart;
    let (days_width, wall, last) = (*days_width, chart.wall(), chart.last());
    let end = area.right() - ROOM_FOR_A_VALUE;
    let span = f64::from((end - wall - 2).max(1));
    let lowest = measure.points.iter().map(|(_, value)| *value).fold(f64::INFINITY, f64::min);
    let remains = |value: f64| measure.left_to_target(value).unwrap_or(value - lowest);
    let most = rows.points.iter().map(|(_, value)| remains(*value)).fold(0.0, f64::max);
    let dot_at = |value: f64| {
        let share = if most > 0.0 { remains(value) / most } else { 0.0 };
        wall + 1 + (share * span).round() as i32
    };
    let head = match measure.target {
        Some(target) => format!("target {}", trimmed(target)),
        None => format!("lowest {}", trimmed(lowest)),
    };
    let after = canvas.text(wall, area.y, &head, clear(palette.muted, palette.base));
    if measure.target.is_some() {
        mark_target(screen, place, Area::new(wall, area.y, after - wall, 1));
    }
    if after + 2 + canvas.width_of(&measure.unit) <= area.right() {
        canvas.right(area.right(), area.y, &measure.unit, clear(palette.muted, palette.base));
    }
    let color = tone(palette, measure);
    let is_correctable = !screen.is_worked_out(place);
    if measure.target.is_some() {
        let gap = (rows.older > 0).then(|| chart.row(rows.older) - chart.step);
        for y in area.y + 1..=chart.row(last) {
            let (sign, ink) = if gap == Some(y) { ("┊", palette.muted) } else { ("┃", palette.bright) };
            canvas.text(wall, y, sign, Ink::new(ink));
        }
    }
    let is_told = rows.left_out > 0 && area.height > 2;
    if let Some(text) = fitting(canvas, area.width, &rows.told()).filter(|_| is_told) {
        canvas.text(area.x, area.bottom() - 1, text, clear(palette.muted, palette.base));
    }
    let corrected = screen.health.typed.filter(|_| matches!(screen.selected(), Some(RowId::MeasureDay(..))));
    for (at, (day, value)) in rows.points.iter().enumerate() {
        let y = chart.row(at);
        let id = RowId::MeasureDay(place.name().to_owned(), *day);
        let line = Area::new(area.x - 1, y, area.width + 1, 1);
        let is_chosen = screen.is_selected(&id);
        let paper = if is_chosen { palette.selection } else { palette.base };
        if is_chosen {
            canvas.fill(line, paper);
            if measure.target.is_some() {
                canvas.text(wall, y, "┃", Ink::new(palette.bright));
            }
        }
        let is_now = at == last;
        let (said, number) = if is_now || is_chosen {
            (palette.bright, palette.bright)
        } else {
            (palette.muted, palette.text)
        };
        canvas.right(area.x + days_width, y, &days[at], clear(said, paper));
        if is_correctable {
            screen.mark_row(line, id);
            screen.health.shown_days.borrow_mut().push(*day);
        }
        if corrected.is_some_and(|typed| typed.asks == Asks::Correct(*day)) {
            let field = chart.field(at);
            super::paint_field(canvas, field, &measure.unit);
            let was = [format!("was {}", trimmed(*value))];
            if let Some(was) = fitting(canvas, area.right() - field.right() - 1, &was) {
                canvas.text(field.right() + 1, y, was, clear(palette.muted, paper));
            }
            continue;
        }
        let dot = dot_at(*value);
        let shade = palette.base.mix(color, 0.35 + 0.35 * at as f32 / rows.points.len() as f32);
        let (stroke, ink) = if is_now { ("━", color) } else { ("─", shade) };
        canvas.text(wall + 1, y, &stroke.repeat((dot - wall - 1).max(0) as usize), Ink::new(ink));
        let ink = if is_now { color } else { palette.base.mix(color, 0.75) };
        canvas.text(dot, y, "●", Ink::new(ink));
        let ink = clear(number, paper);
        canvas.text(dot + 2, y, &trimmed(*value), if is_now { ink.bold() } else { ink });
    }
    let mut y = chart.row(last);
    if measure.reaches_on.is_some() {
        canvas.text(wall, y + 1, "┊", clear(palette.muted, palette.base));
        y += ROWS_OF_THE_FORECAST;
        canvas.right(area.x + days_width, y, &days[days.len() - 1], clear(palette.muted, palette.base));
        canvas.text(wall, y, "○", Ink::new(palette.bright));
        let texts =
            ["you are there at this pace".to_owned(), "at this pace".to_owned(), "forecast".to_owned()];
        if let Some(text) = fitting(canvas, area.right() - wall - 2, &texts) {
            canvas.text(wall + 2, y, text, clear(palette.muted, palette.base));
        }
    }
    y += ROWS_OF_THE_SUM;
    let Some(change) = measure.since_first.filter(|_| y < area.bottom() - i32::from(is_told)) else { return };
    let first = day_told(measure.points[0].0, today, false);
    let x = canvas.text(
        area.x,
        y,
        &format!("{} {}", signed(change), measure.unit),
        clear(color, palette.base).bold(),
    );
    let since = canvas.fit(&format!("since {first}"), area.right() - x - 2);
    canvas.text(x + 2, y, &since, clear(palette.muted, palette.base));
}

fn paint_first_step(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, place: Place) {
    let palette = canvas.palette;
    let health = &screen.data.health;
    canvas.text(area.x, area.y, place.title(), clear(palette.accent, palette.base).bold());
    let mut y = area.y + 2;
    let mut tell = |canvas: &mut Canvas<'_, '_>, text: &str, color: Rgb| {
        for line in wrapped(canvas, text, area.width) {
            if y < area.bottom() {
                canvas.hint(area.x, y, &line, clear(color, palette.base));
            }
            y += 1;
        }
        y += 1;
        y
    };
    if place == Place::BodyFat {
        let from = tell(canvas, "Life works it out from your height, sex, waist and neck", palette.text);
        let y = paint_needs(canvas, Area { y: from, height: area.bottom() - from, ..area }, screen);
        if y < area.bottom() && area.width >= WIDE_FROM {
            let is_typed = screen.health.typed.is_some_and(|typed| typed.place == place);
            let text = "Or press Space and type what your scale says";
            if !is_typed
                && health
                    .body_fat_needs
                    .iter()
                    .all(|need| Needed::of(need).is_none_or(|need| need.asks == Asks::Value))
            {
                canvas.hint(area.x, y + 1, text, clear(palette.muted, palette.base));
            }
        }
        return;
    }
    let is_empty = Place::ALL.iter().all(|place| screen.measured(*place).is_none());
    let is_typed = screen.health.typed.is_some_and(|typed| typed.place == place);
    let step = match place {
        _ if is_typed => "Type the number. Enter saves it",
        Place::Weight => "Press Space and type your weight",
        _ => "Press Space and type the first value",
    };
    tell(canvas, step, palette.text);
    tell(canvas, place.how_to_measure(), palette.muted);
    if is_empty {
        tell(
            canvas,
            "Weight every week, the tape every 2 weeks. The way to your target is drawn here",
            palette.muted,
        );
    }
}

#[derive(Clone, Copy)]
struct Needed {
    name: &'static str,
    place: Place,
    asks: Asks,
}

impl Needed {
    fn of(need: &str) -> Option<Self> {
        let name = need.split_whitespace().next()?;
        Self::all().into_iter().find(|needed| needed.name == name)
    }

    fn all() -> [Self; 5] {
        let of = |name, place, asks| Self { name, place, asks };
        [
            of("height", Place::BodyFat, Asks::Height),
            of("sex", Place::BodyFat, Asks::Sex),
            of("waist", Place::Waist, Asks::Value),
            of("neck", Place::Neck, Asks::Value),
            of("hips", Place::Hips, Asks::Value),
        ]
    }
}

fn paint_needs(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> i32 {
    let palette = canvas.palette;
    let needs: Vec<&str> =
        screen.data.health.body_fat_needs.iter().filter_map(|need| need.split_whitespace().next()).collect();
    let mut y = area.y;
    for Needed { name, place, asks } in Needed::all() {
        let is_needed = needs.contains(&name);
        if y >= area.bottom() || (name == "hips" && !is_needed) {
            continue;
        }
        let (sign, color) = if is_needed { ("+", palette.accent) } else { ("✓", palette.muted) };
        let end = canvas.text(area.x, y, &format!("{sign} {name}"), clear(color, palette.base));
        screen.mark(Area::new(area.x, y, end - area.x, 1), Hit::Ask(Typed { place, asks }));
        y += 1;
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn every(days: i64, count: i64) -> Vec<Point> {
        let day = |back: i64| TODAY.saturating_sub((back * days).days());
        (0..count).rev().map(|back| (day(back), 80.0 + back as f64 / 10.0)).collect()
    }

    #[test]
    fn a_few_values_are_all_shown_and_many_are_the_latest_and_the_last_of_each_span() {
        let few = every(14, 4);
        assert_eq!(Rows::that_fit(&few, 20).points, few);
        for (days, count, room, span) in [
            (1, 16, 14, Span::Week),
            (1, 60, 20, Span::Week),
            (4, 90, 25, Span::Month),
            (4, 280, 25, Span::Quarter),
            (4, 280, 9, Span::Year),
        ] {
            let points = every(days, count);
            let rows = Rows::that_fit(&points, room);
            assert_eq!(rows.kept, Some(span), "{days} {count} {room}");
            assert!(rows.points.len() + 2 <= room && rows.points.len() + 4 > room, "{days} {count} {room}");
            assert!(rows.points.is_sorted_by(|one, next| one.0 < next.0));
            assert!(rows.points.iter().all(|point| points.contains(point)), "only real values");
            assert_eq!(rows.left_out, points.len() - rows.points.len());
            assert_eq!(rows.points[rows.older..], points[points.len() - (rows.points.len() - rows.older)..]);
        }
    }

    #[test]
    fn no_value_is_left_out_without_a_word_and_no_row_stays_empty_meanwhile() {
        for count in 1..40 {
            for room in 2..30 {
                let rows = Rows::that_fit(&every(1, count), room);
                let used =
                    rows.points.len() + usize::from(rows.older > 0) + usize::from(!rows.told().is_empty());
                assert_eq!(rows.told().is_empty(), rows.left_out == 0, "{count} {room}");
                assert!(used <= room, "{count} {room}");
                assert!(rows.left_out == 0 || used + 1 >= room, "{count} {room} {rows:?}");
            }
        }
    }

    #[test]
    fn an_old_day_tells_its_year() {
        assert_eq!(day_told(date(2026, 12, 13), TODAY, false), "13 Dec");
        assert_eq!(day_told(date(2025, 1, 3), TODAY, false), "3 Jan 25");
        assert_eq!(day_told(date(2025, 1, 31), TODAY, true), "Jan 2025");
    }
}
