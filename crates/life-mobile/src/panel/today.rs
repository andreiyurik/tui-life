use super::{GoalLine, count};
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::capture::times_a_week;
use life_core::goal::GoalNow;
use life_core::health::WEIGHT;
use life_core::need::NeedType;
use life_core::one_thing::{self, Reason, late_told};
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType, HabitToday};

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Home {
    pub needs: Vec<NeedLine>,
    pub leftovers: Vec<EntryLine>,
    pub entries: Vec<EntryLine>,
    pub habits: Vec<HabitLine>,
    pub goals: Vec<GoalLine>,
    pub tasks_done: i32,
    pub tasks: i32,
    pub one: Option<EntryLine>,
    pub offers: Vec<Offer>,
    pub others: Vec<EntryLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Offer {
    pub reference: String,
    pub text: String,
    pub why: String,
    pub is_late: bool,
    pub goal: Option<GoalMark>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoalMark {
    pub title: String,
    pub sign: Option<String>,
    pub hue: i32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Care {
    Pay { bill: String, due: Date },
    Type { words: String },
    Measure { name: String },
    Review,
    Money,
    Reached { goal: String },
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NeedLine {
    pub text: String,
    pub is_urgent: bool,
    pub care: Care,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum LineKind {
    Task,
    Event,
    Note,
    Deadline,
    Bill,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EntryLine {
    pub reference: String,
    pub kind: LineKind,
    pub text: String,
    pub time: Option<String>,
    pub day: Option<Date>,
    pub month: Option<String>,
    pub goal: Option<String>,
    pub leads_to: Option<GoalMark>,
    pub late: Option<String>,
    pub is_done: bool,
    pub is_top: bool,
    pub moves: i32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HabitLine {
    pub reference: String,
    pub title: String,
    pub cue: Option<String>,
    pub often: String,
    pub done_today: bool,
    pub done_this_week: i32,
    pub times_a_week: i32,
    pub strength: f64,
    pub recent: Vec<bool>,
    pub share: f64,
    pub progress: Option<String>,
}

impl Home {
    pub(super) fn of(data: &Snapshot) -> Self {
        let today = &data.today;
        let (tasks_done, tasks) = today.tasks_done_and_total();
        let one = today.main_thing();
        let offers = one_thing::offered(data, today.day, one.map(|one| one.reference.as_str()));
        let offers: Vec<Offer> = offers
            .iter()
            .filter(|offer| one.is_none_or(|one| one.reference != offer.task.reference))
            .map(|offer| Offer {
                reference: offer.task.reference.clone(),
                text: offer.task.text.clone(),
                why: offer.told(data, today.day),
                is_late: matches!(offer.reason, Reason::Late(_)),
                goal: GoalMark::of(&offer.task, data),
            })
            .collect();
        let is_shown_above = |entry: &&Entry| {
            one.is_some_and(|one| one.reference == entry.reference)
                || (one.is_none() && offers.iter().any(|offer| offer.reference == entry.reference))
        };
        let others = today.leftovers.iter().chain(&today.entries);
        let others = others.filter(|entry| entry.entry_type != EntryType::Event && !is_shown_above(entry));
        let lines = |entries: &[Entry]| entries.iter().map(|entry| EntryLine::of(entry, data)).collect();
        Self {
            needs: data
                .needs
                .iter()
                .map(|need| NeedLine {
                    text: need.text.clone(),
                    is_urgent: need.deserves_notification(),
                    care: care_for(need.need_type, &need.about, data),
                })
                .collect(),
            leftovers: lines(&today.leftovers),
            entries: lines(&today.entries),
            habits: today
                .habits
                .iter()
                .map(|habit| HabitLine {
                    reference: habit.reference.clone(),
                    title: habit.title.clone(),
                    cue: habit.cue.clone(),
                    often: often(habit, data.today.day),
                    done_today: habit.done_today,
                    done_this_week: count(habit.done_this_week),
                    times_a_week: habit.per_week.round() as i32,
                    strength: habit.strength,
                    recent: habit.recent.clone(),
                    share: habit.on(today.day).share,
                    progress: habit.progress_on(today.day),
                })
                .collect(),
            goals: today.goals.iter().map(GoalLine::of).collect(),
            tasks_done: count(tasks_done),
            tasks: count(tasks),
            one: one.map(|one| EntryLine::of(one, data)),
            others: others.map(|entry| EntryLine::of(entry, data)).collect(),
            offers,
        }
    }
}

const WAIST: &str = "waist";

fn often(habit: &HabitToday, today: Date) -> String {
    let times = times_a_week(habit.per_week);
    habit.progress_on(today).map_or(times.clone(), |progress| format!("{progress}, {times}"))
}

fn care_for(need_type: NeedType, about: &str, data: &Snapshot) -> Care {
    let words = |words: String| Care::Type { words };
    match need_type {
        NeedType::Bill => {
            let bill = data.money.bills.iter().find(|bill| bill.reference == about);
            bill.map_or(Care::Money, |bill| Care::Pay { bill: about.to_owned(), due: bill.next })
        }
        NeedType::Ask => words(format!("- ~{about} ")),
        NeedType::Tape => {
            let oldest = data.health.tape.iter().min_by_key(|measure| measure.day);
            Care::Measure { name: oldest.map_or(WAIST, |measure| &measure.name).to_owned() }
        }
        NeedType::Review => Care::Review,
        NeedType::Budget => Care::Money,
        NeedType::Weigh => Care::Measure { name: WEIGHT.to_owned() },
        NeedType::Rate => words(format!("rate {} ", about.to_lowercase())),
        NeedType::Deadline | NeedType::Behind => {
            data.today.goals.iter().find(|goal| goal.reference == about).map_or(Care::Money, care_for_goal)
        }
        NeedType::Balances => {
            let counted = data.money.accounts.iter().filter(|account| account.counted_on.is_some());
            let oldest = counted.min_by_key(|account| account.counted_on);
            oldest.map_or(Care::Money, |account| words(format!("balance {} ", account.name)))
        }
    }
}

pub(super) fn care_for_goal(goal: &GoalNow) -> Care {
    match goal {
        _ if goal.is_reached() => Care::Reached { goal: goal.reference.clone() },
        _ if goal.follows_money => Care::Money,
        _ => Care::Type { words: format!("{} ", goal.measure) },
    }
}

impl GoalMark {
    fn of(task: &Entry, data: &Snapshot) -> Option<Self> {
        if let Some(goal) = data.big_goals.of_task(task) {
            return Some(Self {
                title: goal.title.clone(),
                sign: Some(goal.sign.clone()),
                hue: count(goal.hue),
            });
        }
        let title = data.today.goal_title(task.goal.as_deref()?)?;
        Some(Self { title: title.to_owned(), sign: None, hue: 0 })
    }
}

impl EntryLine {
    pub(crate) fn of(entry: &Entry, data: &Snapshot) -> Self {
        Self {
            reference: entry.reference.clone(),
            kind: match entry.entry_type {
                EntryType::Task => LineKind::Task,
                EntryType::Event => LineKind::Event,
                EntryType::Note => LineKind::Note,
            },
            text: entry.text.clone(),
            time: entry.time.clone(),
            day: entry.day,
            month: entry.month.clone(),
            goal: entry
                .goal
                .as_deref()
                .and_then(|reference| data.today.goal_title(reference))
                .map(str::to_owned),
            leads_to: GoalMark::of(entry, data),
            late: entry
                .final_day()
                .filter(|last| *last < data.today.day && entry.is_open_task())
                .map(|last| late_told(days_between(last, data.today.day))),
            is_done: entry.state == EntryState::Done,
            is_top: entry.top,
            moves: count(entry.moves),
        }
    }
}
