use crate::theme::Palette;
use jiff::civil::Date;
use life_core::big_goal::{
    BIG_GOAL, MILESTONE, Plan, SIGNS, aim_in, aim_typed, by_from_text, by_told, unclear_day,
};
use life_core::capture::{Known, day_from_text, day_of_countdown, trimmed};
use life_core::countdown::CountdownType;
use life_core::event::json;
use life_core::focus::Session;
use life_core::goal::GoalNow;
use life_core::money::capitalized;
use life_core::occurrence::series_and_day;
use life_core::project::PROJECT;
use life_core::remind::{Reminder, reminders_told};
use life_core::repeat::Repeat;
use life_core::schema::{self, Field, FieldType, STAGES, slug, value_from_text};
use life_core::tasks::{INBOX, new_list};
use life_core::text::{short_length, value_text};
use life_core::{Change, Fields, fields};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::cmp::Reverse;

const WIDTH: i32 = 84;
const LABEL_WIDTH: u32 = 24;
const KEYS: &str = "Tab next, Enter save, Esc cancel";
const KEYS_TO_NEXT: &str = "Enter next, Esc cancel";
const KEYS_AT_THE_END: &str = "Enter save, Esc cancel";
const KEYS_FOR_A_SERIES: &str = "Tab next, Enter save every one";
const ONLY_THIS_ONE: &str = "Ctrl+o saves only this one";
const MOST_OFFERS: usize = 6;
const NEEDED: &str = "needed";
const NEW_LINE: &str = " ⏎ ";

struct Line {
    field: &'static Field,
    row: View,
    label: Text,
    input: Input,
    before: String,
}

pub struct Form {
    panel: View,
    title: Text,
    aside: Text,
    is_series: bool,
    hint: Text,
    lines: Vec<Line>,
    kind: &'static str,
    reference: Option<String>,
    defaults: Fields,
    values: Fields,
    at: Cell<usize>,
    categories: Vec<String>,
    offers: Vec<Text>,
    offered: RefCell<Vec<String>>,
}

pub struct Context<'a> {
    pub today: Date,
    pub known: &'a Known,
    pub goals: &'a [GoalNow],
    pub sessions: &'a [Session],
}

fn is_hidden(kind: &str, field: &str, is_new: bool, is_series: bool, is_one_of_many: bool) -> bool {
    match (kind, field) {
        ("entry", "last_day") => is_series || is_one_of_many,
        ("entry", "repeat") => is_one_of_many,
        (BIG_GOAL, "title" | "done_when" | "by" | "obstacle" | "why") => false,
        (BIG_GOAL, "target" | "unit" | "start" | "accounts" | "sign") => is_new,
        (BIG_GOAL, _) | (MILESTONE, "big_goal") => true,
        (_, "snooze" | "order") | ("project", "list") => true,
        ("project", "state") => false,
        (_, "state" | "begin" | "since" | "added" | "finished" | "week")
        | ("measure", "name" | "day" | "unit" | "readings") => true,
        ("goal", "measure") | ("account", "name") | ("entry", "parent") => true,
        ("budget", "category") => !is_new,
        _ => false,
    }
}

fn label(kind: &str, field: &str) -> String {
    match (kind, field) {
        ("project", "state") => "Stage",
        ("project", "purpose") => "What it is for",
        ("project", "waiting_for") => "Waits for",
        ("project", "ask_on") => "Ask again on",
        ("review", "went_well") => "What went well?",
        ("review", "change") => "What will you change?",
        ("review", "focus") => "What matters next week?",
        (BIG_GOAL, "title") => "What",
        (BIG_GOAL, "done_when") => "Done when?",
        (BIG_GOAL, "by") => "By when?",
        (BIG_GOAL, "obstacle") => "What may stop you?",
        (BIG_GOAL, "why") => "Why",
        (BIG_GOAL, "target") => "The number to reach",
        (BIG_GOAL, "start") => "It began at",
        (BIG_GOAL, "unit") => "Counted in",
        (BIG_GOAL, "accounts") => "Accounts that count",
        (BIG_GOAL, "sign") => "Sign on the top",
        (MILESTONE, "by") => "By when",
        ("goal", "due") => "By when",
        ("goal", "plan") => "If-then plan",
        ("goal", "why") => "Why it matters",
        ("habit", "per_week") => "Times a week",
        ("habit", "amount") => "Amount a day",
        ("habit", "unit") => "Counted in",
        ("habit", "portion") => "One press adds",
        ("habit", "cue") => "After or when",
        ("habit", "part_of_day") => "Part of the day",
        ("habit", "remind") => "Remind me at",
        ("countdown", "repeat") => "Repeats",
        ("countdown", "show") => "In the Cockpit",
        ("countdown", "remind") => "Remind me",
        ("bill", "every") => "Repeats every",
        ("bill", "next") => "Next payment",
        ("item", "why") => "Why you want it",
        ("item", "takeaway") => "One thing to remember",
        ("transaction", "to") => "To account",
        ("transaction", "received") => "Amount received",
        ("entry", "top") => "Most important",
        ("entry", "minutes") => "How long",
        ("entry", "repeat") => "Repeats",
        ("entry", "remind") => "Remind me",
        ("focus", "minutes") => "How long",
        ("focus", "time") => "Began at",
        ("focus", "entry") => "Task",
        ("focus", "round") => "Whole round",
        _ => return capitalized(&field.replace('_', " ")),
    }
    .to_owned()
}

