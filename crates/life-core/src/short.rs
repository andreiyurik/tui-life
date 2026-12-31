mod days;
pub(crate) mod life;
pub(crate) mod money;
mod piece;
pub mod record;
mod tasks;

use self::piece::{Piece, Size, Tail};
use crate::brief;
use crate::caller::Caller;
use crate::capture::trimmed;
use crate::exchange::{self, AREAS};
use crate::filter::Filter;
use crate::goal::GoalNow;
use crate::need::counted;
use crate::private::Private;
use crate::project::PROJECT;
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::tasks::List;
use crate::text::{length_text, shortened, value_text, with_facts};
use crate::today::{Entry, EntryState};
use jiff::ToSpan;
use jiff::civil::Date;

pub const LETTERS_OF_A_TITLE: usize = 100;
pub const ALL: &str = "all";
const LETTERS_OF_A_PLACE: usize = 60;
const LETTERS_OF_A_TAG: usize = 30;
const MOST_TAGS: usize = 4;
pub const LETTERS_OF_A_SHORT_ANSWER: usize = 3_900;
const LETTERS_OF_A_PROJECT: usize = 4_900;
pub const LETTERS_OF_A_WHOLE_ANSWER: usize = 15_900;
const LINES_OF_A_WHOLE_ANSWER: usize = 200;

#[derive(Clone, Debug, Default)]
struct Part {
    title: String,
    lines: Vec<Piece>,
    left_out: usize,
    what: What,
}

