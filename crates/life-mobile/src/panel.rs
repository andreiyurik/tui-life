use jiff::civil::Date;
use life_core::Snapshot;
use life_core::calendar::{Plan, PlanKind};
use life_core::capture::{TAPE_MEASURES, times_a_week, trimmed};
use life_core::goal::GoalNow;
use life_core::health::MeasureNow;
use life_core::library::{Item, ItemState, ItemType};
use life_core::money::{TransactionType, amount_text, capitalized, plain};
use life_core::need::{NeedType, every_text};
use life_core::series::days_between;
use life_core::text::{signed, signed_amount, value_text};
use life_core::today::{Entry, EntryState, EntryType, HabitToday};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Panel {
    pub today: Date,
    pub is_empty: bool,
    pub can_remind: bool,
    pub unreadable_lines: i32,
    pub first_steps: Vec<String>,
    pub home: Home,
    pub marks: Vec<DayMarks>,
    pub money: MoneyPage,
    pub health: HealthPage,
    pub library: LibraryPage,
    pub review: ReviewPage,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Home {
    pub needs: Vec<NeedLine>,
    pub leftovers: Vec<EntryLine>,
    pub entries: Vec<EntryLine>,
    pub habits: Vec<HabitLine>,
    pub goals: Vec<GoalLine>,
    pub tasks_done: i32,
    pub tasks: i32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Care {
    Pay { bill: String, due: Date },
    Type { words: String },
    Measure,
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
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoalLine {
    pub reference: String,
    pub title: String,
    pub current: String,
    pub target: String,
    pub progress: f64,
    pub expected: f64,
    pub is_on_track: bool,
    pub is_reached: bool,
    pub days_left: i64,
    pub care: Care,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DayMarks {
    pub day: Date,
    pub events: i32,
    pub tasks: i32,
    pub dues: i32,
    pub expected_dues: i32,
    pub done: i32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DueLine {
    pub kind: LineKind,
    pub text: String,
    pub is_expected: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DayPage {
    pub day: Date,
    pub dues: Vec<DueLine>,
    pub entries: Vec<EntryLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Point {
    pub day: Date,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MoneyPage {
    pub currency: String,
    pub net_worth: String,
    pub month_change: Option<String>,
    pub is_growing: bool,
    pub income: String,
    pub spent: String,
    pub history: Vec<Point>,
    pub accounts: Vec<AccountLine>,
    pub budgets: Vec<BudgetLine>,
    pub left_per_day: Option<String>,
    pub month_passed: f64,
    pub untracked: Option<String>,
    pub bills: Vec<BillLine>,
    pub recent: Vec<TransactionLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct AccountLine {
    pub name: String,
    pub title: String,
    pub kind: String,
    pub balance: String,
    pub is_debt: bool,
    pub counted_on: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BudgetLine {
    pub category: String,
    pub title: String,
    pub spent: String,
    pub budget: Option<String>,
    pub share: Option<f64>,
    pub is_over: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BillLine {
    pub reference: String,
    pub title: String,
    pub amount: String,
    pub often: String,
    pub next: Date,
    pub days_left: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum MoneyFlow {
    Expense,
    Income,
    Transfer,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct TransactionLine {
    pub reference: String,
    pub flow: MoneyFlow,
    pub text: String,
    pub amount: String,
    pub day: Date,
    pub category: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HealthPage {
    pub measures: Vec<MeasureLine>,
    pub fields: Vec<MeasureField>,
    pub body_fat_is_calculated: bool,
    pub body_fat_needs: Vec<String>,
    pub weigh_due: Option<Date>,
    pub tape_due: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MeasureLine {
    pub name: String,
    pub title: String,
    pub value: String,
    pub change: Option<String>,
    pub is_better: Option<bool>,
    pub target: Option<String>,
    pub target_value: Option<f64>,
    pub is_on_target: bool,
    pub reaches_on: Option<Date>,
    pub per_week: Option<String>,
    pub day: Date,
    pub points: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MeasureField {
    pub name: String,
    pub title: String,
    pub unit: String,
    pub last: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LibraryPage {
    pub items: Vec<ItemLine>,
    pub finished_this_year: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum ItemKind {
    Book,
    Film,
    Article,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum Shelf {
    Now,
    Want,
    Done,
}

impl From<Shelf> for ItemState {
    fn from(shelf: Shelf) -> Self {
        match shelf {
            Shelf::Now => Self::Now,
            Shelf::Want => Self::Want,
            Shelf::Done => Self::Done,
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ItemLine {
    pub reference: String,
    pub kind: ItemKind,
    pub shelf: Shelf,
    pub title: String,
    pub by: Option<String>,
    pub why: Option<String>,
    pub takeaway: Option<String>,
    pub link: Option<String>,
    pub rating: Option<i32>,
    pub finished: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReviewPage {
    pub week: Date,
    pub last_day: Date,
    pub went_well: String,
    pub change: String,
    pub focus: String,
    pub is_due: bool,
}

fn count(number: impl TryInto<i32>) -> i32 {
    number.try_into().unwrap_or(i32::MAX)
}

fn points(series: &[(Date, f64)]) -> Vec<Point> {
    series.iter().map(|(day, value)| Point { day: *day, value: *value }).collect()
}

impl Panel {
    pub(crate) fn of(data: &Snapshot, unreadable_lines: usize, is_empty: bool) -> Self {
        let can_remind = !data.money.bills.is_empty()
            || !data.money.accounts.is_empty()
            || !data.health.tape.is_empty()
            || !data.today.goals.is_empty();
        Self {
            today: data.today.day,
            is_empty,
            can_remind,
            unreadable_lines: count(unreadable_lines),
            first_steps: data.first_steps().into_iter().map(str::to_owned).collect(),
            home: Home::of(data),
            marks: data.calendar.days().map(|(day, plans)| DayMarks::of(day, plans)).collect(),
            money: MoneyPage::of(data),
            health: HealthPage::of(data),
            library: LibraryPage::of(data),
            review: ReviewPage::of(data),
        }
    }
}

impl Home {
    fn of(data: &Snapshot) -> Self {
        let today = &data.today;
        let (tasks_done, tasks) = today.tasks_done_and_total();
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
                })
                .collect(),
            goals: today.goals.iter().map(GoalLine::of).collect(),
            tasks_done: count(tasks_done),
            tasks: count(tasks),
        }
    }
}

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
        NeedType::Tape => Care::Measure,
        NeedType::Review => Care::Review,
        NeedType::Budget => Care::Money,
        NeedType::Weigh => words("weight ".to_owned()),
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

fn care_for_goal(goal: &GoalNow) -> Care {
    match goal {
        _ if goal.is_reached() => Care::Reached { goal: goal.reference.clone() },
        _ if goal.follows_money => Care::Money,
        _ => Care::Type { words: format!("{} ", goal.measure) },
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
            is_done: entry.state == EntryState::Done,
            is_top: entry.top,
            moves: count(entry.moves),
        }
    }
}

impl GoalLine {
    fn of(goal: &GoalNow) -> Self {
        Self {
            reference: goal.reference.clone(),
            title: goal.title.clone(),
            current: value_text(goal.current, ""),
            target: value_text(goal.target, &goal.unit),
            progress: goal.progress,
            expected: goal.expected,
            is_on_track: goal.on_track(),
            is_reached: goal.is_reached(),
            days_left: goal.days_left,
            care: care_for_goal(goal),
        }
    }
}

impl DayMarks {
    fn of(day: Date, plans: &[Plan]) -> Self {
        let with = |matches: &dyn Fn(&Plan) -> bool| count(plans.iter().filter(|plan| matches(plan)).count());
        let is_due = |plan: &Plan| matches!(plan.kind, PlanKind::Bill | PlanKind::Deadline);
        Self {
            day,
            events: with(&|plan| !plan.done && plan.kind == PlanKind::Event),
            tasks: with(&|plan| !plan.done && plan.kind == PlanKind::Task),
            dues: with(&|plan| is_due(plan) && !plan.expected),
            expected_dues: with(&|plan| is_due(plan) && plan.expected),
            done: with(&|plan| plan.done),
        }
    }
}

impl DayPage {
    pub(crate) fn of(day: Date, entries: &[Entry], data: &Snapshot) -> Self {
        let dues = data.calendar.due_on(day).map(|plan| DueLine {
            kind: if plan.kind == PlanKind::Bill { LineKind::Bill } else { LineKind::Deadline },
            text: plan.text.clone(),
            is_expected: plan.expected,
        });
        Self {
            day,
            dues: dues.collect(),
            entries: entries.iter().map(|entry| EntryLine::of(entry, data)).collect(),
        }
    }
}

impl MoneyPage {
    fn of(data: &Snapshot) -> Self {
        let money = &data.money;
        let today = data.today.day;
        let in_main = |amount| format!("{} {}", amount_text(amount), money.currency);
        let month = money.this_month();
        let account_line = |account: &life_core::money::AccountNow| AccountLine {
            name: account.name.clone(),
            title: account.title.clone(),
            kind: account.account_type.name().to_owned(),
            balance: format!("{} {}", amount_text(account.balance), account.currency),
            is_debt: account.balance.is_sign_negative() && !account.balance.is_zero(),
            counted_on: account.counted_on,
        };
        Self {
            currency: money.currency.clone(),
            net_worth: amount_text(money.net_worth),
            month_change: (!money.month_change.is_zero()).then(|| signed_amount(money.month_change)),
            is_growing: !money.month_change.is_sign_negative(),
            income: in_main(month.map(|month| month.income).unwrap_or_default()),
            spent: in_main(month.map(|month| month.spent).unwrap_or_default()),
            history: points(&money.history),
            accounts: money.accounts.iter().map(account_line).collect(),
            budgets: money
                .categories
                .iter()
                .map(|category| BudgetLine {
                    category: category.category.clone(),
                    title: capitalized(&category.category),
                    spent: amount_text(category.spent),
                    budget: category.budget.map(amount_text),
                    share: category
                        .budget
                        .filter(|budget| !budget.is_zero())
                        .map(|budget| plain(category.spent) / plain(budget)),
                    is_over: category.is_over(),
                })
                .collect(),
            left_per_day: money.budget_left_per_day.map(|left| in_main(left.round_dp(0))),
            month_passed: money.month_passed,
            untracked: (!money.untracked.is_zero()).then(|| in_main(money.untracked)),
            bills: money
                .bills
                .iter()
                .map(|bill| BillLine {
                    reference: bill.reference.clone(),
                    title: bill.title.clone(),
                    amount: format!("{} {}", amount_text(bill.amount), bill.currency),
                    often: every_text(bill.every).to_owned(),
                    next: bill.next,
                    days_left: days_between(today, bill.next),
                })
                .collect(),
            recent: money
                .recent
                .iter()
                .map(|transaction| {
                    let amount = amount_text(transaction.amount);
                    let (flow, sign) = match transaction.transaction_type {
                        TransactionType::Expense => (MoneyFlow::Expense, ""),
                        TransactionType::Income => (MoneyFlow::Income, "+"),
                        TransactionType::Transfer => (MoneyFlow::Transfer, ""),
                    };
                    TransactionLine {
                        reference: transaction.reference.clone(),
                        flow,
                        text: transaction.text.clone(),
                        amount: format!("{sign}{amount} {}", transaction.currency),
                        day: transaction.day,
                        category: transaction.category.as_deref().map(capitalized),
                    }
                })
                .collect(),
        }
    }
}

impl HealthPage {
    fn of(data: &Snapshot) -> Self {
        let health = &data.health;
        let known: BTreeMap<&str, &MeasureNow> = health
            .weight
            .iter()
            .chain(&health.tape)
            .map(|measure| (measure.name.as_str(), measure))
            .collect();
        let field = |name: &str, usual: &str| {
            let measure = known.get(name);
            MeasureField {
                name: name.to_owned(),
                title: capitalized(name),
                unit: measure.map_or(usual, |measure| measure.unit.as_str()).to_owned(),
                last: measure.map(|measure| trimmed(measure.value)),
            }
        };
        let measures = health.weight.iter().chain(&health.body_fat).chain(&health.tape);
        Self {
            measures: measures.map(MeasureLine::of).collect(),
            fields: std::iter::once(field("weight", "kg"))
                .chain(TAPE_MEASURES.iter().map(|name| field(name, "cm")))
                .collect(),
            body_fat_is_calculated: health.body_fat_is_calculated,
            body_fat_needs: health.body_fat_needs.iter().map(|need| (*need).to_owned()).collect(),
            weigh_due: health.weigh_due,
            tape_due: health.tape_due,
        }
    }
}

impl MeasureLine {
    fn of(measure: &MeasureNow) -> Self {
        let change = measure.since_last.filter(|change| *change != 0.0);
        Self {
            name: measure.name.clone(),
            title: capitalized(&measure.name),
            value: value_text(measure.value, &measure.unit),
            change: change.map(signed),
            is_better: change.and_then(|change| measure.moves_toward_target(change)),
            target: measure.target.map(|target| value_text(target, &measure.unit)),
            target_value: measure.target,
            is_on_target: measure.target.is_some_and(|target| target == measure.value),
            reaches_on: measure.reaches_on,
            per_week: measure.per_week.map(signed),
            day: measure.day,
            points: points(&measure.points),
        }
    }
}

impl LibraryPage {
    fn of(data: &Snapshot) -> Self {
        Self {
            items: data.library.items.iter().map(ItemLine::of).collect(),
            finished_this_year: count(data.library.finished_this_year),
        }
    }
}

impl ItemLine {
    fn of(item: &Item) -> Self {
        let is_web = |link: &&String| link.starts_with("https://") || link.starts_with("http://");
        Self {
            reference: item.reference.clone(),
            kind: match item.item_type {
                ItemType::Book => ItemKind::Book,
                ItemType::Film => ItemKind::Film,
                ItemType::Article => ItemKind::Article,
            },
            shelf: match item.state {
                ItemState::Now => Shelf::Now,
                ItemState::Want => Shelf::Want,
                ItemState::Done => Shelf::Done,
            },
            title: item.title.clone(),
            by: item.by.clone(),
            why: item.why.clone(),
            takeaway: item.takeaway.clone(),
            link: item.link.as_ref().filter(is_web).cloned(),
            rating: item.rating.map(|rating| rating.round().clamp(1.0, 5.0) as i32),
            finished: item.finished,
        }
    }
}

impl ReviewPage {
    fn of(data: &Snapshot) -> Self {
        let review = &data.review;
        let note = review.note.as_ref();
        let answer = |text: Option<&String>| text.cloned().unwrap_or_default();
        Self {
            week: review.week,
            last_day: review.last_day,
            went_well: answer(note.and_then(|note| note.went_well.as_ref())),
            change: answer(note.and_then(|note| note.change.as_ref())),
            focus: answer(note.and_then(|note| note.focus.as_ref())),
            is_due: review.is_due,
        }
    }
}