pub fn help(kind: &str, field: &Field) -> String {
    match (kind, field.name) {
        (BIG_GOAL, "title") => "Like: Buy a house, Ride across all Japan".to_owned(),
        (BIG_GOAL, "done_when") => "60000 usd, 100000 subscribers, or in words".to_owned(),
        (BIG_GOAL, "by") => "2031, summer 2029, in 3 years. Empty: no day".to_owned(),
        (BIG_GOAL, "obstacle") => "The one thing most likely to stop you. Empty: skip".to_owned(),
        (BIG_GOAL, "why") => "In your own words. You see it again on the top".to_owned(),
        (BIG_GOAL, "target") => "Like 5000 km or 60000 usd. Empty: no number".to_owned(),
        (BIG_GOAL, "start") => "Only for a number that has to fall, like a debt".to_owned(),
        (BIG_GOAL, "unit") => "A currency, or what is counted: subscribers, km".to_owned(),
        (BIG_GOAL, "accounts") => "Names with commas. Their sum is how far you are".to_owned(),
        (BIG_GOAL, "sign") => SIGNS.join(", "),
        (MILESTONE, "title") => "A number like 10 000 closes by itself".to_owned(),
        (MILESTONE, "by") => "2031, summer 2029, in 3 years. Empty: no day".to_owned(),
        ("goal", "plan") => "If it is 8:00, I open the editor before the mail".to_owned(),
        ("habit", "cue") => "Something that already happens, like: after coffee".to_owned(),
        ("habit", "amount") => "Like 8 glasses or 30 min. Empty: done or not".to_owned(),
        ("habit", "unit") => "What is counted: glasses, pages, min".to_owned(),
        ("habit", "portion") => "Empty: 1 of a few things, or all at once".to_owned(),
        ("habit", "part_of_day") => "Empty, morning, afternoon or evening".to_owned(),
        ("habit", "remind") => "Empty: never. Or 9:00, 18:30".to_owned(),
        ("countdown", "day") => "2027-05-12, 05-12 or 3 apr 1996".to_owned(),
        ("countdown", "type") => "day, birthday, anniversary, or since to count up".to_owned(),
        ("countdown", "repeat") => "Empty: once, a birthday every year".to_owned(),
        ("countdown", "show") => "always, on the day, or 7 days before".to_owned(),
        ("countdown", "pinned") => "yes keeps it first in the Cockpit".to_owned(),
        ("countdown", "remind") => "Empty: never. Or 9:00, 1d 18:00".to_owned(),
        ("review", _) => "One line is enough".to_owned(),
        ("entry", "details") => "Anything worth keeping. ⏎ starts a new line".to_owned(),
        ("entry", "last_day") => "The last day of something longer: fri or 01-09".to_owned(),
        ("entry", "section") => "A part of the list, like Website".to_owned(),
        ("focus", "note") => "What it was about, mostly when there is no task".to_owned(),
        ("project", "state") => "idea, active, waiting or done".to_owned(),
        ("project", "purpose") => "And when it is finished. ⏎ starts a new line".to_owned(),
        ("project", "waiting_for") => "What or whom, only while it waits".to_owned(),
        ("project", "ask_on") => "The day to ask again, only while it waits".to_owned(),
        ("list", "folder") => "Lists with the same folder stay together".to_owned(),
        (_, _) => match field.field_type {
            FieldType::Day => "A day: 2027-06-01, 06-01, fri or tomorrow".to_owned(),
            FieldType::RefTo("goal") => "The first letters of a goal".to_owned(),
            FieldType::RefTo("list") => "A list, or a new name for a new list".to_owned(),
            FieldType::Minutes => "45m, 2h or 1h30m".to_owned(),
            FieldType::Repeat => "every 3 days, every mon, every last fri".to_owned(),
            FieldType::Reminders => "10m, 1h, 1d or 9:00, several with commas".to_owned(),
            FieldType::Slugs => "Short names with commas: calls, deep-work".to_owned(),
            FieldType::Names => "Names with commas: To do, Waiting".to_owned(),
            FieldType::RefTo("entry") => "The first letters of an open task".to_owned(),
            FieldType::RefTo("habit") => "The first letters of a habit".to_owned(),
            FieldType::RefTo(_) => "The first letters of an account".to_owned(),
            FieldType::Flag => "yes or no".to_owned(),
            FieldType::Slug => "One or two words, like eating-out".to_owned(),
            other => capitalized(&schema::describe(other).replace(" in quotes", "")),
        },
    }
}

