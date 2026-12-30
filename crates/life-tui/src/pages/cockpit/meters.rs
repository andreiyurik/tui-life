use crate::canvas::{Area, Canvas, Ink};
use crate::dial::{Arc, Band, Dial, Mark, Needle};
use crate::goals::is_behind;
use crate::page::Page;
use crate::panel::compact;
use crate::pixels::Squares;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use life_core::capture::trimmed;
use life_core::money::{amount_text, plain};
use life_core::need::NeedType;
use life_core::text::{signed_amount, value_text};
use rust_decimal::Decimal;

pub const ROWS: i32 = 4;
const COLUMNS: i32 = 11;
const SWEEP: f32 = 210.0;
const THICKNESS: f32 = 1.5;
const BETWEEN_SHARES: f32 = 0.03;
const HABITS: &str = "Habits";
const NO_VALUE: &str = "–";

struct Meter {
    page: Page,
    title: &'static str,
    value: String,
    notes: Vec<(String, &'static str)>,
    in_a_line: &'static str,
    is_good: Option<bool>,
    good: f32,
    behind: f32,
    mark: Option<f32>,
}

impl Meter {
    fn empty(page: Page, title: &'static str, note: &str) -> Self {
        Self {
            page,
            title,
            value: NO_VALUE.to_owned(),
            notes: vec![(note.to_owned(), "")],
            in_a_line: "",
            is_good: None,
            good: 0.0,
            behind: 0.0,
            mark: None,
        }
    }

    fn hit(&self, screen: &Screen) -> Hit {
        let first = screen.data.today.habits.first().filter(|_| self.title == HABITS);
        first.map_or(Hit::Page(self.page), |habit| Hit::ShowOnGoals(RowId::Habit(habit.reference.clone())))
    }

    fn filled(self, share: f64) -> Self {
        let share = share.clamp(0.0, 1.0) as f32;
        match self.is_good {
            Some(false) => Self { behind: share, ..self },
            _ => Self { good: share, ..self },
        }
    }

    fn color(&self, palette: Palette) -> Rgb {
        match self.is_good {
            Some(true) => palette.good,
            Some(false) => palette.warn,
            None => palette.muted,
        }
    }

