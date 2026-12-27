use crate::theme::Palette;
use jiff::civil::Date;
use life_core::capture::{Known, day_from_text, trimmed};
use life_core::event::json;
use life_core::goal::GoalNow;
use life_core::schema::{self, Field, FieldType, slug, value_from_text};
use life_core::tasks::{INBOX, new_list};
use life_core::text::short_length;
use life_core::{Change, Fields, fields};
use opentui::prelude::*;
use std::cell::Cell;

const WIDTH: i32 = 84;
const LABEL_WIDTH: u32 = 24;
const KEYS: &str = "Tab next, Enter save, Esc cancel";
const NEW_LINE: &str = " ⏎ ";

struct Line {
    field: &'static Field,
    label: Text,
    input: Input,
    before: String,
}

pub struct Form {
    panel: View,
    title: Text,
    hint: Text,
    lines: Vec<Line>,
    kind: &'static str,
    reference: Option<String>,
    defaults: Fields,
    at: Cell<usize>,
}

pub struct Context<'a> {
    pub today: Date,
    pub known: &'a Known,
    pub goals: &'a [GoalNow],
}

fn is_hidden(kind: &str, field: &str, is_new: bool) -> bool {
    match (kind, field) {
        (_, "state" | "begin" | "since" | "added" | "finished" | "week") | ("measure", "name" | "day") => {
            true
        }
        ("goal", "measure") | ("account", "name") | ("entry", "parent") => true,
        ("budget", "category") => !is_new,
        _ => false,
    }
}

fn label(kind: &str, field: &str) -> String {
    match (kind, field) {
        ("review", "went_well") => "What went well?",
        ("review", "change") => "What will you change?",
        ("review", "focus") => "What matters next?",
        ("goal", "due") => "By when",
        ("goal", "plan") => "If-then plan",
        ("goal", "why") => "Why it matters",
        ("habit", "per_week") => "Times a week",
        ("habit", "cue") => "After or when",
        ("bill", "every") => "Repeats every",
        ("bill", "next") => "Next payment",
        ("item", "why") => "Why you want it",
        ("item", "takeaway") => "One thing to remember",
        ("transaction", "to") => "To account",
        ("transaction", "received") => "Amount received",
        ("entry", "top") => "Most important",
        ("entry", "minutes") => "How long",
        _ => return life_core::money::capitalized(&field.replace('_', " ")),
    }
    .to_owned()
}

