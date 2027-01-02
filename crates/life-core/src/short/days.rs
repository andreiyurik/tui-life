use super::{
    LETTERS_OF_A_TITLE, Page, Question, beside_what_fills_the_day, facts_of, for_its_goal, percent, rounded,
    task_line,
};
use crate::calendar::{Plan, period_from_text};
use crate::capture::trimmed;
use crate::exchange::{now_on, period_and_day};
use crate::focus::{Session, Share, Statistics as FocusSeen};
use crate::hours::{Stretch, UNKNOWN_LENGTH, free_on, hours_on};
use crate::journal::Journal;
use crate::need::counted;
use crate::private::Private;
use crate::review::{CountedIn, ReviewNote, monday_of};
use crate::snapshot::Snapshot;
use crate::statistics::{Counted, Statistics};
use crate::text::{length_text, shortened, signed_amount, with_facts};
use crate::today::{EntryState, EntryType};
use jiff::ToSpan;
use jiff::civil::{Date, Time};

const DAYS_SHOWN: i64 = 7;
const DAYS_IN_ALL: i64 = 60;
const THINGS_OF_A_DAY: usize = 8;
const WRITTEN: usize = 20;
const LATER: usize = 5;
const SHARES: usize = 8;
const HABITS: usize = 15;
const RECORDS: usize = 60;
const REVIEWS: usize = 4;
const LETTERS_OF_AN_ANSWER: usize = 90;

pub(super) fn calendar(question: &Question<'_>) -> Option<Page> {
    let (snapshot, today) = (question.snapshot, question.today());
    let ahead = if question.is_whole { DAYS_IN_ALL } else { DAYS_SHOWN };
    let (first, last) = match question.which {
        Some(which) => period_from_text(which, today)?,
        None => (today, today.saturating_add((ahead - 1).days())),
    };
    let title = format!("Calendar, {first} to {last}, free time from 07:00 to 21:00");
    let mut page = question.page(&title);
    let mut hidden = Vec::new();
    for day in first.series(1.day()).take_while(|day| *day <= last) {
        let mut plans: Vec<&Plan> = snapshot.calendar.on(day).iter().collect();
        plans.sort_by_key(|plan| (plan.starts().is_none(), plan.starts()));
        let (shown, private): (Vec<&Plan>, Vec<&Plan>) = plans
            .into_iter()
            .partition(|plan| question.may_tell(Private::of_plan(plan, &snapshot.today.goals)));
        hidden.extend(private.iter().filter_map(|plan| Private::of_plan(plan, &snapshot.today.goals)));
        let hours = hours_on(&snapshot.calendar, day);
        let mut lines: Vec<String> = shown.iter().map(|plan| plan_line(plan, &hours, snapshot)).collect();
        let more = lines.len().saturating_sub(THINGS_OF_A_DAY);
        if more > 0 && !question.is_whole {
            lines.truncate(THINGS_OF_A_DAY);
            lines.push(format!("and {more} more"));
        }
        let free = free_on(&snapshot.calendar, day);
        let free = free.iter().map(|free| format!("{} to {}", free.from, free.until));
        let free = free.collect::<Vec<_>>().join(", ");
        if lines.is_empty() && question.which.is_none() && question.is_whole {
            continue;
        }
        let filling: Vec<&str> =
            shown.iter().filter(|plan| plan.fills_the_day()).map(|plan| plan.text.as_str()).collect();
        let beside = beside_what_fills_the_day(&filling);
        lines.push(match free.is_empty() {
            true => "No free time".to_owned(),
            false => format!("Free: {free}{beside}"),
        });
        page.part(&day.strftime("%A %Y-%m-%d").to_string(), lines);
    }
    question.hide(&mut page, "calendar", "thing", &hidden);
    page.more = Some(format!("Other days: {}", question.how("calendar", &question.next_month())));
    Some(page)
}