fn defaults(kind: &str, context: &Context<'_>) -> Fields {
    let (today, currency) = (context.today, &context.known.currency);
    match kind {
        "goal" => fields! { "state": "active", "begin": today, "start": 0 },
        "habit" => fields! { "state": "active", "since": today, "per_week": 7 },
        "account" => fields! { "state": "open", "type": "bank", "currency": currency },
        "budget" => fields! { "currency": currency },
        "bill" => fields! { "state": "active", "every": "month", "currency": currency },
        "list" => fields! { "state": "active" },
        "focus" => fields! { "day": today },
        "countdown" => fields! { "state": "active", "type": "day" },
        "item" => fields! { "state": "want", "type": "book", "added": today },
        _ => Fields::new(),
    }
}

fn shown(field: &Field, value: Option<&life_core::event::Value>, context: &Context<'_>) -> String {
    let Some(value) = value else { return String::new() };
    if let (FieldType::RefTo("goal"), Some(reference)) = (field.field_type, value.as_str())
        && let Some(goal) = context.goals.iter().find(|goal| goal.reference == reference)
    {
        return goal.title.clone();
    }
    if let (FieldType::RefTo("list"), Some(reference)) = (field.field_type, value.as_str())
        && let Some(list) = context.known.lists.iter().find(|list| list.reference == reference)
    {
        return list.title.clone();
    }
    if let (FieldType::RefTo("entry" | "habit"), Some(reference)) = (field.field_type, value.as_str()) {
        let is_about = |session: &&Session| {
            [&session.entry, &session.habit].into_iter().flatten().any(|thing| thing == reference)
        };
        let named = context.sessions.iter().find(is_about).and_then(|session| session.title.clone());
        return named.unwrap_or_else(|| reference.to_owned());
    }
    if let (FieldType::Minutes, Some(minutes)) = (field.field_type, value.as_u64()) {
        return short_length(minutes as u32);
    }
    if let Some(names) = value.as_array() {
        return names.iter().filter_map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
    }
    match (value.as_str(), value.as_f64(), value.as_bool()) {
        (Some(text), _, _) => text.lines().collect::<Vec<_>>().join(NEW_LINE),
        (_, Some(number), _) => trimmed(number),
        (_, _, Some(flag)) => if flag { "yes" } else { "no" }.to_owned(),
        _ => String::new(),
    }
}

