use super::{LETTERS_OF_A_TITLE, Page, Question, days_left, number_of, pace_of, percent, rounded};
use crate::big_goal::{BIG_GOAL, BigGoal};
use crate::context::BigGoalNow;
use crate::exchange::BIG_GOALS;
use crate::goal::GoalNow;
use crate::health::{Alarm, Health, MeasureNow};
use crate::library::{Item, ItemState, ItemType};
use crate::need::counted;
use crate::private::Private;
use crate::series::days_between;
use crate::text::{shortened, signed, value_text};
use crate::tracked::ENDURANCE;
use crate::vital::{self, PRESSURE};
use jiff::civil::Date;

const GOALS: usize = 10;
const DAYS_THAT_MATTER: usize = 10;
const NEEDS: usize = 20;
const VALUES: usize = 60;
const LETTERS_OF_A_REASON: usize = 120;

pub(super) fn goal_told(goal: &GoalNow, today: Date) -> String {
    let title = shortened(&goal.title, LETTERS_OF_A_TITLE);
    let number = number_of(goal.current, goal.target, &shortened(&goal.unit, 40));
    let (done, expected) = (percent(goal.progress), percent(goal.expected));
    let mut told = format!(
        "{title}: {number}, {done} done, {expected} expected by {today}, {}, due {}, {} (ref {})",
        pace_of(goal),
        goal.due,
        days_left(goal.days_left),
        goal.reference
    );
    if let Some(pace) = goal.per_week.filter(|_| !goal.is_reached()) {
        let late = goal.days_late().filter(|late| *late > 0);
        let late = late.map(|late| format!(", {} after it is due", counted(late, "day"))).unwrap_or_default();
        let reaches = goal.reaches_on.map(|day| format!(", would be reached on {day}{late}"));
        let reaches = reaches.unwrap_or_default();
        told += &format!(
            "\n  {} a week lately, {} needed{reaches}",
            rounded(pace),
            rounded(goal.needed_per_week)
        );
    }
    if let Some(plan) = &goal.plan {
        told += &format!("\n  Plan: {}", shortened(plan, LETTERS_OF_A_REASON));
    }
    told
}

pub(super) fn big_goals(question: &Question<'_>) -> Page {
    let goals = &question.snapshot.big_goals;
    let mut page = question.page("Big goals");
    let now =
        |goal: &&BigGoal| BigGoalNow::of(goal, question.snapshot, question.may_tell(goal.private())).told();
    let ahead = goals.ahead();
    let in_front: Vec<String> = goals.in_front().map(|goal| now(&goal)).collect();
    if ahead.is_empty() {
        page.say("There is no big goal now.");
    }
    let later: Vec<String> = ahead.iter().skip(in_front.len()).map(now).collect();
    page.some("In front", ["big goal", "big goals"], in_front, GOALS);
    page.some("Later", ["later big goal", "later big goals"], later, GOALS);
    let reached: Vec<String> = goals.reached().iter().rev().map(now).collect();
    page.some("Reached", ["reached big goal", "reached big goals"], reached, GOALS);
    let hidden = ahead.iter().filter_map(|goal| goal.private()).filter(|one| !question.may_tell(Some(*one)));
    question.hide(&mut page, BIG_GOALS, "number", &hidden.collect::<Vec<_>>());
    page.more = ahead
        .first()
        .map(|goal| format!("One in full: {}", question.caller.record(BIG_GOAL, &goal.reference)));
    page
}

pub(super) fn goals(question: &Question<'_>) -> Page {
    let goals = &question.snapshot.today.goals;
    let mut page = question.page("Goals");
    let shown = goals.iter().filter(|goal| question.may_tell(Private::of_goal(goal)));
    let shown: Vec<String> = shown.map(|goal| goal_told(goal, question.today())).collect();
    if shown.is_empty() {
        page.say(if goals.is_empty() { "There is no goal now." } else { "No other goal now." });
    }
    page.some("", ["goal", "goals"], shown, GOALS);
    let hidden = goals.iter().filter_map(Private::of_goal).filter(|one| !question.may_tell(Some(*one)));
    question.hide(&mut page, "goals", "goal", &hidden.collect::<Vec<_>>());
    page.never_tell("reached goals and measured points");
    let shown = goals.iter().find(|goal| question.may_tell(Private::of_goal(goal)));
    page.more =
        shown.map(|goal| format!("One goal in full: {}", question.caller.record("goal", &goal.reference)));
    page
}