fn plan_line(plan: &Plan, hours: &[(&Plan, Stretch)], snapshot: &Snapshot) -> String {
    let is_it = |other: &Plan| other.reference == plan.reference;
    let own = hours.iter().find(|(other, _)| is_it(other)).map(|(_, stretch)| *stretch);
    let meets = |stretch: &Stretch| own.is_some_and(|own| own.meets(*stretch));
    let at_once = hours.iter().find(|(other, stretch)| !is_it(other) && meets(stretch));
    let has_no_length = own.is_some() && plan.minutes.is_none();
    let until = plan.until.as_ref().map(|until| format!(" to {until}")).unwrap_or_default();
    let time = plan.time.as_ref().map(|time| format!("{time}{until} ")).unwrap_or_default();
    let kind = serde_json::to_value(plan.kind).unwrap_or_default();
    let facts = [
        Some(format!("ref {}", plan.reference)),
        kind.as_str().map(str::to_owned),
        plan.top.then(|| "the one thing".to_owned()),
        plan.priority.map(|priority| format!("{} priority", priority.name())),
        plan.minutes.map(length_text),
        has_no_length.then(|| format!("no length given, {} counted", length_text(UNKNOWN_LENGTH))),
        at_once.map(|(other, _)| format!("at the same time as {}", shortened(&other.text, 40))),
        plan.goal.as_ref().map(|goal| for_its_goal(goal, snapshot)),
        plan.last_day.map(|last| format!("until {last}")),
        plan.done.then(|| "done".to_owned()),
    ];
    time + &with_facts(&shortened(&plan.text, LETTERS_OF_A_TITLE), facts.into_iter().flatten().collect())
}

pub(super) fn journal(question: &Question<'_>) -> Option<Page> {
    let (snapshot, today) = (question.snapshot, question.today());
    let day = match question.which {
        Some(which) => crate::calendar::day_to_go(which, today, today)?,
        None => snapshot.journal.day,
    };
    let journal = Journal::with(&snapshot.entries, day, today);
    let mut page = question.page(&format!("Journal, {}", day.strftime("%A %Y-%m-%d")));
    let written = journal.entries.iter().map(|entry| {
        let time = entry.time.as_ref().map(|time| format!("{time} ")).unwrap_or_default();
        let mark = match (entry.entry_type, entry.state) {
            (EntryType::Note, _) => "note: ",
            (_, EntryState::Done) => "[x] ",
            _ => "[ ] ",
        };
        let facts = std::iter::once(format!("ref {}", entry.reference)).chain(facts_of(entry, snapshot));
        let details = entry.details.as_ref().map(|_| "has details".to_owned());
        let facts = facts.chain(details).collect();
        format!("{mark}{time}{}", with_facts(&shortened(&entry.text, 4 * LETTERS_OF_A_TITLE), facts))
    });
    let written: Vec<String> = written.collect();
    if written.is_empty() {
        page.say("Nothing is written on this day.");
    }
    page.some("", ["entry of the day", "entries of the day"], written, WRITTEN);
    let matters = snapshot.countdowns.on(day).map(|(_, label)| shortened(&label, LETTERS_OF_A_TITLE));
    page.part("Days that matter", matters.collect());
    let later = journal.later.iter().filter(|entry| entry.day.is_some());
    let later = later.map(|entry| task_line(entry, snapshot, true)).collect();
    page.some("Comes later", ["thing that comes later", "things that come later"], later, LATER);
    let another =
        format!("Another day: {}", question.how("journal", &day.yesterday().unwrap_or(day).to_string()));
    let long = journal.entries.iter().find(|entry| entry.details.is_some());
    let long =
        long.map(|entry| format!("One in full: {}", question.caller.record("entry", &entry.reference)));
    page.more = Some(std::iter::once(another).chain(long).collect::<Vec<_>>().join(". "));
    Some(page)
}

fn period(question: &Question<'_>) -> Option<(crate::focus::Period, Date)> {
    period_and_day(question.which.unwrap_or("week"), question.today())
}

fn compared(before: u32) -> String {
    format!("{} in the time before", length_text(before))
}

fn shares(shares: &[Share]) -> Vec<String> {
    let told = |share: &Share| {
        let title = shortened(&share.title, LETTERS_OF_A_TITLE);
        let reference = share.reference.as_ref().map(|reference| format!(" (ref {reference})"));
        format!("{title}: {}{}", length_text(share.minutes), reference.unwrap_or_default())
    };
    shares.iter().map(told).collect()
}

pub(super) fn focus(question: &Question<'_>) -> Option<Page> {
    let (period, day) = period(question)?;
    let snapshot = question.snapshot;
    let seen: FocusSeen = snapshot.focus.statistics(period, day, question.today().to_datetime(Time::MAX));
    let mut page = question.page(&format!("Time in Monk mode, {} to {}", seen.first, seen.last));
    let busiest = seen
        .busiest_hours()
        .map(|(from, to)| format!(", busiest from {from:02}:00 to {to:02}:00"))
        .unwrap_or_default();
    page.say(&format!(
        "{} in {} rounds, {}{busiest}",
        length_text(seen.total.minutes),
        seen.total.rounds,
        compared(seen.before.minutes)
    ));
    page.some("By list", ["list", "lists"], shares(&seen.lists), SHARES);
    page.some("By task", ["task", "tasks"], shares(&seen.tasks), SHARES);
    page.some("By tag", ["tag", "tags"], shares(&seen.tags), SHARES);
    let records: Vec<&Session> = snapshot.focus.between(seen.first, seen.last).collect();
    let mut more = Vec::new();
    if question.is_whole {
        let line = |one: &&Session| {
            let time = one.time.as_ref().map(|time| format!(" {time}")).unwrap_or_default();
            let title = shortened(one.name(), LETTERS_OF_A_TITLE);
            format!("{}{time} {}, {title} (ref {})", one.day, length_text(one.minutes), one.reference)
        };
        let lines = records.iter().rev().map(line).collect();
        page.some("Records, the newest first", ["record", "records"], lines, RECORDS);
    } else if !records.is_empty() {
        page.never_tell(counted(records.len() as i64, "single record"));
        let which = format!("{} all", question.which.unwrap_or("week"));
        more.push(format!("Records: {}", question.how("focus", &which)));
    }
    more.push(format!("Other periods: {}", question.how("focus", "last week")));
    page.more = Some(more.join(". "));
    Some(page)
}