impl Form {
    pub fn new(
        app: &App,
        palette: Palette,
        kind: &'static str,
        reference: Option<String>,
        values: Option<Fields>,
        context: &Context<'_>,
    ) -> Option<Self> {
        let is_new = reference.is_none();
        let mut defaults = if is_new { defaults(kind, context) } else { Fields::new() };
        let mut values = values.unwrap_or_default();
        if is_new {
            defaults.extend(values);
            values = defaults.clone();
        }
        let panel = View::new(app).absolute().padding_x(3).padding_y(1);
        let own_type = values.get("type").and_then(|own_type| own_type.as_str()).filter(|_| kind == "entry");
        let text = |name: &str| values.get(name).and_then(|value| value.as_str());
        let measured = text("name").zip(text("day")).filter(|_| kind == "measure");
        let named = kind.replace('_', " ");
        let name = match measured {
            Some((name, day)) => {
                let day = day.parse::<Date>().map(|day| day.strftime("%-d %B %Y").to_string());
                let title = capitalized(&name.replace('-', " "));
                format!("{title} on {}", day.unwrap_or_default())
            }
            None => capitalized(own_type.unwrap_or(&named)),
        };
        let title = Text::new(app, if is_new { format!("New {named}") } else { name }).bold().grow(1.0);
        let is_series = values.contains_key("repeat") && reference.is_some();
        let is_one_of_many = reference.as_deref().is_some_and(|name| series_and_day(name).is_some());
        let aside = Text::new(
            app,
            match () {
                () if is_series => ONLY_THIS_ONE,
                () if is_one_of_many => "Only this one",
                () => "",
            },
        );
        panel.add(&View::new(app).row().height(1).child(&title).child(&aside)).add(&Text::new(app, " "));
        let lines: Vec<Line> = schema::kind(kind)?
            .fields
            .iter()
            .filter(|field| !is_hidden(kind, field.name, is_new, is_series, is_one_of_many))
            .map(|field| {
                let before = shown(field, values.get(field.name), context);
                let label = Text::new(app, label(kind, field.name)).width(LABEL_WIDTH);
                let input = Input::new(app).scroll_margin(0.0).grow(1.0);
                input.set_value(&before);
                if is_new && field.required {
                    input.placeholder(NEEDED);
                }
                let row = View::new(app).row().height(1).child(&label).child(&input);
                panel.add(&row);
                Line { field, row, label, input, before }
            })
            .collect();
        let hint = Text::new(app, KEYS).truncate(true);
        let offers: Vec<Text> = (0..MOST_OFFERS).map(|_| Text::new(app, "")).collect();
        let below = View::new(app).row().height(1);
        for offer in &offers {
            below.add(offer);
        }
        panel.add(&below).add(&hint);
        let mut categories: Vec<(&String, &usize)> = context.known.categories.iter().collect();
        categories.sort_by_key(|(_, times)| Reverse(**times));
        let categories = categories.into_iter().map(|(name, _)| name.clone()).collect();
        let form = Self {
            panel,
            title,
            aside,
            is_series,
            hint,
            lines,
            kind,
            reference,
            defaults,
            values,
            at: Cell::new(0),
            categories,
            offers,
            offered: RefCell::default(),
        };
        form.apply_palette(palette);
        Some(form)
    }

    pub fn panel(&self) -> &View {
        &self.panel
    }

    pub fn is_changed(&self) -> bool {
        self.lines.iter().any(|line| line.input.value().trim() != line.before.trim())
    }

    pub fn inputs(&self) -> impl Iterator<Item = &Input> {
        self.lines.iter().map(|line| &line.input)
    }

    pub fn rows(&self) -> impl Iterator<Item = &View> {
        self.lines.iter().map(|line| &line.row)
    }

    pub fn offers(&self) -> impl Iterator<Item = &Text> {
        self.offers.iter()
    }

    fn show_offers(&self) {
        let line = self.lines.get(self.at.get());
        let line = line.and_then(|line| match (self.kind, line.field.name) {
            (_, "category") => Some((line, self.categories.clone())),
            (PROJECT, "state") => Some((line, STAGES.iter().map(|stage| (*stage).to_owned()).collect())),
            _ => None,
        });
        let offered: Vec<String> = line.map_or_else(Vec::new, |(line, names)| {
            let typed = line.input.value().trim().to_lowercase();
            let typed = if typed == line.before { "" } else { typed.as_str() };
            let starts = names.iter().filter(|name| name.starts_with(typed));
            let holds = names.iter().filter(|name| !name.starts_with(typed) && name.contains(typed));
            starts.chain(holds).take(MOST_OFFERS).cloned().collect()
        });
        for (index, offer) in self.offers.iter().enumerate() {
            let name = offered.get(index).map(|name| format!("{name}   ")).unwrap_or_default();
            offer.set_text(name);
        }
        *self.offered.borrow_mut() = offered;
    }

    pub fn take_offer(&self, index: usize) {
        let name = self.offered.borrow().get(index).cloned();
        if let (Some(name), Some(line)) = (name, self.lines.get(self.at.get())) {
            line.input.set_value(&name);
            line.input.focus();
        }
    }

    pub fn take_what_is_offered(&self) -> bool {
        let Some(line) = self.lines.get(self.at.get()) else { return false };
        let typed = line.input.value().trim().to_lowercase();
        let first = self.offered.borrow().first().cloned();
        let is_begun = !typed.is_empty() && typed != line.before;
        let completes = first.is_some_and(|first| is_begun && first != typed && first.starts_with(&typed));
        if completes {
            self.take_offer(0);
        }
        completes
    }