pub(super) fn countdowns(question: &Question<'_>) -> Page {
    let countdowns = &question.snapshot.countdowns;
    let mut page = question.page("Days that matter");
    let line = |one: &crate::countdown::Countdown| {
        format!("{} (ref {})", shortened(&one.told, 2 * LETTERS_OF_A_TITLE), one.reference)
    };
    let active: Vec<String> = countdowns.active.iter().map(line).collect();
    if active.is_empty() {
        page.say("There is none yet.");
    }
    page.some("", ["day", "days"], active, DAYS_THAT_MATTER);
    let archived = countdowns.archived.len();
    if question.is_whole {
        page.part("Archived", countdowns.archived.iter().map(line).collect());
    } else if archived > 0 {
        page.never_tell(format!("{archived} archived"));
    }
    if !question.is_whole {
        page.more = Some(format!("More: {}", question.how("countdowns", "all")));
    }
    page
}

fn measure_line(measure: &MeasureNow) -> String {
    let unit = &measure.unit;
    let target = measure.target.map(|target| format!(", target {}", value_text(target, unit)));
    let pace = measure.per_week.map(|pace| format!(", {} a week", signed(pace)));
    let first = measure.since_first.map(|change| format!(", {} since the first", signed(change)));
    let reaches = measure.reaches_on.map(|day| format!(", would reach the target on {day}"));
    let more = [target, pace, reaches, first].into_iter().flatten().collect::<String>();
    format!("{}: {} on {}{more}", measure.name, value_text(measure.value, unit), measure.day)
}

fn told_line(health: &Health, name: &str) -> Option<String> {
    let told = health.told(name);
    if told.value.is_empty() || !health.is_shown(name) {
        return None;
    }
    let from = if told.from.is_empty() { String::new() } else { format!(" ({})", told.from) };
    let here = if told.here.is_empty() { &told.value } else { &told.here };
    let aim = if told.aim.is_empty() { String::new() } else { format!(", aim: {}", told.aim) };
    let minutes = told.under.strip_prefix("VO2max, ").filter(|_| name == ENDURANCE);
    let under = minutes.map(|minutes| format!(", {minutes} brisk this week")).unwrap_or_default();
    let is_very_high = name == PRESSURE
        && health.wellbeing.pressure.is_some_and(|now| {
            let high = now.highest_today;
            now.very_high_now.is_some()
                || high.is_some_and(|(upper, lower)| Alarm::of(upper, lower).is_some())
        });
    let next = if is_very_high { format!(". {}", told.next) } else { String::new() };
    Some(format!("{name}: {here}{under}{from}{aim}{next}"))
}

pub(super) fn health(question: &Question<'_>) -> Page {
    let health = &question.snapshot.health;
    let mut page = question.page("Health");
    let measures = || health.weight.iter().chain(&health.body_fat).chain(&health.tape);
    let mut lines: Vec<String> = measures().map(measure_line).collect();
    lines.extend(health.others.iter().filter_map(|now| told_line(health, &now.name)));
    if health.measure(ENDURANCE).is_none() {
        lines.extend(told_line(health, ENDURANCE));
    }
    if lines.is_empty() {
        page.say("Nothing has been measured yet.");
    }
    lines.extend(
        health
            .body_fat
            .as_ref()
            .filter(|_| health.body_fat_is_calculated)
            .map(|_| "Body fat is worked out from the tape, not measured".to_owned()),
    );
    let next = [("tape", health.tape_due), ("scale", health.weigh_due)];
    let next = next.into_iter().filter_map(|(what, day)| {
        let day = day?;
        let late = days_between(day, question.today());
        Some(match late {
            1.. => format!("{what}, {} late since {day}", counted(late, "day")),
            _ => format!("{what} on {day}"),
        })
    });
    let next = next.collect::<Vec<_>>().join(", ");
    lines.extend((!next.is_empty()).then(|| format!("Next: {next}")));
    page.part("", lines);
    if question.is_whole {
        for measure in measures().chain(&health.others) {
            let before = measure.points.iter().rev().skip(1);
            let before = before
                .map(|(day, value)| format!("{day}: {}", vital::told(&measure.name, *value, &measure.unit)));
            let title = format!("{} before, the newest first", measure.name);
            page.some(&title, ["earlier value", "earlier values"], before.collect(), VALUES);
        }
    } else {
        page.never_tell("earlier values");
        page.more = Some(format!("Earlier values: {}", question.how("health", "all")));
    }
    page
}