type What = [&'static str; 2];

const EMPTY_ONES: What = ["empty part", "empty parts"];
const LARGE_PIECES_IN_A_LIST: usize = 5;
const LETTERS_OF_A_GOAL: usize = 40;
const LETTERS_OF_DETAILS: usize = 2_000;

#[derive(Clone, Debug)]
pub struct Page {
    title: String,
    words: Vec<String>,
    parts: Vec<Part>,
    never_told: Vec<String>,
    more: Option<String>,
    more_when_cut: Option<String>,
    pieces_in_a_page: usize,
    is_whole: bool,
    dropped: Vec<(What, usize)>,
}

impl Page {
    pub fn new(title: &str) -> Self {
        Self {
            title: shortened(title, 2 * LETTERS_OF_A_TITLE),
            words: Vec::new(),
            parts: Vec::new(),
            never_told: Vec::new(),
            more: None,
            more_when_cut: None,
            pieces_in_a_page: LARGE_PIECES_IN_A_LIST,
            is_whole: false,
            dropped: Vec::new(),
        }
    }

    pub fn say(&mut self, words: &str) {
        self.words.push(words.to_owned());
    }

    pub fn part(&mut self, title: &str, lines: Vec<String>) {
        self.some(title, ["line", "lines"], lines, usize::MAX);
    }

    fn some(&mut self, title: &str, what: What, lines: Vec<String>, most: usize) {
        self.pieces(title, what, lines.into_iter().map(Piece::from).collect(), most);
    }

    fn pieces(&mut self, title: &str, what: What, mut lines: Vec<Piece>, most: usize) {
        let most = if self.is_whole { LINES_OF_A_WHOLE_ANSWER } else { most };
        let left_out = lines.len().saturating_sub(most);
        lines.truncate(most);
        if !lines.is_empty() || left_out > 0 {
            let title = shortened(title, LETTERS_OF_A_TITLE);
            self.parts.push(Part { title, lines, left_out, what });
        }
    }

    fn never_tell(&mut self, what: impl Into<String>) {
        self.never_told.push(what.into());
    }

    pub fn markdown(&self) -> String {
        let mut text = format!("# {}\n", self.title);
        for words in &self.words {
            text += &format!("\n{words}\n");
        }
        for part in &self.parts {
            text += &if part.title.is_empty() { "\n".to_owned() } else { format!("\n## {}\n\n", part.title) };
            part.lines.iter().for_each(|line| text += &format!("- {}\n", line.told()));
            if part.lines.is_empty() && part.left_out == 0 {
                text += "- nothing\n";
            }
        }
        let foot = self.foot();
        if foot.is_empty() { text } else { format!("{text}\n{foot}\n") }
    }

    fn foot(&self) -> String {
        let mut counts: Vec<(What, usize)> = Vec::new();
        let left_out = self.parts.iter().map(|part| (part.what, part.left_out));
        for (left, more) in left_out.chain(self.dropped.iter().copied()).filter(|(_, count)| *count > 0) {
            match counts.iter_mut().find(|(what, _)| *what == left) {
                Some((_, count)) => *count += more,
                None => counts.push((left, more)),
            }
        }
        let counts = counts.into_iter().map(|([one, many], count)| match count {
            1 => format!("1 {one}"),
            count => format!("{count} {many}"),
        });
        let told: Vec<String> = counts.chain(self.never_told.iter().cloned()).collect();
        let is_cut = self.parts.iter().flat_map(|part| &part.lines).any(Piece::is_cut);
        let more = self.more_when_cut.as_ref().filter(|_| is_cut).or(self.more.as_ref());
        let more = more.map(String::as_str).unwrap_or_default();
        match (told.is_empty(), more.is_empty()) {
            (true, true) => String::new(),
            (true, false) => more.to_owned(),
            (false, true) => format!("Left out: {}.", told.join(", ")),
            (false, false) => format!("Left out: {}. {more}", told.join(", ")),
        }
    }

    fn fitted(mut self) -> String {
        let (letters, most_lines) = match self.is_whole {
            true => (LETTERS_OF_A_WHOLE_ANSWER, LINES_OF_A_WHOLE_ANSWER),
            false => (LETTERS_OF_A_SHORT_ANSWER, usize::MAX),
        };
        let room = Size { letters, lines: most_lines };
        let least =
            Size { letters: letters / self.pieces_in_a_page, lines: most_lines / self.pieces_in_a_page };
        loop {
            let text = self.markdown();
            let size = Size::of(&text);
            if size.beyond(room).is_nothing() {
                return text;
            }
            let over = size.beyond(room);
            let mut pieces: Vec<&mut Piece> = self
                .parts
                .iter_mut()
                .flat_map(|part| &mut part.lines)
                .filter(|one| !one.tails.is_empty())
                .collect();
            pieces.sort_by_key(|piece| std::cmp::Reverse(Size::of(&piece.told()).share_of(room)));
            if pieces.into_iter().any(|piece| piece.cut_by(over, least)) {
                continue;
            }
            let longest = (0..self.parts.len()).max_by_key(|at| self.parts[*at].lines.len());
            let Some(at) = longest else { return text };
            let part = &mut self.parts[at];
            if part.lines.is_empty() {
                self.parts.pop();
                self.dropped.push((EMPTY_ONES, 1));
                continue;
            }
            let (mut letters_over, mut lines_over) = (over.letters, over.lines);
            let mut most_removed = (part.lines.len() / 4).max(1);
            while most_removed > 0
                && (letters_over > 0 || lines_over > 0)
                && let Some(piece) = part.lines.pop()
            {
                let size = Size::of(&piece.told());
                letters_over = letters_over.saturating_sub(size.letters);
                lines_over = lines_over.saturating_sub(size.lines);
                part.left_out += 1;
                most_removed -= 1;
            }
            if part.lines.is_empty() {
                let part = self.parts.remove(at);
                self.dropped.push((part.what, part.left_out));
            }
        }
    }
}

struct Question<'a> {
    snapshot: &'a Snapshot,
    which: Option<&'a str>,
    is_whole: bool,
    names: Vec<Private>,
    caller: Caller,
}

impl Question<'_> {
    fn today(&self) -> Date {
        self.snapshot.today.day
    }

    fn page(&self, title: &str) -> Page {
        Page { is_whole: self.is_whole, ..Page::new(title) }
    }

    fn how(&self, area: &str, which: &str) -> String {
        self.caller.show(area, which)
    }

    fn next_month(&self) -> String {
        self.today().saturating_add(1.month()).strftime("%Y-%m").to_string()
    }

    fn one_list(&self) -> Option<String> {
        let tasks = &self.snapshot.tasks;
        let is_read_as_it = |list: &&List| {
            let named = Filter::List(list.reference.clone());
            Filter::read(&named.name(), tasks) == Some(named)
        };
        let known = || tasks.lists.iter().filter(|list| list.is_active()).filter(is_read_as_it);
        let list = known().find(|list| list.open > 0).or_else(|| known().next())?;
        Some(format!("~{}", list.reference))
    }

    fn one_project(&self) -> Option<&str> {
        let projects = &self.snapshot.projects.all;
        let named = projects.iter().find(|project| project.state.is_some()).or_else(|| projects.first())?;
        Some(&named.list)
    }

    fn may_tell(&self, private: Option<Private>) -> bool {
        private.is_none_or(|private| self.names.contains(&private))
    }

    fn hide(&self, page: &mut Page, area: &str, what: &str, hidden: &[Private]) {
        for private in Private::ALL {
            let count = hidden.iter().filter(|one| **one == private).count();
            if count > 0 {
                let name = private.name();
                let how = self.how(area, name);
                page.never_tell(format!("{} about {name}: {how}", counted(count as i64, what)));
            }
        }
    }
}