    pub fn is_a_new_big_goal(&self) -> bool {
        self.makes_a_big_goal()
    }

    pub fn is_series(&self) -> bool {
        self.is_series
    }

    pub fn only_this_one(&self) -> &Text {
        &self.aside
    }

    pub fn hint(&self) -> String {
        self.hint.text()
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.panel.bg(palette.raised.mix(palette.text, 0.06).color());
        self.title.fg(palette.accent.color());
        self.aside.fg(palette.muted.color());
        self.hint.fg(palette.muted.color());
        for offer in &self.offers {
            offer.fg(palette.accent.color());
        }
        for line in &self.lines {
            line.label.fg(palette.muted.color());
            line.input
                .colors(palette.text.color(), Color::TRANSPARENT)
                .focused_colors(palette.bright.color(), palette.selection.color())
                .cursor_color(palette.accent.color())
                .placeholder_color(palette.muted.color());
        }
    }

    pub fn place(&self, (width, height): (u16, u16)) {
        let (across, down) = (i32::from(width), i32::from(height));
        let own = WIDTH.min(across - 2).max(1);
        let tall = self.lines.len() as i32 + 6;
        self.panel
            .width(own as u32)
            .position(Edge::Left, ((across - own) / 2).max(0) as u32)
            .position(Edge::Top, ((down - tall) / 2).max(0) as u32);
    }

    pub fn focus_first(&self) {
        let title = self.lines.iter().position(|line| line.field.name == "title");
        let is_missing = |line: &Line| line.field.required && line.input.value().trim().is_empty();
        let missing = self.lines.iter().position(is_missing).filter(|_| self.reference.is_none());
        self.focus(title.filter(|_| self.kind == "item").or(missing).unwrap_or_default());
    }

    pub fn focus(&self, index: usize) {
        let index = index.min(self.lines.len().saturating_sub(1));
        self.at.set(index);
        if let Some(line) = self.lines.get(index) {
            line.input.focus();
            self.hint.set_text(format!("{}. {}", help(self.kind, line.field), self.keys()));
        }
        self.show_offers();
    }

