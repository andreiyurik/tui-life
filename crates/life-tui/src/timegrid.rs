use jiff::civil::Date;
use life_core::action::When;
use life_core::hours::{DAY_LONG, EVENING, MORNING, STEP, Stretch, UNKNOWN_LENGTH, snapped};
use life_core::series::days_between;
use life_core::views::CalendarView;

const HOUR: u32 = 60;
const HEIGHT_FOR_QUARTERS: i32 = 40;
const HEIGHT_FOR_HALF_HOURS: i32 = 10;
const NARROWEST_WEEK_DAY: i32 = 10;
const NARROWEST_DAY: i32 = 14;
const NARROWEST_MONTH_DAY: i32 = 9;
const LOWEST_MONTH: i32 = 13;
const NARROWEST_YEAR: i32 = 66;
const LOWEST_YEAR: i32 = 14;
pub const HOURS_WIDTH: i32 = 8;
pub const SIDE: i32 = 1;

pub fn fitting(view: CalendarView, width: i32, height: i32) -> CalendarView {
    let room = width - HOURS_WIDTH - 2 * SIDE;
    match view {
        CalendarView::Week if room < 7 * NARROWEST_WEEK_DAY => {
            fitting(CalendarView::ThreeDays, width, height)
        }
        CalendarView::ThreeDays if room < 3 * NARROWEST_DAY => CalendarView::Day,
        CalendarView::Month if width < 7 * NARROWEST_MONTH_DAY || height < LOWEST_MONTH => {
            CalendarView::Agenda
        }
        CalendarView::Year if width < NARROWEST_YEAR || height < LOWEST_YEAR => CalendarView::Agenda,
        view => view,
    }
}

pub fn minutes_a_row(height: i32) -> u32 {
    match height {
        HEIGHT_FOR_QUARTERS.. => 15,
        HEIGHT_FOR_HALF_HOURS.. => 30,
        _ => HOUR,
    }
}