fn help(kind: &str, field: &Field) -> String {
    match (kind, field.name) {
        ("goal", "plan") => "If it is 8:00, I open the editor before the mail".to_owned(),
        ("habit", "cue") => "Something that already happens, like: after coffee".to_owned(),
        ("review", _) => "One line is enough".to_owned(),
        ("entry", "details") => "Anything worth keeping. ⏎ starts a new line".to_owned(),
        ("entry", "section") => "A part of the list, like Website".to_owned(),
        ("list", "folder") => "Lists with the same folder stay together".to_owned(),
        (_, _) => match field.field_type {
            FieldType::Day => "A day: 2027-06-01, 06-01, fri or tomorrow".to_owned(),
            FieldType::RefTo("goal") => "The first letters of a goal".to_owned(),
            FieldType::RefTo("list") => "A list, or a new name for a new list".to_owned(),
            FieldType::Minutes => "45m, 2h or 1h30m".to_owned(),
            FieldType::Slugs => "Short names with commas: calls, deep-work".to_owned(),
            FieldType::Names => "Names with commas: To do, Waiting".to_owned(),
            FieldType::RefTo(_) => "The first letters of an account".to_owned(),
            FieldType::Flag => "yes or no".to_owned(),
            FieldType::Slug => "One or two words, like eating-out".to_owned(),
            other => life_core::money::capitalized(&schema::describe(other).replace(" in quotes", "")),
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
        let is_new = values.is_none();
        let defaults = if is_new { defaults(kind, context) } else { Fields::new() };
        let values = values.unwrap_or_else(|| defaults.clone());
        let panel = View::new(app).absolute().padding_x(3).padding_y(1);
        let own_type = values.get("type").and_then(|own_type| own_type.as_str()).filter(|_| kind == "entry");
        let name = life_core::money::capitalized(own_type.unwrap_or(kind));
        let title = Text::new(app, if is_new { format!("New {kind}") } else { name }).bold();
        panel.add(&title).add(&Text::new(app, " "));
        let lines: Vec<Line> = schema::kind(kind)?
            .fields
            .iter()
            .filter(|field| !is_hidden(kind, field.name, is_new))
            .map(|field| {
                let before = shown(field, values.get(field.name), context);
                let label = Text::new(app, label(kind, field.name)).width(LABEL_WIDTH);
                let input = Input::new(app).scroll_margin(0.0).grow(1.0);
                input.set_value(&before);
                panel.add(&View::new(app).row().height(1).child(&label).child(&input));
                Line { field, label, input, before }
            })
            .collect();
        let hint = Text::new(app, KEYS).truncate(true);
        panel.add(&Text::new(app, " ")).add(&hint);
        panel.height(lines.len() as u32 + 6);
        let form = Self { panel, title, hint, lines, kind, reference, defaults, at: Cell::new(0) };
        form.apply_palette(palette);
        Some(form)
    }

    pub fn panel(&self) -> &View {
        &self.panel
    }

    pub fn inputs(&self) -> impl Iterator<Item = &Input> {
        self.lines.iter().map(|line| &line.input)
    }

    pub fn hint(&self) -> String {
        self.hint.text()
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.panel.bg(palette.raised.mix(palette.text, 0.06).color());
        self.title.fg(palette.accent.color());
        self.hint.fg(palette.muted.color());
        for line in &self.lines {
            line.label.fg(palette.muted.color());
            line.input
                .colors(palette.text.color(), Color::TRANSPARENT)
                .focused_colors(palette.bright.color(), palette.selection.color())
                .cursor_color(palette.accent.color());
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

    pub fn focus(&self, index: usize) {
        let index = index.min(self.lines.len().saturating_sub(1));
        self.at.set(index);
        if let Some(line) = self.lines.get(index) {
            line.input.focus();
            self.hint.set_text(format!("{}. {KEYS}", help(self.kind, line.field)));
        }
    }

    pub fn step(&self, by: isize) {
        let count = self.lines.len().max(1) as isize;
        self.focus((self.at.get() as isize + by).rem_euclid(count) as usize);
    }

    pub fn complain(&self, problem: &str) {
        let about = |line: &Line| {
            let name = line.field.name;
            problem.contains(&format!("\"{name}\"")) || problem.contains(&format!(".{name}"))
        };
        if let Some(index) = self.lines.iter().position(about) {
            self.focus(index);
            self.hint.set_text(format!(
                "{} is needed: {}",
                self.lines[index].label.text(),
                help(self.kind, self.lines[index].field)
            ));
        } else {
            self.hint.set_text(problem);
        }
    }

    pub fn changes(&self, context: &Context<'_>) -> Option<Vec<Change>> {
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
            if let (Some(name), Some(title)) = (named, title) {
                fields.insert(name.to_owned(), json!(title));
            }
        }
        changes.push(Change::Set { kind: self.kind.to_owned(), reference, fields });
        Some(changes)
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    pub fn close(&self) {
        self.panel.detach();
    }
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

fn value_of(field: &Field, text: &str, context: &Context<'_>) -> life_core::event::Value {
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
        FieldType::LongText if !text.is_empty() => {
            json!(text.split(NEW_LINE.trim()).map(str::trim).collect::<Vec<_>>().join("\n"))
        }
        FieldType::ClockTime if text.len() == 4 => json!(format!("0{text}")),
        other => value_from_text(other, text),
    }
}