    fn keys(&self) -> &'static str {
        match () {
            () if self.asks_in_turn() && self.at.get() + 1 < self.lines.len() => KEYS_TO_NEXT,
            () if self.asks_in_turn() => KEYS_AT_THE_END,
            () if self.is_series => KEYS_FOR_A_SERIES,
            () => KEYS,
        }
    }

    fn asks_in_turn(&self) -> bool {
        self.kind == "review" || self.makes_a_big_goal()
    }

    fn makes_a_big_goal(&self) -> bool {
        self.kind == BIG_GOAL && self.reference.is_none()
    }

    fn typed(&self, name: &str) -> String {
        let line = self.lines.iter().find(|line| line.field.name == name);
        line.map(|line| line.input.value().trim().to_owned()).unwrap_or_default()
    }

    fn plan(&self, context: &Context<'_>) -> Plan {
        let mut plan = Plan::read(&self.typed("title"), context.today);
        let done_when = self.typed("done_when");
        if !done_when.is_empty() {
            plan.finish_line(&done_when);
        }
        plan.by = by_from_text(&self.typed("by"), context.today).or(plan.by);
        plan.obstacle = Some(self.typed("obstacle")).filter(|text| !text.is_empty());
        plan.why = Some(self.typed("why")).filter(|text| !text.is_empty());
        plan.take_the_only_account(context.known);
        plan
    }

    fn told_of_the_plan(&self, field: &str, context: &Context<'_>) -> Option<String> {
        if self.kind != BIG_GOAL {
            return None;
        }
        match field {
            "by" => {
                let day = by_from_text(&self.typed("by"), context.today);
                day.map(by_told).map(|by| capitalized(&by)).or_else(|| self.unclear_by(context))
            }
            "done_when" | "title" if self.makes_a_big_goal() => {
                let plan = self.plan(context);
                let typed = self.typed("done_when");
                let Some(aim) = plan.told_aim() else {
                    return (!typed.is_empty())
                        .then(|| "No number is counted, milestones show the way".to_owned());
                };
                let aim = if typed.is_empty() { format!("From the name: {aim}") } else { aim };
                let counted = match (plan.accounts.first(), plan.measure(context.known)) {
                    (Some(account), _) => {
                        let known = context.known.account(account)?;
                        let now = value_text(known.balance, &known.currency);
                        format!("counts the account {}, {now} now", known.title)
                    }
                    (None, Some(measure)) => format!("you type its number, {}", measure.replace('-', " ")),
                    (None, None) => return None,
                };
                let is_offered = field == "done_when" && typed.is_empty();
                let other = if is_offered { ". Type \"no number\" to leave it out" } else { "" };
                Some(format!("{aim}, {counted}{other}"))
            }
            _ => None,
        }
    }

    fn unclear_by(&self, context: &Context<'_>) -> Option<String> {
        let is_asked = matches!(self.kind, BIG_GOAL | MILESTONE);
        let is_the_same = |line: &&Line| line.field.name == "by" && line.input.value().trim() == line.before;
        let is_asked = is_asked && !self.lines.iter().any(|line| is_the_same(&line));
        unclear_day(&self.typed("by"), context.today).filter(|_| is_asked)
    }

    pub fn refuses_the_day(&self, asked: Option<usize>, context: &Context<'_>) -> bool {
        let at = self.lines.iter().position(|line| line.field.name == "by");
        let at = at.filter(|at| asked.is_none_or(|asked| asked == *at));
        let Some((at, reason)) = at.zip(self.unclear_by(context)) else { return false };
        self.focus(at);
        self.explain(&reason);
        true
    }

    pub fn asks_the_next_after(&self, index: usize) -> bool {
        let has_next = self.asks_in_turn() && index + 1 < self.lines.len();
        if has_next {
            self.focus(index + 1);
        }
        has_next
    }

    pub fn tell_in_words(&self, context: &Context<'_>) {
        self.show_offers();
        let today = context.today;
        let Some(line) = self.lines.get(self.at.get()) else { return };
        if self.kind == BIG_GOAL {
            let told = self.told_of_the_plan(line.field.name, context);
            let told = told.unwrap_or_else(|| help(self.kind, line.field));
            self.hint.set_text(format!("{told}. {}", self.keys()));
            return;
        }
        let text = line.input.value();
        let told = match line.field.field_type {
            FieldType::Repeat => Repeat::parse_on(&text, today).map(|repeat| repeat.told()),
            FieldType::Reminders => {
                let reminders: Option<Vec<Reminder>> = text.split(',').map(Reminder::parse).collect();
                reminders.map(|reminders| format!("Reminds you {}", reminders_told(&reminders)))
            }
            _ => return,
        };
        let told = told.map_or_else(|| help(self.kind, line.field), |told| capitalized(&told));
        self.hint.set_text(format!("{told}. {}", self.keys()));
    }

    pub fn step(&self, by: isize) {
        let count = self.lines.len().max(1) as isize;
        self.focus((self.at.get() as isize + by).rem_euclid(count) as usize);
    }

    pub fn complain(&self, problem: &str) {
        let place = |line: &Line| {
            let name = line.field.name;
            problem.find(&format!("\"{name}\"")).or_else(|| problem.find(&format!(".{name}")))
        };
        let named = self.lines.iter().enumerate().filter_map(|(index, line)| Some((place(line)?, index)));
        if let Some((_, index)) = named.min() {
            self.focus(index);
            let line = &self.lines[index];
            let what = if line.input.value().trim().is_empty() { "is needed" } else { "is not clear" };
            self.explain(&format!("{} {what}: {}", line.label.text(), help(self.kind, line.field)));
        } else {
            self.explain(problem);
        }
    }

    pub fn explain(&self, text: &str) {
        self.hint.set_text(text);
    }

    pub fn changes(&self, context: &Context<'_>) -> Option<Vec<Change>> {
        if self.makes_a_big_goal() {
            return self.plan(context).change(context.known, context.today).map(|change| vec![change]);
        }
        let mut changes = Vec::new();
        let mut fields = self.defaults.clone();
        for line in &self.lines {
            let text = line.input.value().trim().to_owned();
            if text == line.before {
                continue;
            }
            let value = match line.field.field_type {
                FieldType::RefTo("list") => {
                    let (list, new) = list_of(&text, context);
                    changes.extend(new);
                    if list.is_null() {
                        fields.insert("section".to_owned(), list.clone());
                    }
                    list
                }
                _ if self.kind == BIG_GOAL && line.field.name == "target" && !text.is_empty() => {
                    match aim_typed(&text) {
                        Some(aim) => {
                            if !aim.unit.is_empty() {
                                fields.insert("unit".to_owned(), json!(aim.unit));
                            }
                            json!(aim.amount)
                        }
                        None => json!(text),
                    }
                }
                _ if self.kind == BIG_GOAL && line.field.name == "accounts" && !text.is_empty() => {
                    let names = text.split(',').map(str::trim).filter(|name| !name.is_empty());
                    let known = |name: &str| {
                        context
                            .known
                            .account(name)
                            .map_or_else(|| name.to_owned(), |known| known.name.clone())
                    };
                    json!(names.map(known).collect::<Vec<_>>())
                }
                FieldType::Day if line.field.name == "by" && !text.is_empty() => {
                    by_from_text(&text, context.today).map_or_else(|| json!(text), |day| json!(day))
                }
                FieldType::Day if line.field.name == "last_day" => {
                    let today = self.day_typed(context);
                    value_of(line.field, &text, &Context { today, ..*context })
                }
                FieldType::DayOrMonthAndDay => {
                    let countdown_type = self.countdown_type();
                    day_of_countdown(&text, countdown_type, context.today)
                        .map_or_else(|| value_of(line.field, &text, context), |day| json!(day.to_string()))
                }
                _ => value_of(line.field, &text, context),
            };
            if value.is_null() && self.reference.is_none() {
                fields.remove(line.field.name);
            } else {
                fields.insert(line.field.name.to_owned(), value);
            }
        }
        if fields.is_empty() {
            return None;
        }
        if self.kind == "habit" {
            self.split_the_amount(&mut fields);
        }
        if self.kind == BIG_GOAL {
            self.count_what_was_typed(&mut fields, context);
        }
        if let Some(repeat) = fields.get("repeat").and_then(|repeat| repeat.as_str()).and_then(Repeat::parse)
            && self.is_empty("day")
        {
            fields.insert("day".to_owned(), json!(repeat.first_on_or_after(context.today)));
        }
        if let ("review", Some(week)) = (self.kind, &self.reference) {
            fields.insert("week".to_owned(), json!(week));
        }
        let mut reference = self.reference.clone();
        if reference.is_none() {
            let title = fields.get("title").and_then(|title| title.as_str()).map(slug);
            let named = match self.kind {
                "goal" => Some("measure"),
                "account" => Some("name"),
                _ => None,
            };
            if self.kind == "list" {
                reference.clone_from(&title);
            }
            if let (Some(name), Some(title)) = (named.filter(|name| !fields.contains_key(*name)), title) {
                fields.insert(name.to_owned(), json!(title));
            }
        }
        changes.push(Change::Set { kind: self.kind.to_owned(), reference, fields });
        Some(changes)
    }

    fn countdown_type(&self) -> CountdownType {
        let typed = self.lines.iter().find(|line| line.field.name == "type");
        let typed = typed.map(|line| line.input.value().trim().to_lowercase()).unwrap_or_default();
        let named = CountdownType::ALL.into_iter().find(|one| one.name() == typed);
        named.unwrap_or(CountdownType::Day)
    }

    fn count_what_was_typed(&self, fields: &mut Fields, context: &Context<'_>) {
        const OF_A_NUMBER: [&str; 5] = ["target", "unit", "start", "accounts", "measure"];
        let known = context.known;
        let before = |name: &str| self.values.get(name).filter(|value| !value.is_null());
        if let Some(done_when) = fields.get("done_when").filter(|_| !fields.contains_key("target")) {
            let old = before("done_when").and_then(|words| aim_in(words.as_str()?));
            let was_said =
                old.is_some_and(|old| before("target").and_then(|now| now.as_f64()) == Some(old.amount));
            match done_when.as_str().and_then(aim_in) {
                Some(aim) => fields.extend(fields! { "target": aim.amount, "unit": aim.unit }),
                None if was_said => fields.extend(fields! { "target": life_core::event::Value::Null }),
                None => {}
            }
        }
        if !OF_A_NUMBER.iter().any(|name| fields.contains_key(*name)) {
            return;
        }
        let now = |fields: &Fields, name: &str| {
            let value = fields.get(name).or(self.values.get(name)).filter(|value| !value.is_null());
            value.cloned()
        };
        let text = |fields: &Fields, name: &str| {
            now(fields, name).and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
        };
        if now(fields, "target").is_none() {
            if fields.contains_key("target") || before("target").is_some() {
                let nothing = life_core::event::Value::Null;
                let known = OF_A_NUMBER.iter().filter(|name| before(name).is_some());
                fields.retain(|name, _| !OF_A_NUMBER.contains(&name.as_str()));
                fields.extend(known.map(|name| ((*name).to_owned(), nothing.clone())));
            }
            return;
        }
        let unit = text(fields, "unit");
        let mut accounts =
            now(fields, "accounts").and_then(|all| all.as_array().cloned()).unwrap_or_default();
        let measure = before("measure").and_then(|name| name.as_str());
        if accounts.is_empty() && measure.is_none() && !fields.contains_key("accounts") {
            let mut savings = known.savings_in(&unit);
            if let (Some(only), None) = (savings.next(), savings.next()) {
                accounts = vec![json!(only.name)];
                fields.insert("accounts".to_owned(), json!(accounts));
            }
        }
        if let Some(first) = accounts.first().and_then(|name| name.as_str()) {
            if measure.is_some() {
                fields.insert("measure".to_owned(), life_core::event::Value::Null);
            }
            if let Some(account) = known.account(first).filter(|_| unit.is_empty()) {
                fields.insert("unit".to_owned(), json!(account.currency));
            }
            return;
        }
        let has_values = |name: &str| known.measures.get(name).is_some_and(|measure| measure.day.is_some());
        let unit_before = before("unit").and_then(|unit| unit.as_str()).unwrap_or_default();
        let still_fits = measure.is_some_and(|name| unit_before == unit || !has_values(name));
        if !still_fits {
            let measure = known.free_measure(&text(fields, "title"), &unit);
            fields.insert("measure".to_owned(), json!(measure));
        }
    }

    fn split_the_amount(&self, fields: &mut Fields) {
        let written = fields.get("amount").and_then(|amount| amount.as_str()).map(str::to_owned);
        let Some((amount, unit)) = written.as_deref().and_then(amount_and_unit) else { return };
        fields.extend(fields! { "amount": amount });
        if self.is_empty("unit") {
            fields.extend(fields! { "unit": unit });
        }
    }

    fn day_typed(&self, context: &Context<'_>) -> Date {
        let line = self.lines.iter().find(|line| line.field.name == "day");
        let day = line.and_then(|line| day_from_text(line.input.value().trim(), context.today));
        day.unwrap_or(context.today)
    }

    fn is_empty(&self, name: &str) -> bool {
        let mut lines = self.lines.iter();
        lines.any(|line| line.field.name == name && line.input.value().trim().is_empty())
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    pub fn close(&self) {
        self.panel.detach();
    }
}

