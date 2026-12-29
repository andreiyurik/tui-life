use super::{clear, fitting, tone};
use crate::body::{Asks, Place, Typed};
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::panel::wrapped;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Rgb;
use jiff::civil::{Date, Weekday};
use life_core::capture::trimmed;
use life_core::health::MeasureNow;
use life_core::series::{Point, days_between};
use life_core::text::{signed, value_text};
use life_core::vital::{SLEEP, told};
use life_core::wellbeing::{BRISK_MINUTES_A_WEEK, STRENGTH_DAYS_A_WEEK, Told};

pub const WIDE_FROM: i32 = 36;
const TALL_FROM: i32 = 18;
const LEAST_BESIDE_THE_WORDS: i32 = 10;
const LEAST_CHART: i32 = 14;
const NEW_TARGET: &str = "+ target";
const FARTHEST_ROWS: i32 = 4;
const LEAST_ROWS_TO_THIN_OUT: usize = 6;
const ROWS_OF_THE_FORECAST: i32 = 2;
const ROWS_OF_THE_SUM: i32 = 3;
const WIDTH_OF_A_FIELD: i32 = 14;
const ROOM_FOR_A_VALUE: i32 = 7;
const ROOM_FOR_A_PRESSURE: i32 = 9;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fact {
    Better,
    Here,
    Aim,
    Next,
    Own,
}

impl Fact {
    fn name(self) -> &'static str {
        match self {
            Self::Better => "Good",
            Self::Here => "Here",
            Self::Aim => "Aim",
            Self::Next => "Next",
            Self::Own => "Own",
        }
    }
}

struct Plan {
    told: Told,
    facts: Vec<(Fact, Vec<String>)>,
    facts_at: i32,
    label: i32,
    chart: Option<Area>,
    weeks: Option<Area>,
    why: Vec<String>,
}

