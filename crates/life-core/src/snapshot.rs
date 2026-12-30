use crate::big_goal::{self, BigGoals};
use crate::calendar::Calendar;
use crate::capture::{Known, KnownHabit, KnownThing};
use crate::countdown::Countdowns;
use crate::focus::Focus;
use crate::goal::private_ones;
use crate::health::Health;
use crate::journal::Journal;
use crate::library::Library;
use crate::link::Links;
use crate::money::{Book, Money};
use crate::need::{Need, needs};
use crate::private::Private;
use crate::project::Projects;
use crate::review::{Review, Sources, Weeks};
use crate::series;
use crate::statistics::Finishes;
use crate::store::Store;
use crate::tasks::Tasks;
use crate::timer::Subject;
use crate::today::{Entry, HabitToday, Today, every_entry, find_among};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub entries: Vec<Entry>,
    pub today: Today,
    pub tasks: Tasks,
    pub projects: Projects,
    pub big_goals: BigGoals,
    pub links: Links,
    pub journal: Journal,
    pub calendar: Calendar,
    pub health: Health,
    pub money: Money,
    pub library: Library,
    pub review: Review,
    pub weeks: Weeks,
    pub focus: Focus,
    pub finishes: Finishes,
    pub countdowns: Countdowns,
    pub needs: Vec<Need>,
    pub known: Known,
    pub private_goals: BTreeMap<String, Private>,
}

fn things(tasks: &Tasks, today: &Today) -> Vec<KnownThing> {
    let is_inside = |entry: &&Entry| entry.is_open_task() && !entry.stands_alone();
    let entries = tasks
        .open
        .iter()
        .flat_map(|entry| std::iter::once(entry).chain(entry.subtasks.iter().filter(is_inside)));
    let entries = entries.map(|entry| KnownThing { title: entry.text.clone(), subject: Subject::of(entry) });
    let habits = today.habits.iter().map(|habit| KnownThing {
        title: habit.title.clone(),
        subject: Subject::Habit(habit.reference.clone()),
    });
    entries.chain(habits).collect()
}

fn habits(today: &Today) -> Vec<KnownHabit> {
    let known = |habit: &HabitToday| KnownHabit {
        reference: habit.reference.clone(),
        title: habit.title.clone(),
        daily: habit.daily.clone(),
    };
    today.habits.iter().map(known).collect()
}

impl Snapshot {
    pub fn of(store: &Store, day: Date, journal_day: Date) -> Self {
        let measures = series::measures(store);
        let book = Book::of(store);
        let entries = every_entry(store, day);
        let today = Today::with(store, &entries, &measures, &book, day);
        let health = Health::of(store, &measures, &today.goals, day);
        let money = Money::of(store, &book, day);
        let library = Library::of(store, day);
        let tasks = Tasks::of(store, &entries);
        let focus = Focus::of(store, &entries, &tasks);
        let countdowns = Countdowns::of(store, day);
        let finishes = Finishes::of(store, &tasks, &TimeZone::system());
        let projects = Projects::of(store, &tasks, &entries, &focus, day);
        let big_goals = BigGoals::of(&big_goal::Sources {
            store,
            entries: &entries,
            tasks: &tasks,
            projects: &projects,
            focus: &focus,
            measures: &measures,
            book: &book,
            today: day,
        });
        let weeks = Weeks::of(&Sources {
            store,
            entries: &entries,
            measures: &measures,
            book: &book,
            today: &today,
            library: &library,
            focus: &focus,
            leads: &big_goals.leads,
        });
        let review = weeks.review_now(&today, &entries);
        let mut known = Known::of(&book, &measures, &today.goals, day);
        for budgeted in &money.categories {
            known.categories.entry(budgeted.category.clone()).or_default();
        }
        known.lists.clone_from(&tasks.lists);
        known.tags.clone_from(&tasks.tags);
        known.things = things(&tasks, &today);
        known.habits = habits(&today);
        known.projects = Projects::recorded(store);
        known.big_goals = BigGoals::known(store);
        known.names_of_big_goals = store.names_ever_used(big_goal::BIG_GOAL).map(str::to_owned).collect();
        known.learn_the_numbers_of(&big_goals);
        Self {
            needs: needs(&today.goals, &projects, &health, &money, &review, day),
            private_goals: private_ones(store, &measures, &book),
            known,
            focus,
            projects,
            big_goals,
            links: Links::of(store),
            tasks,
            journal: Journal::with(&entries, journal_day, day),
            calendar: Calendar::of(&entries, &money.bills, &today.goals, &countdowns.active, day),
            finishes,
            countdowns,
            today,
            health,
            money,
            library,
            review,
            weeks,
            entries,
        }
    }

    pub fn entry(&self, reference: &str) -> Option<Entry> {
        find_among(&self.entries, reference, self.today.day)
    }

    pub fn review_of(&self, week: Date) -> Review {
        if week == self.review.week { self.review.clone() } else { self.weeks.review(week, &self.today) }
    }

    pub fn first_steps(&self) -> Vec<&'static str> {
        [
            (self.health.weight.is_some(), "weight 82.4"),
            (!self.money.accounts.is_empty(), "balance bank 900 usd"),
            (!self.today.goals.is_empty(), "goal Spanish 0..500 words @06-01"),
            (!self.today.habits.is_empty(), "habit Read 20 pages, in bed"),
        ]
        .into_iter()
        .filter_map(|(is_ready, example)| (!is_ready).then_some(example))
        .collect()
    }
}