pub fn open_hours(taken: impl IntoIterator<Item = Stretch>, is_night_open: bool) -> Stretch {
    if is_night_open {
        return Stretch::new(0, DAY_LONG);
    }
    taken.into_iter().fold(Stretch::new(MORNING, EVENING), |open, taken| Stretch {
        from: open.from.min(taken.from / HOUR * HOUR),
        to: open.to.max(taken.to.div_ceil(HOUR) * HOUR).min(DAY_LONG),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rows {
    pub step: u32,
    pub open: Stretch,
}

impl Rows {
    pub fn filling(self, height: i32) -> Self {
        let Stretch { from, to } = self.open;
        let evening = (to < DAY_LONG).then(|| Stretch::new(from, to + HOUR));
        let wider = evening.or_else(|| (from > 0).then(|| Stretch::new(from - HOUR, to)));
        let wider = wider.map(|open| Self { open, ..self });
        wider.filter(|rows| rows.count() <= height).map_or(self, |rows| rows.filling(height))
    }

    fn before(self) -> i32 {
        i32::from(self.open.from > 0)
    }

    fn inside(self) -> i32 {
        (self.open.minutes() / self.step) as i32
    }

    pub fn count(self) -> i32 {
        self.before() + self.inside() + i32::from(self.open.to < DAY_LONG)
    }

    pub fn is_folded(self, row: i32) -> bool {
        row < self.before() || row >= self.before() + self.inside()
    }

    pub fn covers(self, row: i32) -> Stretch {
        let inside = row - self.before();
        match () {
            () if inside < 0 => Stretch::new(0, self.open.from),
            () if inside >= self.inside() => Stretch::new(self.open.to, DAY_LONG),
            () => {
                let from = self.open.from + inside as u32 * self.step;
                Stretch::new(from, from + self.step)
            }
        }
    }

    pub fn row_of(self, minute: u32) -> i32 {
        match () {
            () if minute < self.open.from => 0,
            () if minute >= self.open.to => self.count() - 1,
            () => self.before() + ((minute - self.open.from) / self.step) as i32,
        }
    }

    fn half_of(self, minute: u32, rounded: fn(u32, u32) -> u32) -> i32 {
        let inside = minute.clamp(self.open.from, self.open.to) - self.open.from;
        2 * self.before() + rounded(2 * inside, self.step) as i32
    }

    pub fn drawn(self, stretch: Stretch) -> Drawn {
        let top = self.half_of(stretch.from, |halves, step| halves / step);
        let bottom = self.half_of(stretch.to, u32::div_ceil).max(top + 1);
        let whole = (top + 1).div_euclid(2);
        if 2 * whole + 2 <= bottom {
            return Drawn { top, bottom, text: whole, last: bottom / 2 - 1, exact: (top, bottom) };
        }
        let text = top.div_euclid(2);
        Drawn { top: 2 * text, bottom: bottom.max(2 * text + 2), text, last: text, exact: (top, bottom) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub top: i32,
    pub bottom: i32,
    pub text: i32,
    pub last: i32,
    pub exact: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub at: usize,
    pub span: usize,
    pub count: usize,
}

impl Lane {
    pub fn within(self, width: i32) -> (i32, i32) {
        let edge = |lane: usize| width * lane as i32 / self.count.max(1) as i32;
        let (from, to) = (edge(self.at), edge(self.at + self.span));
        (from, (to - from).max(1))
    }
}

pub fn lanes(drawn: &[(i32, i32)]) -> Vec<Lane> {
    let mut lanes = vec![Lane { at: 0, span: 1, count: 1 }; drawn.len()];
    let mut from = 0;
    while from < drawn.len() {
        let mut end = drawn[from].1;
        let mut to = from + 1;
        while to < drawn.len() && drawn[to].0 < end {
            end = end.max(drawn[to].1);
            to += 1;
        }
        let mut ends: Vec<i32> = Vec::new();
        for index in from..to {
            let (top, bottom) = drawn[index];
            let at = ends.iter().position(|end| *end <= top).unwrap_or(ends.len());
            if at == ends.len() {
                ends.push(bottom);
            } else {
                ends[at] = bottom;
            }
            lanes[index].at = at;
        }
        for index in from..to {
            let meets = |other: usize| drawn[other].0 < drawn[index].1 && drawn[index].0 < drawn[other].1;
            let right = (from..to).filter(|other| lanes[*other].at > lanes[index].at && meets(*other));
            let next = right.map(|other| lanes[other].at).min().unwrap_or(ends.len());
            lanes[index].span = next - lanes[index].at;
            lanes[index].count = ends.len();
        }
        from = to;
    }
    lanes
}

pub fn bar_rows(spans: &[(i32, i32)]) -> Vec<usize> {
    let mut rows: Vec<Vec<(i32, i32)>> = Vec::new();
    let place = |span: &(i32, i32)| {
        let is_free = |row: &Vec<(i32, i32)>| row.iter().all(|other| other.1 < span.0 || span.1 < other.0);
        let at = rows.iter().position(is_free).unwrap_or(rows.len());
        if at == rows.len() {
            rows.push(Vec::new());
        }
        rows[at].push(*span);
        at
    };
    spans.iter().map(place).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Time(Date, Stretch),
    AllDay(Date),
    Day(Date),
    ToPlan,
}

impl Place {
    pub fn day(self) -> Option<Date> {
        match self {
            Self::Time(day, _) | Self::AllDay(day) | Self::Day(day) => Some(day),
            Self::ToPlan => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Whole { minutes: i64, days: i64 },
    Edge,
    FirstDay,
    LastDay,
    New(Date, Stretch),
    NewDays(Date),
}

fn between_days(one: Date, other: Date) -> (Date, Option<Date>) {
    let (first, last) = (one.min(other), one.max(other));
    (first, Some(last).filter(|last| *last > first))
}

impl Grip {
    pub fn by_day(place: Option<Place>, when: Option<When>) -> Self {
        let days = place.and_then(Place::day).zip(when).map(|(day, when)| days_between(when.day, day));
        Self::Whole { minutes: 0, days: days.unwrap_or(0) }
    }

    pub fn on(place: Option<Place>, when: Option<When>) -> Self {
        let days = place.and_then(Place::day).zip(when).map(|(day, when)| days_between(when.day, day));
        let minutes = match (place, when.and_then(|when| when.minute)) {
            (Some(Place::Time(_, row)), Some(start)) => {
                i64::from(row.from) - i64::from(start) + i64::from(DAY_LONG) * days.unwrap_or(0)
            }
            _ => 0,
        };
        let is_several_days = when.is_some_and(|when| when.last_day.is_some());
        Self::Whole { minutes, days: days.filter(|_| is_several_days).unwrap_or(0) }
    }

    pub fn dragged(self, start: When, over: Place) -> When {
        match (self, over) {
            (_, Place::ToPlan) => start,
            (Self::Whole { minutes, days }, over) => {
                let day = over.day().map_or(start.day, |day| later(day, -days));
                let moved = moved_to(start, day);
                match over {
                    _ if start.last_day.is_some() => moved,
                    Place::Time(_, row) => {
                        let latest = DAY_LONG - STEP;
                        let minute = snapped(i64::from(row.from) - minutes, STEP).min(latest);
                        When { minute: Some(minute), ..moved }
                    }
                    Place::AllDay(_) => When { minute: None, ..moved },
                    Place::Day(_) | Place::ToPlan => moved,
                }
            }
            (Self::Edge, Place::Time(day, row)) => {
                let from = start.minute.unwrap_or(0);
                let end = i64::from(row.to) + i64::from(DAY_LONG) * days_between(start.day, day);
                let length = snapped(end - i64::from(from), 1).max(STEP);
                When { minutes: Some(length), ..start }
            }
            (Self::New(day, first), Place::Time(over, row)) if over == day => {
                let (from, to) = (first.from.min(row.from), first.to.max(row.to));
                When { day, last_day: None, minute: Some(from), minutes: Some(to - from) }
            }
            (Self::FirstDay | Self::LastDay | Self::NewDays(_), over) => {
                let last = start.last_day.unwrap_or(start.day);
                let (day, last_day) = match (self, over.day().unwrap_or(start.day)) {
                    (Self::FirstDay, over) => between_days(over.min(last), last),
                    (Self::LastDay, over) => between_days(start.day, over.max(start.day)),
                    (Self::NewDays(first), over) => between_days(first, over),
                    _ => return start,
                };
                When { day, last_day, ..start }
            }
            (Self::Edge | Self::New(..), _) => start,
        }
    }
}

pub fn later(day: Date, days: i64) -> Date {
    jiff::Span::new().try_days(days).ok().and_then(|span| day.checked_add(span).ok()).unwrap_or(day)
}

pub fn moved_to(when: When, day: Date) -> When {
    let by = days_between(when.day, day);
    When { day, last_day: when.last_day.map(|last| later(last, by)), ..when }
}

pub fn stretch_of(when: When) -> Option<Stretch> {
    let from = when.minute.filter(|_| when.last_day.is_none())?;
    Some(Stretch::new(from, from + when.minutes.unwrap_or(UNKNOWN_LENGTH)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const MONDAY: Date = date(2026, 12, 28);
    const TUESDAY: Date = date(2026, 12, 29);

    fn rows(step: u32) -> Rows {
        Rows { step, open: open_hours([], false) }
    }

    fn at(minute: u32, minutes: Option<u32>) -> When {
        When { day: MONDAY, last_day: None, minute: Some(minute), minutes }
    }

    fn time(day: Date, from: u32) -> Place {
        Place::Time(day, Stretch::new(from, from + 30))
    }

    #[test]
    fn a_narrow_window_shows_the_nearest_view_that_fits() {
        use CalendarView::*;
        assert_eq!(
            [Day, ThreeDays, Week, Month, Year, Agenda].map(|view| fitting(view, 74, 18)),
            [Day, ThreeDays, ThreeDays, Month, Year, Agenda]
        );
        assert_eq!(
            [Day, ThreeDays, Week, Month, Year].map(|view| fitting(view, 40, 18)),
            [Day, Day, Day, Agenda, Agenda]
        );
        assert_eq!(fitting(Week, 124, 30), Week);
        assert_eq!([5, 14, 30, 45].map(minutes_a_row), [60, 30, 30, 15]);
    }

    #[test]
    fn the_night_is_one_line_until_something_is_in_it() {
        assert_eq!(open_hours([], false), Stretch::new(420, 1260));
        let early = [Stretch::new(395, 425), Stretch::new(1275, 1290)];
        assert_eq!(open_hours(early, false), Stretch::new(360, 1320));
        assert_eq!(open_hours([Stretch::new(1425, 1440)], false), Stretch::new(420, 1440));
        assert_eq!(open_hours([], true), Stretch::new(0, 1440));
        let half_hours = rows(30);
        assert_eq!(half_hours.count(), 30);
        assert_eq!(
            (half_hours.covers(0), half_hours.covers(29)),
            (Stretch::new(0, 420), Stretch::new(1260, 1440))
        );
        assert_eq!([0, 1, 28, 29].map(|row| half_hours.is_folded(row)), [true, false, false, true]);
        assert_eq!(half_hours.covers(5), Stretch::new(540, 570));
        assert_eq!([0, 420, 565, 1439].map(|minute| half_hours.row_of(minute)), [0, 1, 5, 29]);
        assert_eq!(Rows { step: 60, open: Stretch::new(0, 1440) }.count(), 24);
    }

    #[test]
    fn free_room_shows_more_of_the_evening_and_then_of_the_morning() {
        let open = |height: i32| rows(30).filling(height).open;
        assert_eq!(
            [20, 30, 31].map(open),
            [(420, 1260), (420, 1260), (420, 1260)].map(|(from, to)| Stretch::new(from, to))
        );
        assert_eq!(
            [32, 35, 37].map(open),
            [(420, 1320), (420, 1440), (360, 1440)].map(|(from, to)| Stretch::new(from, to))
        );
        assert_eq!(open(100), Stretch::new(0, 1440));
    }

    #[test]
    fn quarters_are_visible_as_half_rows_and_text_gets_a_whole_one() {
        let half_hours = rows(30);
        let hour = half_hours.drawn(Stretch::new(540, 600));
        assert_eq!((hour.top, hour.bottom, hour.text, hour.last), (10, 14, 5, 6));
        let late = half_hours.drawn(Stretch::new(555, 615));
        assert_eq!((late.top, late.bottom, late.text, late.last), (11, 15, 6, 6));
        let quarter = half_hours.drawn(Stretch::new(555, 570));
        assert_eq!((quarter.top, quarter.bottom, quarter.text, quarter.exact), (10, 12, 5, (11, 12)));
        let across = half_hours.drawn(Stretch::new(555, 585));
        assert_eq!((across.top, across.bottom, across.text, across.last), (10, 13, 5, 5));
        let past_the_end = rows(60).drawn(Stretch::new(1250, 1260));
        assert_eq!((past_the_end.top, past_the_end.bottom), (28, 30));
    }

    #[test]
    fn blocks_that_overlap_stand_side_by_side_and_use_the_free_room() {
        let lane = |at, span, count| Lane { at, span, count };
        assert_eq!(lanes(&[(0, 4), (4, 8)]), [lane(0, 1, 1), lane(0, 1, 1)]);
        assert_eq!(
            lanes(&[(0, 8), (2, 4), (4, 8), (8, 10)]),
            [lane(0, 1, 2), lane(1, 1, 2), lane(1, 1, 2), lane(0, 1, 1)]
        );
        assert_eq!(
            lanes(&[(0, 4), (0, 4), (0, 10), (5, 9)]),
            [lane(0, 1, 3), lane(1, 1, 3), lane(2, 1, 3), lane(0, 2, 3)]
        );
        assert_eq!([lane(0, 1, 3), lane(1, 2, 3)].map(|lane| lane.within(20)), [(0, 6), (6, 14)]);
        assert_eq!(lanes(&[]), []);
    }

    #[test]
    fn bars_take_the_first_row_that_is_free_on_all_their_days() {
        assert_eq!(bar_rows(&[(0, 4), (2, 3), (5, 6), (0, 0), (4, 5)]), [0, 1, 0, 1, 1]);
    }

    #[test]
    fn a_dragged_block_keeps_the_place_it_was_taken_by() {
        let block = at(555, Some(60));
        let grip = Grip::on(Some(time(MONDAY, 570)), Some(block));
        assert_eq!(grip.dragged(block, time(TUESDAY, 660)), When { day: TUESDAY, ..at(645, Some(60)) });
        assert_eq!(grip.dragged(block, time(MONDAY, 0)).minute, Some(0));
        let from_the_top = Grip::on(Some(time(MONDAY, 540)), Some(block));
        assert_eq!(from_the_top.dragged(block, time(MONDAY, 1410)).minute, Some(1425));
        let nowhere_near = Grip::on(None, Some(block));
        assert_eq!(nowhere_near.dragged(block, time(MONDAY, 1430)).minute, Some(1425));
    }

    #[test]
    fn the_all_day_row_takes_the_time_away_and_the_grid_gives_one() {
        let block = at(600, None);
        let grip = Grip::on(Some(time(MONDAY, 600)), Some(block));
        assert_eq!(grip.dragged(block, Place::AllDay(TUESDAY)), When { day: TUESDAY, minute: None, ..block });
        assert_eq!(grip.dragged(block, Place::Day(TUESDAY)), When { day: TUESDAY, ..block });
        let whole_day = When { minute: None, ..block };
        let grip = Grip::on(Some(Place::AllDay(MONDAY)), Some(whole_day));
        assert_eq!(grip.dragged(whole_day, time(TUESDAY, 840)), When { day: TUESDAY, ..at(840, None) });
        assert_eq!(grip.dragged(whole_day, Place::ToPlan), whole_day);
    }

    #[test]
    fn a_trip_taken_by_its_second_day_moves_as_a_whole() {
        let trip = When { day: MONDAY, last_day: Some(date(2026, 12, 31)), minute: None, minutes: None };
        let grip = Grip::on(Some(Place::AllDay(TUESDAY)), Some(trip));
        let moved = grip.dragged(trip, time(date(2027, 1, 5), 600));
        assert_eq!(
            (moved.day, moved.last_day, moved.minute),
            (date(2027, 1, 4), Some(date(2027, 1, 7)), None)
        );
    }

    #[test]
    fn the_lower_edge_changes_the_length_and_never_below_a_quarter() {
        let block = at(555, None);
        assert_eq!(Grip::Edge.dragged(block, time(MONDAY, 600)).minutes, Some(75));
        assert_eq!(Grip::Edge.dragged(block, time(MONDAY, 480)).minutes, Some(15));
        assert_eq!(Grip::Edge.dragged(block, time(TUESDAY, 0)).minutes, Some(915));
        assert_eq!(Grip::Edge.dragged(block, Place::AllDay(MONDAY)), block);
    }

    #[test]
    fn the_edges_of_a_bar_change_its_first_and_last_day() {
        let day = |day: i8| Place::Day(date(2026, 12, day));
        let trip = When { day: MONDAY, last_day: Some(date(2026, 12, 30)), minute: None, minutes: None };
        let days = |when: When| (when.day.day(), when.last_day.map(|last| last.day()));
        assert_eq!(days(Grip::LastDay.dragged(trip, day(31))), (28, Some(31)));
        assert_eq!(days(Grip::LastDay.dragged(trip, day(20))), (28, None));
        assert_eq!(days(Grip::FirstDay.dragged(trip, day(26))), (26, Some(30)));
        assert_eq!(days(Grip::FirstDay.dragged(trip, day(31))), (30, None));
        let new = Grip::NewDays(TUESDAY);
        assert_eq!(days(new.dragged(trip, day(31))), (29, Some(31)));
        assert_eq!(days(new.dragged(trip, day(25))), (25, Some(29)));
        assert_eq!(days(new.dragged(trip, day(29))), (29, None));
        let grip = Grip::by_day(Some(day(29)), Some(at(600, None)));
        assert_eq!(grip.dragged(at(600, None), day(31)), When { day: date(2026, 12, 30), ..at(600, None) });
    }

    #[test]
    fn an_empty_area_is_drawn_down_or_up_within_its_day() {
        let first = Stretch::new(600, 630);
        let grip = Grip::New(MONDAY, first);
        let start = at(600, Some(30));
        assert_eq!(grip.dragged(start, time(MONDAY, 690)), at(600, Some(120)));
        assert_eq!(grip.dragged(start, time(MONDAY, 540)), at(540, Some(90)));
        assert_eq!(grip.dragged(start, time(TUESDAY, 690)), start);
    }
}