fn lines_of(text: &str, width: i32) -> Vec<String> {
    let width = width.max(1) as usize;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

impl Plan {
    fn of(area: Area, screen: &Screen, place: Place) -> Self {
        let mut told = screen.data.health.told(place.name());
        let measure = screen.measured(place);
        let weeks = screen.data.health.wellbeing.weeks(place.name());
        let label = if area.width >= WIDE_FROM { 7 } else { 5 };
        let room = area.width - label;
        let way = measure.and_then(|measure| {
            let both = [way_left(measure, true)?, way_left(measure, false)?];
            both.into_iter().find(|way| way.chars().count() as i32 <= room)
        });
        let has_own_aim = matches!(place, Place::Waist | Place::Steps);
        let mut facts = vec![(Fact::Better, told.better.clone()), (Fact::Here, told.here.clone())];
        if has_own_aim || !place.takes_a_target() {
            facts.push((Fact::Aim, told.aim.clone()));
        }
        match way {
            Some(way) => facts.push((if has_own_aim { Fact::Own } else { Fact::Aim }, way)),
            None if measure.is_some() && place.takes_a_target() && !has_own_aim => {
                facts.push((Fact::Aim, NEW_TARGET.to_owned()));
            }
            None => {}
        }
        facts.push((Fact::Next, std::mem::take(&mut told.next)));
        facts.retain(|(_, text)| !text.is_empty());
        let mut facts: Vec<(Fact, Vec<String>)> =
            facts.into_iter().map(|(fact, text)| (fact, lines_of(&text, room))).collect();
        let is_tall = area.height >= TALL_FROM;
        let facts_at = area.y + if is_tall { 3 } else { 2 };
        let points = measure.map_or(0, |measure| measure.points.len()) as i32;
        let has_chart = points > 0 && !(place == Place::Strength && !weeks.is_empty());
        let chart_wants = if has_chart { (points + 1).min(LEAST_CHART) } else { 0 };
        let rows_of_weeks = if weeks.is_empty() { 0 } else { weeks.len() as i32 + 1 };
        let rows =
            |facts: &[(Fact, Vec<String>)]| -> i32 { facts.iter().map(|(_, text)| text.len() as i32).sum() };
        let left = |facts: &[(Fact, Vec<String>)]| area.bottom() - facts_at - rows(facts) - 1;
        let is_told_twice = |fact: Fact| matches!(fact, Fact::Better | Fact::Here);
        while facts.iter().filter(|(fact, _)| is_told_twice(*fact)).count() > 1
            && left(&facts) < LEAST_BESIDE_THE_WORDS
        {
            facts.retain(|(fact, _)| *fact != Fact::Here);
        }
        while facts.len() > 1 && left(&facts) < 3 {
            facts.remove(0);
        }
        let mut bottom = area.bottom();
        let top = facts_at + rows(&facts) + 1;
        let mut why = lines_of(&told.why, area.width);
        let needs = if has_chart { chart_wants } else { rows_of_weeks };
        if bottom - top - why.len() as i32 > needs {
            bottom -= why.len() as i32 + 1;
        } else {
            why.clear();
        }
        let is_beside = has_chart && rows_of_weeks > 0;
        let has_weeks = rows_of_weeks > 0
            && bottom - top >= rows_of_weeks + if is_beside { chart_wants.max(4) + 2 } else { 0 };
        let mut weeks_area = None;
        if has_weeks {
            let y = if is_beside { bottom - rows_of_weeks } else { top };
            weeks_area = Some(Area { y, height: rows_of_weeks, ..area });
            bottom = if is_beside { y - 1 } else { bottom };
        }
        let chart = has_chart.then(|| Area { y: top, height: (bottom - top).max(0), ..area });
        Self { told, facts, facts_at, label, chart, weeks: weeks_area, why }
    }
}

pub fn field_area(area: Area, screen: &Screen, place: Place, day: Date) -> Option<Area> {
    let measure = screen.measured(place).filter(|_| !screen.is_worked_out(place))?;
    let chart = Chart::of(Plan::of(area, screen, place).chart?, measure, screen.data.today.day)?;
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
    if place == Place::Garmin {
        paint_watch(canvas, area, screen);
    } else if screen.data.health.has_values(place.name()) {
        paint_measure(canvas, area, screen, place);
    } else {
        paint_first_step(canvas, area, screen, place);
    }
}

fn mark_target(screen: &Screen, place: Place, area: Area) {
    screen.mark(area, Hit::Ask(Typed { place, asks: Asks::Target }));
}

fn paint_measure(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, place: Place) {
    let palette = canvas.palette;
    let plan = Plan::of(area, screen, place);
    let measure = screen.measured(place);
    canvas.text(area.x, area.y, place.title(), clear(palette.accent, palette.base).bold());
    let value = match place {
        Place::Endurance if measure.is_some() => format!("VO2max {}", plan.told.value),
        _ => plan.told.value.clone(),
    };
    let value = canvas.fit(&value, area.width - canvas.width_of(place.title()) - 1);
    let ink = match () {
        () if place == Place::Pressure && screen.very_high_pressure().is_some() => palette.warn,
        () if plan.told.is_good => palette.good,
        () => palette.bright,
    };
    canvas.right(area.right(), area.y, &value, clear(ink, palette.base).bold());
    canvas.text(
        area.x,
        area.y + 1,
        &canvas.fit(&plan.told.from, area.width),
        clear(palette.muted, palette.base),
    );
    let mut y = plan.facts_at;
    for (fact, lines) in &plan.facts {
        canvas.text(area.x, y, fact.name(), clear(palette.muted, palette.base));
        let from = y;
        let ink = match fact {
            Fact::Better => palette.good,
            Fact::Next if !plan.told.is_good => palette.bright,
            _ => palette.text,
        };
        for line in lines {
            if y < area.bottom() {
                canvas.text(area.x + plan.label, y, line, clear(ink, palette.base));
                y += 1;
            }
        }
        let place_of_it = Area::new(area.x, from, area.width, y - from);
        let asks_height = place == Place::Waist && !screen.data.health.wellbeing.has_height();
        match fact {
            Fact::Aim | Fact::Own if place.takes_a_target() => mark_target(screen, place, place_of_it),
            Fact::Next if asks_height => {
                screen.mark(place_of_it, Hit::Ask(Typed { place, asks: Asks::Height }));
            }
            _ => {}
        }
    }
    if let (Some(chart), Some(measure)) = (plan.chart, measure) {
        paint_what_remains(canvas, chart, screen, place, measure);
    }
    if let Some(weeks) = plan.weeks {
        paint_weeks(canvas, weeks, screen, place);
    }
    for (row, line) in plan.why.iter().rev().enumerate() {
        canvas.text(area.x, area.bottom() - 1 - row as i32, line, clear(palette.muted, palette.base));
    }
}

fn paint_weeks(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, place: Place) {
    let palette = canvas.palette;
    let weeks = screen.data.health.wellbeing.weeks(place.name());
    let (aim, wide, short) = match place {
        Place::Endurance => (BRISK_MINUTES_A_WEEK, "Brisk minutes, hard ones twice", "Brisk minutes"),
        _ => (STRENGTH_DAYS_A_WEEK, "Days of strength a week", "Days a week"),
    };
    let head = if area.width >= WIDE_FROM { wide } else { short };
    canvas.text(area.x, area.y, head, clear(palette.muted, palette.base));
    canvas.right(area.right(), area.y, &format!("aim {}", trimmed(aim)), clear(palette.muted, palette.base));
    let wall = area.x + 8;
    let end = area.right() - ROOM_FOR_A_VALUE;
    let most = weeks.iter().map(|(_, value)| *value).fold(aim, f64::max);
    let span = f64::from((end - wall - 2).max(1));
    let this_week = weeks.len() - 1;
    for (at, (monday, value)) in weeks.iter().enumerate() {
        let y = area.y + 1 + at as i32;
        let is_now = at == this_week;
        let day = if is_now { "now".to_owned() } else { monday.strftime("%-d %b").to_string() };
        let said = if is_now { palette.bright } else { palette.muted };
        canvas.right(area.x + 6, y, &day, clear(said, palette.base));
        let dot = wall + 1 + (value / most * span).round() as i32;
        let color = if *value >= aim { palette.good } else { palette.cool };
        let color = if is_now { color } else { palette.base.mix(color, 0.7) };
        canvas.text(wall, y, "┃", Ink::new(palette.faint));
        canvas.text(wall + 1, y, &"─".repeat((dot - wall - 1).max(0) as usize), Ink::new(color));
        canvas.text(dot, y, "●", Ink::new(color));
        let number = clear(if is_now { palette.bright } else { palette.text }, palette.base);
        canvas.text(dot + 2, y, &trimmed(*value), number);
    }
}

fn paint_watch(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let watch = &screen.health.watch;
    canvas.text(area.x, area.y, "Garmin", clear(palette.accent, palette.base).bold());
    let mut y = area.y + 2;
    let mut tell = |canvas: &mut Canvas<'_, '_>, text: &str, color: Rgb| {
        for line in wrapped(canvas, text, area.width) {
            if y < area.bottom() {
                canvas.hint(area.x, y, &line, clear(color, palette.base));
            }
            y += 1;
        }
        y += 1;
    };
    if watch.is_connected {
        let color = if watch.is_a_problem { palette.warn } else { palette.text };
        tell(canvas, &watch.words, color);
        tell(canvas, "Enter: fetch now, a new key, or disconnect", palette.text);
        tell(
            canvas,
            "Life fetches when it opens and when you open this page. r fetches at once",
            palette.muted,
        );
    } else {
        tell(
            canvas,
            "A Garmin watch fills sleep, endurance, strength, pulse and steps by itself",
            palette.text,
        );
        tell(canvas, "Enter connects it", palette.text);
        tell(canvas, "Life only reads. You make the key yourself in Garmin Connect", palette.muted);
    }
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

fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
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
    let room = if place == Place::Pressure { ROOM_FOR_A_PRESSURE } else { ROOM_FOR_A_VALUE };
    let end = area.right() - room;
    let span = f64::from((end - wall - 2).max(1));
    let lowest = measure.points.iter().map(|(_, value)| *value).fold(f64::INFINITY, f64::min);
    let half = screen.data.health.wellbeing.half_of_height(&measure.unit);
    let half = half.filter(|_| place == Place::Waist && measure.target.is_none());
    let remains = |value: f64| match half {
        Some(half) => (value - half).max(0.0),
        None => measure.left_to_target(value).unwrap_or(value - lowest),
    };
    let most = rows.points.iter().map(|(_, value)| remains(*value)).fold(0.0, f64::max);
    let dot_at = |value: f64| {
        let share = if most > 0.0 { remains(value) / most } else { 0.0 };
        wall + 1 + (share * span).round() as i32
    };
    let head = match measure.target {
        Some(target) => format!("target {}", trimmed(target)),
        None if half.is_some() => "half of height".to_owned(),
        None => format!("lowest {}", value_on_chart(screen, place, measure, None, lowest)),
    };
    let has_a_wall = measure.target.is_some() || half.is_some();
    let after = canvas.text(wall, area.y, &head, clear(palette.muted, palette.base));
    if measure.target.is_some() {
        mark_target(screen, place, Area::new(wall, area.y, after - wall, 1));
    }
    if after + 2 + canvas.width_of(&measure.unit) <= area.right() {
        canvas.right(area.right(), area.y, &measure.unit, clear(palette.muted, palette.base));
    }
    let color = tone(palette, measure);
    let is_correctable = !screen.is_worked_out(place);
    if has_a_wall {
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
            if has_a_wall {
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
            let unit = screen.unit_typed(Typed { place, asks: Asks::Correct(*day) });
            super::paint_field(canvas, field, &unit);
            let was = [format!("was {}", value_on_chart(screen, place, measure, Some(*day), *value))];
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
        let number = value_on_chart(screen, place, measure, Some(*day), *value);
        canvas.text(dot + 2, y, &number, if is_now { ink.bold() } else { ink });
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
    let has_a_sum = !matches!(place, Place::Pressure | Place::Sleep | Place::Strength);
    let is_told_already = screen.is_worked_out(place);
    let since_first = measure.since_first.filter(|_| has_a_sum && !is_told_already);
    let Some(change) = since_first.filter(|_| y < area.bottom() - i32::from(is_told)) else { return };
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

fn value_on_chart(
    screen: &Screen,
    place: Place,
    measure: &MeasureNow,
    day: Option<Date>,
    value: f64,
) -> String {
    let lower = day.and_then(|day| screen.data.health.wellbeing.lower_pressure(day));
    match place {
        Place::Pressure => {
            lower.map_or_else(|| trimmed(value), |lower| format!("{}/{}", trimmed(value), trimmed(lower)))
        }
        Place::Sleep => told(SLEEP, value, &measure.unit),
        Place::Steps => value_text(value, ""),
        Place::BodyFat if screen.is_worked_out(place) => format!("~{}", value.round()),
        _ => trimmed(value),
    }
}

fn paint_first_step(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, place: Place) {
    let palette = canvas.palette;
    let health = &screen.data.health;
    canvas.text(area.x, area.y, place.title(), clear(palette.accent, palette.base).bold());
    let mut y = area.y + 2;
    let mut tell = |canvas: &mut Canvas<'_, '_>, text: &str, color: Rgb| {
        let lines = wrapped(canvas, text, area.width);
        let is_whole = y + lines.len() as i32 <= area.bottom();
        for line in lines {
            if is_whole {
                canvas.hint(area.x, y, &line, clear(color, palette.base));
            }
            y += 1;
        }
        y += 1;
        y
    };
    if place == Place::BodyFat && screen.works_out_fat() {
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
    let is_empty = health.weight.is_none() && health.measures.iter().all(|measure| measure.value.is_none());
    let is_typed = screen.health.typed.is_some_and(|typed| typed.place == place);
    let told = health.told(place.name());
    let step = match place {
        _ if is_typed => "Type the number. Enter saves it",
        Place::Hrv => "It appears here when a watch sends it",
        Place::Weight => "Press Space and type your weight",
        _ => "Press Space and type the first value",
    };
    if is_empty && place == Place::Waist && !is_typed {
        tell(canvas, "Start with this one. A tape and one minute", palette.text);
    }
    tell(canvas, step, palette.text);
    tell(canvas, place.how_to_measure(), palette.muted);
    if !told.aim.is_empty() && !place.takes_a_target() || place == Place::Waist {
        tell(canvas, &format!("The aim: {}", told.aim), palette.text);
    }
    let y = tell(canvas, &told.why, palette.muted);
    if is_empty && !is_typed {
        paint_other_ways(canvas, Area { y, height: area.bottom() - y, ..area }, screen);
    }
}

fn paint_other_ways(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let scale = if area.width >= WIDE_FROM {
        "weight 83.15, fat 19.7, muscle 36.7"
    } else {
        "weight 83.15, fat 19.7"
    };
    let mut lines = vec![("Or type a line, key a", palette.text)];
    lines.extend(
        [scale, "pressure 124/79", "sleep 23:30-7:05", "strength 40"].map(|line| (line, palette.muted)),
    );
    lines.push(("", palette.muted));
    lines.push(("O  choose what to follow", palette.text));
    let has_a_watch = screen.health.watch.is_connected;
    for (row, (line, color)) in (0..area.height).zip(lines) {
        canvas.text(area.x, area.y + row, &canvas.fit(line, area.width), clear(color, palette.base));
        if line.starts_with("O ") {
            canvas.press(Area::new(area.x, area.y + row, area.width, 1), Act::AddFilter);
        }
    }
    if area.height > 9 && !has_a_watch {
        let row = Area::new(area.x, area.y + 8, area.width.min(20), 1);
        canvas.text(row.x, row.y, "Connect Garmin", clear(palette.accent, palette.base));
        screen.mark_row(row, RowId::Measure(Place::Garmin.name().to_owned()));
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