fn counts(counts: &[Counted]) -> String {
    let told = counts.iter().take(SHARES).map(|one| format!("{} {}", shortened(&one.title, 40), one.count));
    told.collect::<Vec<_>>().join(", ")
}

pub(super) fn statistics(question: &Question<'_>) -> Option<Page> {
    let (period, day) = period(question)?;
    let seen = Statistics::of(question.snapshot, period, day, now_on(question.snapshot));
    let tasks = &seen.tasks;
    let mut page = question.page(&format!("Statistics, {} to {}", seen.first, seen.last));
    let mut lines = vec![
        format!("Tasks finished: {}, {} in the time before", tasks.finished, tasks.finished_before),
        format!("{} on time, {} late, {} without a date", tasks.on_time, tasks.late, tasks.without_a_date),
    ];
    for (name, all) in
        [("By list", &tasks.lists), ("By tag", &tasks.tags), ("By priority", &tasks.priorities)]
    {
        lines.extend((!all.is_empty()).then(|| format!("{name}: {}", counts(all))));
    }
    let focus = &seen.focus;
    lines.push(format!(
        "Time in Monk mode: {}, {}",
        length_text(focus.total.minutes),
        compared(focus.before.minutes)
    ));
    page.part("", lines);
    let habits = seen.habits.iter().map(|habit| {
        let asked = habit.days_asked.map(|asked| format!(" of {asked}")).unwrap_or_default();
        let amount = habit.amount.as_ref().map(|amount| format!(", {amount} in all")).unwrap_or_default();
        let title = shortened(&habit.title, LETTERS_OF_A_TITLE);
        format!("{title}: {}{asked} days{amount} (ref {})", habit.days_done, habit.reference)
    });
    page.some("Habits", ["habit", "habits"], habits.collect(), HABITS);
    page.never_tell("single days");
    page.more = Some(format!("Other periods: {}", question.how("statistics", "last month")));
    Some(page)
}

pub(super) fn habits(question: &Question<'_>) -> Option<Page> {
    let (period, day) = period(question)?;
    let (first, last) = (period.first(day), period.last(day));
    let today = &question.snapshot.today;
    let mut page = question.page(&format!("Habits, {first} to {last}"));
    let line = |habit: &crate::habit::HabitToday| {
        let title = shortened(&habit.title, LETTERS_OF_A_TITLE);
        let aim = format!("asked for {} days a week", trimmed(habit.per_week));
        let progress = habit.progress_on(today.day).filter(|_| habit.is_active());
        let now = match (habit.done_today, progress) {
            _ if !habit.is_active() => habit.state.name().to_owned(),
            (true, _) => "done today".to_owned(),
            (false, Some(progress)) => format!("{progress} today"),
            (false, None) => "not done today".to_owned(),
        };
        let done = counted(habit.done_between(first, last) as i64, "day");
        let cue = habit.cue.as_ref().map(|cue| format!(", {}", shortened(cue, 60))).unwrap_or_default();
        let strength = percent(habit.strength);
        format!("{title}: {done} done, {aim}, {now}, strength {strength}{cue} (ref {})", habit.reference)
    };
    page.some("", ["habit", "habits"], today.habits.iter().map(line).collect(), HABITS);
    if today.habits.is_empty() {
        page.say("There is no habit yet.");
    }
    if question.is_whole {
        page.part("Paused and archived", today.resting.iter().map(line).collect());
    } else if !today.resting.is_empty() {
        page.never_tell(format!("{} paused or archived", today.resting.len()));
    }
    page.never_tell("the amount of each day");
    page.more = Some(match question.is_whole {
        true => match today.habits.first() {
            Some(habit) => {
                format!("One habit, day by day: {}", question.caller.record("habit", &habit.reference))
            }
            None => String::new(),
        },
        false => {
            format!(
                "More: {}. Other periods: {}",
                question.how("habits", "all"),
                question.how("habits", "month")
            )
        }
    });
    Some(page)
}