pub fn told(snapshot: &Snapshot, area: &str, which: Option<&str>, caller: Caller) -> Result<String, String> {
    if area == PROJECT {
        let mut brief = brief::read(snapshot, which)?;
        brief.name_private_goals_by_their_kind(&snapshot.private_goals);
        let letters = if brief.is_whole() { LETTERS_OF_A_WHOLE_ANSWER } else { LETTERS_OF_A_PROJECT };
        return Ok(brief.fitted(caller, letters));
    }
    if !AREAS.contains(&area) {
        return Err(exchange::unknown_area(area));
    }
    let asked = exchange::asked(snapshot, area, which);
    exchange::check(snapshot, area, asked.which)?;
    let question =
        Question { snapshot, which: asked.which, is_whole: asked.is_whole, names: asked.names, caller };
    Ok(page_of(&question, area)
        .ok_or_else(|| exchange::unclear(area, asked.which.unwrap_or_default()))?
        .fitted())
}

pub(crate) fn overview(snapshot: &Snapshot, area: &str, which: Option<&str>) -> String {
    let names = Private::ALL.to_vec();
    let question = Question { snapshot, which, is_whole: true, names, caller: Caller::Command };
    let page = page_of(&question, area).map(|page| Page { never_told: Vec::new(), more: None, ..page });
    page.map(Page::fitted).unwrap_or_default()
}

fn page_of(question: &Question<'_>, area: &str) -> Option<Page> {
    Some(match area {
        "tasks" => tasks::tasks(question)?,
        "board" => tasks::board(question)?,
        "matrix" => tasks::matrix(question)?,
        "timeline" => tasks::timeline(question)?,
        "projects" => tasks::projects(question),
        "calendar" => days::calendar(question)?,
        "journal" => days::journal(question)?,
        "focus" => days::focus(question)?,
        "statistics" => days::statistics(question)?,
        "habits" => days::habits(question)?,
        "review" => days::review(question)?,
        "money" => money::money(question)?,
        exchange::BIG_GOALS => life::big_goals(question),
        "goals" => life::goals(question),
        "countdowns" => life::countdowns(question),
        "health" => life::health(question),
        "library" => life::library(question)?,
        _ => life::needs(question),
    })
}

pub fn with_its_goals(snapshot: &Snapshot, private: Private, caller: Caller) -> String {
    let question = Question { snapshot, which: None, is_whole: false, names: vec![private], caller };
    let goals = snapshot.today.goals.iter().filter(|goal| Private::of_goal(goal) == Some(private));
    let goals: Vec<String> = goals.map(|goal| life::goal_told(goal, snapshot.today.day)).collect();
    let needs = snapshot.needs.iter();
    let needs = needs.filter(|need| Private::of_need(need, &snapshot.today.goals) == Some(private));
    let needs: Vec<String> = needs.map(|need| shortened(&need.text, 2 * LETTERS_OF_A_TITLE)).collect();
    let mut page = match private {
        Private::Money => money::this_month(&question),
        Private::Health => life::health(&question),
    };
    page.some("Goals", ["goal", "goals"], goals, 5);
    page.some("To look at", ["thing to look at", "things to look at"], needs, 6);
    page.fitted()
}

pub fn near(day: Date, today: Date) -> String {
    match days_between(today, day) {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        late @ ..-1 => format!("{} days late, {day}", -late),
        2..7 => day.strftime("%a %Y-%m-%d").to_string(),
        _ => day.to_string(),
    }
}

pub fn beside_what_fills_the_day(titles: &[&str]) -> String {
    match titles {
        [] => String::new(),
        [first, others @ ..] => {
            let more = if others.is_empty() { String::new() } else { format!(" and {} more", others.len()) };
            format!(", but the day may be filled by {}{more}", shortened(first, LETTERS_OF_A_GOAL))
        }
    }
}

pub fn days_left(days: i64) -> String {
    match days {
        0.. => format!("{} left", counted(days, "day")),
        _ => format!("{} over", counted(-days, "day")),
    }
}