fn item_line(item: &Item) -> String {
    let title = shortened(&item.title, LETTERS_OF_A_TITLE);
    let by = item.by.as_ref().map(|by| format!(" by {}", shortened(by, 60))).unwrap_or_default();
    let rating = item.rating.map(|rating| format!(", rated {}", rounded(rating))).unwrap_or_default();
    let finished = item.finished.map(|day| format!(", finished {day}")).unwrap_or_default();
    let mut told =
        format!("{title}{by} (ref {}, {}{rating}{finished})", item.reference, item.item_type.name());
    let words = match item.state {
        ItemState::Done => item.takeaway.as_ref().map(|words| ("Remember", words)),
        _ => item.why.as_ref().map(|words| ("Why", words)),
    };
    if let Some((name, words)) = words {
        told += &format!("\n  {name}: {}", shortened(words, LETTERS_OF_A_REASON));
    }
    told
}

pub(crate) fn items<'a>(library: &'a crate::library::Library, which: Option<&str>) -> Option<Vec<&'a Item>> {
    let every = || library.items.iter();
    let Some(which) = which else { return Some(every().collect()) };
    let which = which.trim().to_lowercase();
    let singular = which.strip_suffix('s').unwrap_or(&which);
    let state = match which.as_str() {
        "now" => Some(ItemState::Now),
        "want" => Some(ItemState::Want),
        "done" => Some(ItemState::Done),
        _ => None,
    };
    if let Some(state) = state {
        return Some(library.in_state(state).collect());
    }
    let types = [ItemType::Book, ItemType::Film, ItemType::Article];
    let wanted = types.into_iter().find(|one| one.name() == singular)?;
    Some(every().filter(|item| item.item_type == wanted).collect())
}

pub(super) fn library(question: &Question<'_>) -> Option<Page> {
    let library = &question.snapshot.library;
    let items = items(library, question.which)?;
    let title = question.which.map_or("Library".to_owned(), |which| format!("Library, {which}"));
    let mut page = question.page(&title);
    let is_one_state = matches!(question.which, Some("now" | "want" | "done"));
    let of = |state: ItemState| -> Vec<String> {
        items.iter().filter(|item| item.state == state).map(|item| item_line(item)).collect()
    };
    let [now, want, done] = [ItemState::Now, ItemState::Want, ItemState::Done].map(of);
    page.say(&format!(
        "{} now, {} wanted, {} finished; {} finished this year in all",
        now.len(),
        want.len(),
        done.len(),
        library.finished_this_year
    ));
    let most = |usual: usize| if is_one_state { 25 } else { usual };
    page.some("Now", ["started one", "started ones"], now, most(10));
    page.some("Wanted", ["wanted one", "wanted ones"], want, most(7));
    page.some("Finished last", ["finished one", "finished ones"], done, most(5));
    page.more = Some(match question.is_whole {
        true => format!("One part: {}", question.how("library", "want")),
        false => format!(
            "More: {}. One part: {}, or done, now, book, film, article",
            question.how("library", "all"),
            question.how("library", "want")
        ),
    });
    Some(page)
}

pub(super) fn needs(question: &Question<'_>) -> Page {
    let (needs, goals) = (&question.snapshot.needs, &question.snapshot.today.goals);
    let mut page = question.page("What waits for the person");
    let shown = needs.iter().filter(|need| question.may_tell(Private::of_need(need, goals)));
    let shown: Vec<String> = shown.map(|need| shortened(&need.text, 2 * LETTERS_OF_A_TITLE)).collect();
    if shown.is_empty() {
        page.say("Nothing waits now.");
    }
    page.some("", ["thing", "things"], shown, NEEDS);
    let hidden = needs.iter().filter_map(|need| Private::of_need(need, goals));
    let hidden: Vec<Private> = hidden.filter(|one| !question.may_tell(Some(*one))).collect();
    question.hide(&mut page, "needs", "thing", &hidden);
    page
}