fn answers(note: &ReviewNote, letters: usize) -> String {
    let named = [("went well", &note.went_well), ("change", &note.change), ("focus", &note.focus)];
    let told = named
        .into_iter()
        .filter_map(|(name, answer)| Some(format!("{name}: {}", shortened(answer.as_ref()?, letters))));
    let told = told.collect::<Vec<_>>().join("; ");
    if told.is_empty() { "no answers".to_owned() } else { told }
}

pub(super) fn review(question: &Question<'_>) -> Option<Page> {
    let snapshot = question.snapshot;
    let week = match question.which {
        Some(which) => {
            crate::calendar::day_to_go(which, question.today(), question.today()).map(monday_of)?
        }
        None => snapshot.review.week,
    };
    let review = snapshot.review_of(week);
    let (done, planned) = review.tasks_done_and_total();
    let mut page = question.page(&format!("Week {} to {}", review.week, review.last_day));
    let told = |amount: u32| match review.effort.counted_in {
        CountedIn::Minutes => length_text(amount),
        CountedIn::Tasks => counted(i64::from(amount), "task"),
    };
    let mut lines = vec![
        format!("Tasks: {done} done of {planned} planned"),
        format!(
            "On goals {}, on the rest {}",
            told(review.effort.total_on_goals()),
            told(review.effort.total_rest())
        ),
        format!(
            "Time in Monk mode: {}, {}",
            length_text(review.focus.minutes),
            compared(review.focus_before.minutes)
        ),
    ];
    let habits =
        review.habits.iter().take(HABITS).map(|habit| {
            format!("{} {}/{}", shortened(&habit.title, 40), habit.done, trimmed(habit.per_week))
        });
    let habits = habits.collect::<Vec<_>>().join(", ");
    lines.extend((!habits.is_empty()).then(|| format!("Habits: {habits}")));
    if !review.finished.is_empty() {
        let finished = review.finished.iter().take(LATER).map(|title| shortened(title, 60));
        lines.push(format!("Finished: {}", finished.collect::<Vec<_>>().join(", ")));
    }
    if question.names.contains(&Private::Money) {
        let sums = [("in", review.income), ("out", review.spent)];
        let sums = sums.map(|(way, sum)| format!("{} {way}", signed_amount(sum).trim_start_matches('+')));
        lines.push(format!("Money: {}, in {}", sums.join(", "), review.currency));
    }
    if let Some(change) = review.weight_change.filter(|_| question.names.contains(&Private::Health)) {
        lines.push(format!("Weight: {} kg", crate::text::signed(change)));
    }
    page.part("", lines);
    let side = |reference: &str| {
        let goal = snapshot.today.goals.iter().find(|goal| goal.reference == reference)?;
        Private::of_goal(goal)
    };
    let (goals, private): (Vec<_>, Vec<_>) =
        review.goals.iter().partition(|goal| question.may_tell(side(&goal.reference)));
    let goals = goals.into_iter().map(|goal| {
        let pace = if goal.on_track { "on track" } else { "behind" };
        let (before, after) = (rounded(goal.before), rounded(goal.after));
        let title = shortened(&goal.title, LETTERS_OF_A_TITLE);
        format!("{title}: {before} to {after} {}, {pace} (ref {})", shortened(&goal.unit, 40), goal.reference)
    });
    page.some("Goals", ["goal", "goals"], goals.collect(), SHARES);
    let answered = match &review.note {
        Some(note) => answers(note, 4 * LETTERS_OF_AN_ANSWER),
        None => "not written yet: went well, change, focus".to_owned(),
    };
    page.part("Answers", vec![answered]);
    let earlier = review.earlier.iter();
    let earlier = earlier.map(|note| format!("{}: {}", note.week, answers(note, LETTERS_OF_AN_ANSWER)));
    page.some("Reviews before", ["earlier review", "earlier reviews"], earlier.collect(), REVIEWS);
    let hidden: Vec<Private> = private.iter().filter_map(|goal| side(&goal.reference)).collect();
    question.hide(&mut page, "review", "goal", &hidden);
    for private in Private::ALL.into_iter().filter(|private| !question.names.contains(private)) {
        let what = if private == Private::Money { "spending" } else { "weight" };
        page.never_tell(format!("{what}: {}", question.how("review", private.name())));
    }
    let before = review.week.saturating_sub(7.days()).to_string();
    page.more = Some(format!("Another week: {}", question.how("review", &before)));
    Some(page)
}