pub fn pace_of(goal: &GoalNow) -> &'static str {
    match goal {
        goal if goal.is_reached() => "reached",
        goal if goal.on_track() => "on track",
        _ => "behind",
    }
}

pub fn number_of(current: f64, target: f64, unit: &str) -> String {
    let current = value_text(current, "");
    format!("{current} of {}", value_text(target, unit))
}

pub fn facts_of(entry: &Entry, snapshot: &Snapshot) -> Vec<String> {
    let mut facts: Vec<String> = Vec::new();
    facts.extend(entry.priority.map(|priority| format!("{} priority", priority.name())));
    facts.extend(entry.minutes.map(length_text));
    let place = snapshot.tasks.place_of(entry);
    facts.extend(place.map(|place| format!("in {}", shortened(&place, LETTERS_OF_A_PLACE))));
    facts.extend(entry.goal.as_ref().map(|goal| for_its_goal(goal, snapshot)));
    facts.extend(entry.last_day.map(|last| format!("until {last}")));
    facts.extend(entry.repeat.as_ref().map(ToString::to_string));
    let tags = entry.tags.iter().take(MOST_TAGS);
    facts.extend(tags.map(|tag| format!("#{}", shortened(tag, LETTERS_OF_A_TAG))));
    facts
}

pub fn for_its_goal(reference: &str, snapshot: &Snapshot) -> String {
    let goal = snapshot.today.goals.iter().find(|goal| goal.reference == reference);
    match (snapshot.private_goals.get(reference), goal) {
        (Some(private), _) => format!("for a goal about {}", private.name()),
        (None, Some(goal)) => format!("for {}", shortened(&goal.title, LETTERS_OF_A_GOAL)),
        (None, None) => format!("for goal {reference}"),
    }
}

fn done_told(entry: &Entry, snapshot: &Snapshot) -> String {
    let finished = snapshot.finishes.of_task(&entry.reference);
    let day = finished.map(|finished| format!(" {}", finished.day)).unwrap_or_default();
    let late = finished.map(|finished| finished.days_late).filter(|late| *late > 0);
    let late = late.map(|late| format!(", {} late", counted(late, "day"))).unwrap_or_default();
    format!("done{day}{late}")
}

fn rows_of_subtasks(entry: &Entry) -> Option<Tail> {
    let rows = entry.subtasks.iter().map(|subtask| {
        let mark = if subtask.state == EntryState::Done { "x" } else { " " };
        let text = shortened(&subtask.text, LETTERS_OF_A_TITLE);
        format!("- [{mark}] {text} (ref {})", subtask.reference)
    });
    (!entry.subtasks.is_empty()).then(|| Tail::rows(rows.collect(), "subtask"))
}

fn in_full(head: String, entry: &Entry) -> Piece {
    let details = entry.details.as_ref().map(|text| Tail::text(text, LETTERS_OF_DETAILS));
    let details = details.map(|tail| ("\n  details: ".to_owned(), tail));
    let subtasks = rows_of_subtasks(entry).map(|tail| (String::new(), tail));
    Piece { head, tails: details.into_iter().chain(subtasks).collect() }
}

fn task_line(entry: &Entry, snapshot: &Snapshot, shows_its_day: bool) -> String {
    let today = snapshot.today.day;
    let day = entry.final_day().filter(|last| *last < today).or(entry.day);
    let time = entry.time.as_ref().map(|time| format!(" {time}")).unwrap_or_default();
    let day = day.map(|day| format!("{}{time}", near(day, today)));
    let when = day.or_else(|| Some(format!("in {}", entry.month.as_ref()?)));
    let is_done = entry.state == EntryState::Done;
    let done = is_done.then(|| done_told(entry, snapshot));
    let (finished, all) = entry.subtasks_done_and_total();
    let subtasks = (all > 0).then(|| format!("{finished} of {all} subtasks done"));
    let details = entry.details.as_ref().map(|_| "has details".to_owned());
    let facts = std::iter::once(format!("ref {}", entry.reference));
    let facts =
        facts.chain(done).chain(when.filter(|_| shows_its_day && !is_done)).chain(facts_of(entry, snapshot));
    with_facts(&shortened(&entry.text, LETTERS_OF_A_TITLE), facts.chain(subtasks).chain(details).collect())
}

fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

fn rounded(value: f64) -> String {
    trimmed((value * 100.0).round() / 100.0)
}