fn amount_and_unit(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    let end = text.find(|letter: char| !letter.is_ascii_digit() && !matches!(letter, '.' | ','))?;
    let amount = text[..end].replace(',', ".").parse::<f64>().ok()?;
    Some((amount, text[end..].trim()))
}

fn list_of(text: &str, context: &Context<'_>) -> (life_core::event::Value, Option<Change>) {
    if text.is_empty() || text.eq_ignore_ascii_case(INBOX) {
        return (life_core::event::Value::Null, None);
    }
    match context.known.lists.iter().find(|list| list.is_named(text)) {
        Some(list) => (json!(list.reference), None),
        None => {
            let new = new_list(text, &[]);
            (json!(new.reference()), Some(new))
        }
    }
}

pub fn value_of(field: &Field, text: &str, context: &Context<'_>) -> life_core::event::Value {
    let typed = text.to_lowercase();
    match field.field_type {
        FieldType::Day if !text.is_empty() => {
            day_from_text(text, context.today).map_or_else(|| json!(text), |day| json!(day))
        }
        FieldType::RefTo("goal") if !text.is_empty() => context
            .goals
            .iter()
            .find(|goal| goal.title.to_lowercase().starts_with(&typed))
            .map_or_else(|| json!(text), |goal| json!(goal.reference)),
        FieldType::RefTo("account") if !text.is_empty() => {
            context.known.account(text).map_or_else(|| json!(text), |account| json!(account.name))
        }
        FieldType::RefTo(kind @ ("entry" | "habit")) if !text.is_empty() => {
            let mut things = context.known.things.iter().filter(|thing| {
                thing.subject.kind_and_reference().0 == kind && thing.title.to_lowercase().starts_with(&typed)
            });
            let found = things.next().map(|thing| thing.subject.kind_and_reference().1);
            json!(found.unwrap_or(text))
        }
        FieldType::LongText if !text.is_empty() => {
            json!(text.split(NEW_LINE.trim()).map(str::trim).collect::<Vec<_>>().join("\n"))
        }
        FieldType::Repeat if !text.is_empty() => {
            Repeat::parse_on(text, context.today).map_or_else(|| json!(text), |repeat| json!(repeat))
        }
        FieldType::ClockTime if text.len() == 4 => json!(format!("0{text}")),
        other => value_from_text(other, text),
    }
}
