use super::act::done_words;
use super::{Typing, Ui};
use crate::choices::{Choice, Pick};
use crate::habits::{Moving, OnHabit, Shelf};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{Hit, RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::countdown::{self, CountdownState};
use life_core::habit::{self, HabitDay, HabitState, HabitToday, Logged, PartOfDay};
use life_core::timer::Subject;
use life_core::views::GoalsView;
use life_core::{Change, fields};

const HOW_TO_TYPE: &str = "3 adds, -1 takes back, =6 sets the day, all fills it";
const STILL_AHEAD: &str = "That day is still ahead. Only today and earlier days can be filled in";

fn told_day(day: Date, today: Date) -> String {
    match () {
        () if day == today => "today".to_owned(),
        () if Some(day) == today.yesterday().ok() => "yesterday".to_owned(),
        () => day.strftime("%A, %-d %B").to_string(),
    }
}

impl Ui {
    pub(super) fn act_on_habits(&self, act: Act) -> bool {
        let Some(id) = self.selected() else { return false };
        match &id {
            RowId::Habit(_) | RowId::HabitDay(..) => self.act_on_habit(act, &id),
            RowId::Countdown(reference) => self.act_on_countdown(act, reference),
            RowId::Shelf(shelf) => {
                let turns = matches!(act, Act::Toggle | Act::Open | Act::Fold);
                if turns {
                    self.turn_shelf(*shelf);
                }
                turns
            }
            _ => false,
        }
    }

    pub(super) fn turn_shelf(&self, shelf: Shelf) {
        self.0.screen.update(|screen| {
            screen.habits.turn(shelf);
            screen.select(RowId::Shelf(shelf));
        });
    }

    fn act_on_habit(&self, act: Act, id: &RowId) -> bool {
        let is_on_goals = self.0.screen.with(Screen::is_on_goals);
        let is_day = is_on_goals && matches!(id, RowId::HabitDay(..));
        match act {
            Act::Left if is_day => self.step_habit_day(-1),
            Act::Right if is_day => self.step_habit_day(1),
            Act::Up if is_day => self.step_habit_day(-7),
            Act::Down if is_day => self.step_habit_day(7),
            Act::First if is_day => self.choose_end_of_month(false),
            Act::Last if is_day => self.choose_end_of_month(true),
            Act::Today if is_day => {
                self.jump();
                self.choose_habit_day(self.today());
            }
            Act::GoToDay if is_on_goals => self.open_capture(Typing::GoToDay, ""),
            Act::Close if is_day => self.leave_habit_days(),
            Act::PreviousPeriod if is_on_goals => self.browse_habit(-1),
            Act::NextPeriod if is_on_goals => self.browse_habit(1),
            Act::Toggle => self.do_on_habit(id, OnHabit::Press),
            Act::Open if self.is_open_for_details(id) && is_on_goals => self.edit_fields_of(id.clone()),
            Act::Open if self.is_open_for_details(id) => self.show_on_goals(id.clone()),
            Act::Open => self.do_on_habit(id, OnHabit::Type),
            Act::Longer => self.do_on_habit(id, OnHabit::More),
            Act::Shorter => self.do_on_habit(id, OnHabit::Less),
            Act::Fill => self.do_on_habit(id, OnHabit::Fill),
            Act::MoveDown if !is_day => self.move_habit(id, 1),
            Act::MoveUp if !is_day => self.move_habit(id, -1),
            Act::Fold if is_on_goals && !is_day => {
                if self.0.screen.with(|screen| screen.data.today.resting.is_empty()) {
                    return false;
                }
                self.turn_shelf(Shelf::Habits);
            }
            Act::Drop => self.choose_state_of_habit(id),
            _ => return false,
        }
        true
    }

    fn is_open_for_details(&self, id: &RowId) -> bool {
        let habit = self.habit_now(id).filter(|_| matches!(id, RowId::Habit(_)));
        habit.is_some_and(|(habit, _)| habit.is_active() && habit.daily.is_none())
    }

    fn leave_habit_days(&self) {
        if let Some(RowId::HabitDay(habit, _)) = self.selected() {
            self.0.screen.update(|screen| {
                screen.message = None;
                screen.select(RowId::Habit(habit));
            });
        }
    }

    pub(super) fn browse_habit(&self, months: i32) {
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.browse_habit(months);
        });
    }

    pub(super) fn choose_habit_day(&self, day: Date) {
        let habit =
            self.0.screen.with(|screen| screen.selected_habit().map(|(habit, _)| habit.reference.clone()));
        let Some(habit) = habit else { return };
        if day > self.today() {
            self.say(STILL_AHEAD);
            return;
        }
        self.select(Some(RowId::HabitDay(habit, day)));
    }

    fn step_habit_day(&self, by: i64) {
        let Some(RowId::HabitDay(_, day)) = self.selected() else { return };
        let to = day.saturating_add(by.days());
        self.choose_habit_day(if day < self.today() { to.min(self.today()) } else { to });
    }

    fn choose_end_of_month(&self, is_last: bool) {
        let days = self.0.screen.with(Screen::habit_days);
        self.select(if is_last { days.into_iter().next_back() } else { days.into_iter().next() });
    }

    fn habit_now(&self, id: &RowId) -> Option<(HabitToday, Date)> {
        self.0.screen.with(|screen| screen.habit_at(id).map(|(habit, day)| (habit.clone(), day)))
    }

    fn is_timing(&self, habit: &HabitToday) -> bool {
        self.0.screen.with(|screen| {
            let is_it = screen.focus.subject() == Some(&Subject::Habit(habit.reference.clone()));
            is_it && screen.focus.stage().holds_its_task()
        })
    }

    pub(super) fn do_on_habit(&self, id: &RowId, what: OnHabit) {
        let Some((habit, day)) = self.habit_now(id) else { return };
        if matches!(id, RowId::Habit(_)) && !habit.is_active() {
            self.wake(&habit);
            return;
        }
        let counts_time = habit.daily.as_ref().is_some_and(|daily| daily.counts_time());
        let is_timed = counts_time && day == self.today() && self.is_timing(&habit);
        let changes = {
            let store = self.0.store.borrow();
            match what {
                OnHabit::Type if habit.daily.is_some() => {
                    drop(store);
                    self.select(Some(id.clone()));
                    self.open_capture(Typing::Amount(habit.reference, day), "");
                    return;
                }
                OnHabit::Press if is_timed => habit::fill(&habit, day),
                OnHabit::Press | OnHabit::Type => habit::press(&store, &habit, day),
                OnHabit::More => habit::one_more(&habit, day),
                OnHabit::Less => habit::one_less(&store, &habit, day),
                OnHabit::Fill => habit::fill(&habit, day),
            }
        };
        if changes.is_empty() && is_timed && what == OnHabit::Press {
            self.finish_in_focus(Subject::Habit(habit.reference));
            return;
        }
        if changes.is_empty() {
            self.say(self.why_nothing_changed(&habit, day, what));
            return;
        }
        self.save_on_habit(id, &habit, day, changes);
    }

    fn why_nothing_changed(&self, habit: &HabitToday, day: Date, what: OnHabit) -> &'static str {
        match what {
            OnHabit::More | OnHabit::Fill => "This day is full already",
            _ if habit.on(day) == HabitDay::default() => "There is nothing to take back on this day",
            _ => "Time in Monk mode fills this day. Correct it in Monk mode: f, then Tab",
        }
    }

    fn save_on_habit(&self, id: &RowId, habit: &HabitToday, day: Date, changes: Vec<Change>) {
        let was_done = habit.on(day).is_done();
        if self.commit(changes).is_none() {
            return;
        }
        if self.shows(id) {
            self.select(Some(id.clone()));
        }
        let is_done = self.habit_now(id).is_some_and(|(habit, day)| habit.on(day).is_done());
        if is_done && !was_done {
            self.say_done(&done_words(&habit.title));
            self.sweep(id.clone());
        }
    }

    pub(super) fn told_amount(&self, text: &str, reference: &str, day: Date) -> String {
        let habit = self.0.screen.with(|screen| screen.habit(reference).cloned());
        let Some((habit, daily)) = habit.and_then(|habit| Some((habit.clone(), habit.daily.clone()?))) else {
            return String::new();
        };
        let now = habit.progress_on(day).unwrap_or_default();
        let on_day = format!("{}, {}", habit.title, told_day(day, self.today()));
        if text.trim().is_empty() {
            return format!("{on_day}: {now}. {HOW_TO_TYPE}");
        }
        let Some(logged) = Logged::read(text, &daily) else {
            return format!("{text} is not an amount. {HOW_TO_TYPE}");
        };
        let amount = habit.on(day).amount;
        let then = match logged {
            Logged::More(more) => amount + more,
            Logged::Less(less) => (amount - less).max(0.0),
            Logged::Exactly(exactly) => exactly,
            Logged::All => amount.max(daily.amount),
        };
        let then = HabitDay { amount: then, ..habit.on(day) };
        format!("{on_day}: {now}, then {}", daily.progress(then))
    }

    pub(super) fn log_amount(&self, text: &str, reference: String, day: Date) {
        let habit = self.0.screen.with(|screen| screen.habit(&reference).cloned());
        let Some(habit) = habit else { return };
        let Some(logged) = habit.daily.as_ref().and_then(|daily| Logged::read(text, daily)) else {
            self.complain(&format!("{text} is not an amount. {HOW_TO_TYPE}"));
            return;
        };
        let changes = habit::log(&self.0.store.borrow(), &habit, day, logged);
        if changes.is_empty() {
            self.say("Nothing changes with that. Time in Monk mode stays as it is");
            return;
        }
        let is_day = self.selected().is_some_and(|id| matches!(id, RowId::HabitDay(..)));
        let id = if is_day { RowId::HabitDay(reference, day) } else { RowId::Habit(reference) };
        self.save_on_habit(&id, &habit, day, changes);
    }

    fn wake(&self, habit: &HabitToday) {
        let active = Change::set("habit", &habit.reference, fields! { "state": "active" });
        if self.commit(vec![active]).is_some() {
            self.select(Some(RowId::Habit(habit.reference.clone())));
            self.say(&format!("{} goes on. Press u to undo", habit.title));
        }
    }

    fn move_habit(&self, id: &RowId, by: isize) {
        let RowId::Habit(reference) = id else { return };
        let change = self.0.screen.with(|screen| {
            let habits = &screen.data.today.habits;
            let is_active = screen.habit(reference).is_some_and(HabitToday::is_active);
            is_active.then(|| habit::moved_by(habits, reference, by))
        });
        match change {
            None => self.say("Only habits that go on have an order"),
            Some(None) => self.say("It is at the end already"),
            Some(Some(change)) => self.save_place(reference, change),
        }
    }

    pub(super) fn save_place(&self, reference: &str, change: Change) {
        let part = |ui: &Self| ui.0.screen.with(|screen| screen.habit(reference)?.part_of_day);
        let before = part(self);
        if self.commit(vec![change]).is_none() {
            return;
        }
        let id = RowId::Habit(reference.to_owned());
        let after = part(self);
        if before != after {
            let title = PartOfDay::title(after).to_lowercase();
            self.say(&format!("{} is under {title} now. Press u to undo", self.title_of(&id)));
        }
        self.select(Some(id));
    }

    pub(super) fn drag_habit(&self, x: i32, y: i32, press: &Hit, hit: Option<&Hit>) -> bool {
        let (Hit::Row(RowId::Habit(reference)) | Hit::OnHabit(_, RowId::Habit(reference))) = press else {
            return false;
        };
        let is_moving = self.0.screen.with(|screen| screen.habits.moving.is_some());
        if !is_moving && hit == Some(press) {
            return true;
        }
        let is_active =
            self.0.screen.with(|screen| screen.habit(reference).is_some_and(HabitToday::is_active));
        if is_active {
            self.0.screen.update(|screen| {
                let spot = screen.habit_spot_at(x, y, reference);
                let title = screen.title_of(&RowId::Habit(reference.clone()));
                screen.habits.moving = Some(Moving { reference: reference.clone(), title, spot });
            });
        }
        true
    }

    pub(super) fn drop_habit(&self) -> bool {
        let moving = self.0.screen.with(|screen| screen.habits.moving.clone());
        let Some(moving) = moving else { return false };
        self.0.screen.update(|screen| screen.habits.moving = None);
        let change = moving.spot.and_then(|(target, beside)| {
            let put =
                |screen: &Screen| habit::put(&screen.data.today.habits, &moving.reference, &target, beside);
            self.0.screen.with(put)
        });
        if let Some(change) = change {
            self.save_place(&moving.reference, change);
        }
        true
    }

    fn choose_state_of_habit(&self, id: &RowId) {
        let Some((habit, _)) = self.habit_now(id) else { return };
        let choice = |label: &str, state: HabitState, aside: &str| {
            Choice::new(label, Pick::HabitState(state)).aside(aside)
        };
        let all = [
            choice("Go on", HabitState::Active, "back among your habits"),
            choice("Pause it", HabitState::Paused, "for a while"),
            choice("Archive it", HabitState::Archived, "it is over, its history stays"),
        ];
        let mut choices: Vec<Choice> =
            all.into_iter().filter(|choice| choice.pick != Pick::HabitState(habit.state)).collect();
        choices.push(Choice::new("Remove it", Pick::Remove("habit")).aside("with its history"));
        self.choose(&format!("Habit {}", habit.title), vec![habit.reference], choices, None);
    }

    pub(super) fn put_habit_in_state(&self, state: HabitState, targets: &[String]) {
        let Some(reference) = targets.first() else { return };
        let title = self.title_of(&RowId::Habit(reference.clone()));
        let change = Change::set("habit", reference, fields! { "state": state.name() });
        if self.commit(vec![change]).is_some() {
            let said = match state {
                HabitState::Active => format!("{title} goes on"),
                HabitState::Paused => {
                    format!("Paused: {title}. It waits under your habits on the Goals page")
                }
                HabitState::Archived => format!("Archived: {title}. Its history stays on the Goals page"),
            };
            self.say(&format!("{said}. Press u to undo"));
        }
    }

    pub(super) fn remove_with_history(&self, kind: &'static str, targets: &[String]) {
        let Some(reference) = targets.first() else { return };
        let id = if kind == "habit" {
            RowId::Habit(reference.clone())
        } else {
            RowId::Countdown(reference.clone())
        };
        let title = self.title_of(&id);
        if self.commit(vec![Change::drop(kind, reference)]).is_some() {
            self.say(&format!("Removed: {title}. Press u to undo"));
        }
    }

    fn act_on_countdown(&self, act: Act, reference: &str) -> bool {
        match act {
            Act::Toggle | Act::Open if self.0.screen.with(Screen::is_on_goals) => {
                self.open_form("countdown", Some(reference.to_owned()));
            }
            Act::Toggle | Act::Open => self.show_on_goals(RowId::Countdown(reference.to_owned())),
            Act::Star => self.pin_countdown(reference),
            Act::Drop => self.choose_state_of_countdown(reference),
            Act::Fold if !self.0.screen.with(|screen| screen.data.countdowns.archived.is_empty()) => {
                self.turn_shelf(Shelf::Countdowns);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn show_on_goals(&self, id: RowId) {
        let from = self.standing();
        self.go(Page::Goals);
        if !matches!(id, RowId::BigGoal(_) | RowId::Milestone(_)) {
            self.show_goals_view(GoalsView::Goals);
        }
        self.0.screen.update(|screen| {
            let is_resting = match &id {
                RowId::Habit(habit) => screen.habit(habit).is_some_and(|habit| !habit.is_active()),
                _ => false,
            };
            let is_archived = match &id {
                RowId::Countdown(day) => screen.countdown(day).is_some_and(|day| !day.is_active()),
                _ => false,
            };
            let is_reached = matches!(&id, RowId::Goal(goal) if screen.reached(goal).is_some());
            for (shelf, is_needed) in
                [(Shelf::Goals, is_reached), (Shelf::Habits, is_resting), (Shelf::Countdowns, is_archived)]
            {
                if is_needed && !screen.habits.is_open(shelf) {
                    screen.habits.turn(shelf);
                }
            }
        });
        self.select(Some(id));
        self.remember_where_from(from);
    }

    pub(super) fn pin_countdown(&self, reference: &str) {
        let Some(is_pinned) =
            self.0.screen.with(|screen| screen.countdown(reference).map(|countdown| countdown.pinned))
        else {
            return;
        };
        let title = self.title_of(&RowId::Countdown(reference.to_owned()));
        let changes = countdown::pin(&self.0.store.borrow(), reference, !is_pinned);
        if self.commit(changes).is_some() {
            self.say(&if is_pinned {
                format!("No longer pinned: {title}")
            } else {
                format!("Pinned: {title}. It stays first in the Cockpit")
            });
        }
    }

    fn choose_state_of_countdown(&self, reference: &str) {
        let is_active = self
            .0
            .screen
            .with(|screen| screen.countdown(reference).is_some_and(|countdown| countdown.is_active()));
        let first = if is_active {
            Choice::new("Archive it", Pick::CountdownState(CountdownState::Archived))
                .aside("kept, but out of sight")
        } else {
            Choice::new("Bring it back", Pick::CountdownState(CountdownState::Active))
        };
        let choices = vec![first, Choice::new("Remove it", Pick::Remove("countdown"))];
        let title = self.title_of(&RowId::Countdown(reference.to_owned()));
        self.choose(&title, vec![reference.to_owned()], choices, None);
    }

    pub(super) fn put_countdown_in_state(&self, state: CountdownState, targets: &[String]) {
        let Some(reference) = targets.first() else { return };
        let title = self.title_of(&RowId::Countdown(reference.clone()));
        let is_active = state == CountdownState::Active;
        let name = if is_active { "active" } else { "archived" };
        if self.commit(vec![Change::set("countdown", reference, fields! { "state": name })]).is_some() {
            let said = if is_active { format!("{title} is back") } else { format!("Archived: {title}") };
            self.say(&format!("{said}. Press u to undo"));
        }
    }
}