    fn dial(&self, palette: Palette, is_plain: bool) -> Dial {
        let mut bands = vec![Band::plain(0.0, 1.0, palette.base.mix(palette.text, 0.16))];
        if self.good > 0.0 {
            bands.push(Band::plain(0.0, self.good, palette.good));
        }
        if self.behind > 0.0 {
            let from = if self.good > 0.0 { self.good + BETWEEN_SHARES } else { 0.0 };
            bands.push(Band::plain(from, (self.good + self.behind).min(1.0), palette.warn));
        }
        let needle =
            self.mark.map(|at| Needle { at: at.clamp(0.06, 0.94), longer: 0.8, color: palette.bright });
        let arc = Arc { columns: COLUMNS, sweep: SWEEP, thickness: THICKNESS };
        Dial { arc, bands, thread: None, mark: needle.map(Mark::Needle), paper: palette.base, is_plain }
    }
}

fn alone<const COUNT: usize>(notes: [String; COUNT]) -> Vec<(String, &'static str)> {
    notes.into_iter().map(|note| (note, "")).collect()
}

fn has_need(screen: &Screen, types: &[NeedType]) -> bool {
    screen.data.needs.iter().any(|need| types.contains(&need.need_type))
}

fn tasks(screen: &Screen) -> Meter {
    let empty = Meter::empty(Page::Tasks, "Tasks", "add a task");
    let (done, total) = screen.data.today.tasks_done_and_total();
    let late = screen.data.today.leftovers.len();
    if total + late == 0 {
        return empty;
    }
    let open = total - done;
    let notes = match (open, late) {
        (0, 0) => alone(["all done".to_owned()]),
        (_, 0) => alone([format!("{open} to do")]),
        _ => alone([format!("{open} to do, {late} late"), format!("{late} late")]),
    };
    let is_good = Some(late == 0);
    Meter { value: format!("{done}/{total}"), notes, is_good, ..empty }
        .filled(done as f64 / total.max(1) as f64)
}

fn weight(screen: &Screen) -> Meter {
    let empty = Meter::empty(Page::Health, "Weight", "add weight");
    let Some(weight) = screen.data.health.weight.as_ref() else { return empty };
    let is_moving = weight.per_week.and_then(|pace| weight.moves_toward_target(pace)) != Some(false);
    let whole = weight.left_to_target(weight.way_from).filter(|whole| *whole > 0.0);
    let done = whole.zip(weight.left_to_target(weight.value)).map(|(whole, left)| 1.0 - left / whole);
    let mut goals = screen.data.today.goals.iter();
    let expected = goals.find(|goal| goal.measure == "weight" && !goal.follows_money);
    let is_due = has_need(screen, &[NeedType::Weigh]);
    let meter = Meter {
        value: trimmed(weight.value),
        notes: match weight.target {
            _ if is_due => alone(["weigh in".to_owned()]),
            Some(target) => alone([format!("to {}", value_text(target, &weight.unit))]),
            None => alone([weight.unit.clone()]),
        },
        is_good: Some(is_moving && !is_due),
        ..empty
    };
    let mark = done.and(expected).map(|goal| goal.expected as f32);
    Meter { mark, ..meter.filled(done.unwrap_or_default()) }
}

fn money(screen: &Screen) -> Meter {
    let empty = Meter::empty(Page::Money, "Money", "add balance");
    let money = &screen.data.money;
    let budgeted = || money.categories.iter().filter_map(|one| one.budget.map(|budget| (budget, one.spent)));
    let budget: Decimal = budgeted().map(|(budget, _)| budget).sum();
    if budget > Decimal::ZERO {
        let left = budget - budgeted().map(|(_, spent)| spent).sum::<Decimal>();
        let share = plain(left) / plain(budget);
        let amount = |amount: Decimal| amount_text(amount.round());
        let sum = |amount_left: Decimal| format!("{} {}", amount(amount_left), money.currency);
        let (notes, in_a_line) = if left >= Decimal::ZERO {
            let notes = vec![
                (format!("{} left", sum(left)), "of budgets"),
                (sum(left), "left"),
                (compact(left), "left"),
            ];
            (notes, "left")
        } else {
            (alone([format!("{} over", sum(-left)), format!("{} over", compact(-left))]), "left")
        };
        let day = screen.data.today.day;
        let days = f64::from(day.days_in_month());
        let is_good = Some(share >= (days - f64::from(day.day()) + 1.0) / days);
        let value = format!("{:.0}%", (share * 100.0).clamp(0.0, 100.0));
        return Meter { value, notes, in_a_line, is_good, ..empty }.filled(share);
    }
    if money.accounts.is_empty() {
        return empty;
    }
    let change = signed_amount(money.month_change);
    Meter {
        value: compact(money.net_worth),
        notes: alone([format!("{change} {}", money.currency), change]),
        is_good: Some(!has_need(screen, &[NeedType::Bill, NeedType::Balances, NeedType::Rate])),
        ..empty
    }
}

fn goals(screen: &Screen) -> Meter {
    let empty = Meter::empty(Page::Goals, "Goals", "add a goal");
    let goals = &screen.data.today.goals;
    if goals.is_empty() {
        return empty;
    }
    let on_track = goals.iter().filter(|goal| !is_behind(goal)).count();
    let behind = goals.len() - on_track;
    let share = |count: usize| count as f32 / goals.len() as f32;
    Meter {
        value: format!("{on_track}/{}", goals.len()),
        notes: alone([if behind == 0 { "on track".to_owned() } else { format!("{behind} slower") }]),
        is_good: Some(behind == 0),
        good: share(on_track),
        behind: share(behind),
        ..empty
    }
}

fn habits(screen: &Screen) -> Meter {
    let empty = Meter::empty(Page::Goals, HABITS, "add habit");
    let habits = &screen.data.today.habits;
    if habits.is_empty() {
        return empty;
    }
    let strength = habits.iter().map(|habit| habit.strength).sum::<f64>() / habits.len() as f64;
    let done = habits.iter().filter(|habit| habit.done_today).count();
    let meter = Meter {
        value: format!("{:.0}%", strength * 100.0),
        notes: alone([format!("{done} of {} today", habits.len()), format!("{done}/{} today", habits.len())]),
        is_good: Some(strength >= 0.5),
        ..empty
    };
    meter.filled(strength)
}

fn meters(screen: &Screen) -> [Meter; 5] {
    [tasks(screen), weight(screen), money(screen), goals(screen), habits(screen)]
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let step = area.width / 5;
    for (meter, at) in meters(screen).iter().zip(0..) {
        let dial = Area::new(area.x + 1 + at * step, area.y, COLUMNS, ROWS);
        let drawing = meter.dial(palette, screen.squares == Squares::Joined);
        screen.cockpit.dials.get(drawing, Dial::draw).paint(canvas, dial);
        let is_set_up = meter.value != NO_VALUE;
        let value_ink = Ink::new(if is_set_up { palette.bright } else { palette.muted }).bold();
        canvas.centered(dial, dial.y + 2, &meter.value, value_ink);
        let x = dial.right() + 1;
        let room = step - COLUMNS - 3;
        canvas.text(x, dial.y + 1, meter.title, Ink::new(palette.muted));
        let fits =
            |(note, more): &&(String, &str)| canvas.width_of(note) <= room && canvas.width_of(more) <= room;
        let chosen = meter.notes.iter().find(fits).or(meter.notes.last());
        let (note, more) = chosen.map_or(("", ""), |(note, more)| (note.as_str(), *more));
        let note = canvas.fit(note, room);
        let color = if meter.is_good == Some(false) { palette.warn } else { palette.text };
        canvas.text(x, dial.y + 2, &note, Ink::new(color));
        canvas.text(x, dial.y + 3, more, Ink::new(color));
        screen.mark(Area::new(dial.x, dial.y, step - 1, ROWS), meter.hit(screen));
    }
}

pub fn paint_line(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let meters = meters(screen);
    let width = |canvas: &Canvas<'_, '_>, meter: &Meter| {
        let more = if meter.in_a_line.is_empty() { 0 } else { canvas.width_of(meter.in_a_line) + 1 };
        canvas.width_of(meter.title) + canvas.width_of(&meter.value) + 3 + more
    };
    let whole: i32 = meters.iter().map(|meter| width(canvas, meter)).sum();
    let gap = ((area.width - 2 - whole) / 4).clamp(2, 6);
    let mut x = area.x + 1;
    for meter in &meters {
        let place = Area::new(x, area.y, width(canvas, meter), 1);
        if place.right() > area.right() {
            break;
        }
        canvas.text(x, area.y, "●", Ink::new(meter.color(palette)));
        let after = canvas.text(x + 2, area.y, meter.title, Ink::new(palette.muted));
        let after = canvas.text(after + 1, area.y, &meter.value, Ink::new(palette.bright).bold());
        canvas.text(after + 1, area.y, meter.in_a_line, Ink::new(palette.muted));
        screen.mark(place, meter.hit(screen));
        x = place.right() + gap;
    }
}
