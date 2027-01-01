use crate::connections::{Connections, Editing, Wish};
use crate::sheet::{Field, Item, Page, Row, Spot, StepState, Tone};
use crate::watching::KeyStep;
use life_core::setup::{Answers, Ask, Blank, Problem, QUESTIONS, Question, Shape, TICKS, Topic};
use life_core::{Change, Store};
use opentui::input::KeyEvent;

const WELCOME: usize = 0;
const FIRST_QUESTION: usize = 1;
const ASSISTANT: usize = FIRST_QUESTION + QUESTIONS.len();
const FINISH: usize = ASSISTANT + 1;
const SEXES: &[(&str, &str)] = &[("skip", ""), ("male", "male"), ("female", "female")];

pub struct Setup {
    pub connections: Connections,
    answers: Answers,
    at: usize,
    furthest: usize,
    field: usize,
    draft: String,
    edition: usize,
    problem: Option<Problem>,
    is_asked_to_stay: bool,
    empty_folder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Stay,
    PassOn,
    Leave,
    Finish,
    Assistant(Wish),
    Key(KeyStep),
    KeepTheNote,
    DiscardTheNote,
}

fn question(at: usize) -> Option<&'static Question> {
    QUESTIONS.get(at.checked_sub(FIRST_QUESTION)?)
}

fn blanks(question: &Question) -> &'static [Blank] {
    match question.shape {
        Shape::Blanks(blanks) => blanks,
        Shape::Lines { .. } | Shape::Ticks => &[],
    }
}

impl Setup {
    pub fn new(answers: Answers, connections: Connections, empty_folder: Option<String>) -> Self {
        Self {
            connections,
            answers,
            at: WELCOME,
            furthest: WELCOME,
            field: 0,
            draft: String::new(),
            edition: 0,
            problem: None,
            is_asked_to_stay: false,
            empty_folder,
        }
    }

    pub fn tell_not_saved(&mut self, text: &str) {
        self.problem = Some(Problem { ask: None, text: text.to_owned() });
    }

    pub fn changes(&self, store: &Store) -> Vec<Change> {
        self.answers.changes(store)
    }

    pub fn new_big_goal(&self) -> Option<&str> {
        self.answers.new_big_goal()
    }

    fn topic(&self) -> Option<Topic> {
        question(self.at).map(|question| question.topic)
    }

    fn blank(&self) -> Option<&'static Blank> {
        self.asked(question(self.at)?).get(self.field).copied()
    }

    fn asked(&self, question: &Question) -> Vec<&'static Blank> {
        blanks(question).iter().filter(|blank| self.answers.is_asked(blank.ask)).collect()
    }

    fn is_about_ticks(&self) -> bool {
        question(self.at).is_some_and(|question| matches!(question.shape, Shape::Ticks))
    }

    fn is_about_lines(&self) -> bool {
        question(self.at).is_some_and(|question| matches!(question.shape, Shape::Lines { .. }))
    }

    fn go_to(&mut self, step: usize) {
        self.at = step.min(FINISH);
        self.furthest = self.furthest.max(self.at);
        self.field = 0;
        self.problem = None;
        self.write("");
    }

    fn write(&mut self, draft: &str) {
        draft.clone_into(&mut self.draft);
        self.is_asked_to_stay = false;
        self.edition += 1;
    }

    fn complain(&mut self, problem: Problem) {
        let asked = question(self.at).map(|question| self.asked(question)).unwrap_or_default();
        if let Some(at) = asked.iter().position(|blank| Some(blank.ask) == problem.ask) {
            self.field = at;
        }
        self.problem = Some(problem);
    }

    fn is_fine(&mut self) -> bool {
        let Some(topic) = self.topic() else { return true };
        if !self.draft.trim().is_empty() && !self.add_draft() {
            return false;
        }
        match self.answers.check(topic) {
            Ok(()) => true,
            Err(problem) => {
                self.complain(problem);
                false
            }
        }
    }

    fn turn_to(&mut self, step: usize) -> Move {
        if self.is_fine() {
            self.advance(step);
        }
        Move::Stay
    }

    fn advance(&mut self, step: usize) {
        let wrong = QUESTIONS.iter().enumerate().find_map(|(index, question)| {
            let problem = self.answers.check(question.topic).err()?;
            Some((FIRST_QUESTION + index, problem))
        });
        match wrong.filter(|(at, _)| *at < step) {
            Some((at, problem)) => {
                self.go_to(at);
                self.complain(problem);
            }
            None => self.go_to(step),
        }
    }

    fn go_on(&mut self) -> Move {
        if self.at == FINISH { Move::Finish } else { self.turn_to(self.at + 1) }
    }

    fn go_back(&mut self) -> Move {
        if self.at == WELCOME {
            return Move::Leave;
        }
        self.go_to(self.at - 1);
        Move::Stay
    }

    fn give_up(&mut self) -> Move {
        let has_answers = QUESTIONS
            .iter()
            .any(|question| question.topic != Topic::Currency && self.answers.is_answered(question.topic));
        if self.at == FINISH || !has_answers {
            return Move::Leave;
        }
        self.advance(FINISH);
        Move::Stay
    }

    fn add_draft(&mut self) -> bool {
        let Some(topic) = self.topic() else { return false };
        let draft = self.draft.clone();
        if self.answers.add_line(topic, &draft) {
            self.write("");
            self.problem = None;
            return true;
        }
        self.problem = Some(Problem { ask: None, text: format!("Write it like this: {}", self.example()) });
        false
    }

    fn take_back(&mut self, index: usize) {
        let Some(topic) = self.topic() else { return };
        if !self.draft.trim().is_empty() && !self.add_draft() {
            return;
        }
        if let Some(line) = self.answers.take_line(topic, index) {
            self.write(&line);
        }
    }

    fn example(&self) -> &'static str {
        match question(self.at).map(|question| question.shape) {
            Some(Shape::Lines { example }) => example,
            _ => "",
        }
    }

    fn enter_moves_on(&self) -> bool {
        let Some(question) = question(self.at) else { return true };
        if self.is_about_lines() {
            return self.draft.trim().is_empty();
        }
        if self.is_about_ticks() {
            return true;
        }
        let is_skipping = self.field == 0 && self.answers.is_untouched(question.topic);
        let is_without_a_small_goal =
            self.blank().is_some_and(|blank| blank.ask == Ask::Goal) && self.answers.has_no_small_goal();
        is_skipping || is_without_a_small_goal || self.field + 1 >= self.asked(question).len()
    }

    fn step_field(&mut self, by: isize) {
        let count = match question(self.at) {
            Some(_) if self.is_about_ticks() => TICKS.len(),
            question => question.map_or(1, |question| self.asked(question).len().max(1)),
        } as isize;
        self.field = (self.field as isize + by).rem_euclid(count) as usize;
    }

    fn choose_sex(&mut self, by: usize) {
        let now = self.answers.blank(Ask::Sex);
        let at = SEXES.iter().position(|(_, value)| *value == now).unwrap_or(0);
        self.answers.fill(Ask::Sex, SEXES[(at + by) % SEXES.len()].1);
    }

    pub fn steer(&mut self, key: &KeyEvent) -> Move {
        if self.at == ASSISTANT {
            let wish = self.connections.steer(key);
            return self.heed(wish);
        }
        let is_choice = self.blank().is_some_and(|blank| blank.ask == Ask::Sex);
        match () {
            () if key.matches("ctrl+c") => return self.give_up(),
            () if key.matches("escape") || key.matches("pageup") => return self.go_back(),
            () if key.matches("pagedown") => return self.go_on(),
            () if key.matches("return") && self.enter_moves_on() => return self.go_on(),
            () if key.matches("return") && self.is_about_lines() => {
                self.add_draft();
            }
            () if key.matches("return") || key.matches("tab") || key.matches("down") => self.step_field(1),
            () if key.matches("shift+tab") || key.matches("up") => self.step_field(-1),
            () if key.matches("backspace") && self.is_about_lines() && self.draft.is_empty() => {
                let last = self.topic().map_or(0, |topic| self.answers.told_lines(topic).len());
                if last > 0 {
                    self.take_back(last - 1);
                }
            }
            () if self.is_about_ticks() && (key.matches("space") || key.matches("x")) => {
                self.answers.turn_tick(self.field);
            }
            () if self.is_about_ticks() && key.matches("j") => self.step_field(1),
            () if self.is_about_ticks() && key.matches("k") => self.step_field(-1),
            () if is_choice && (key.matches("right") || key.matches("l") || key.matches("space")) => {
                self.choose_sex(1);
            }
            () if is_choice && (key.matches("left") || key.matches("h")) => self.choose_sex(SEXES.len() - 1),
            () if is_choice && key.matches("m") => self.answers.fill(Ask::Sex, "male"),
            () if is_choice && key.matches("f") => self.answers.fill(Ask::Sex, "female"),
            () => {
                return if self.blank().is_some() || self.is_about_lines() {
                    Move::PassOn
                } else {
                    Move::Stay
                };
            }
        }
        Move::Stay
    }

    pub fn heed(&mut self, wish: Wish) -> Move {
        match wish {
            Wish::GoOn => self.go_on(),
            Wish::Leave => self.go_back(),
            Wish::Nothing => Move::Stay,
            Wish::PassOn => Move::PassOn,
            wish => Move::Assistant(wish),
        }
    }

    pub fn click(&mut self, spot: Spot) -> Move {
        match spot {
            Spot::Step(step) if step <= self.furthest && step != self.at => return self.turn_to(step),
            Spot::Step(_) => {}
            spot if self.at == ASSISTANT => {
                let wish = self.connections.click(spot);
                return self.heed(wish);
            }
            Spot::Next => return self.go_on(),
            Spot::Back => return self.go_back(),
            Spot::Field(index) => self.field = index,
            Spot::Pick(index, option) => {
                self.field = index;
                self.answers.fill(Ask::Sex, SEXES.get(option).map_or("", |(_, value)| value));
            }
            Spot::Line(index) => self.take_back(index),
            Spot::Item(index) => {
                self.field = index;
                self.answers.turn_tick(index);
            }
        }
        Move::Stay
    }

    pub fn keeps_what_is_typed(&mut self) -> bool {
        if self.at == WELCOME {
            return true;
        }
        if self.at == ASSISTANT {
            return self.connections.keeps_what_is_typed();
        }
        self.is_asked_to_stay = self.is_about_lines() && !self.draft.trim().is_empty();
        self.is_asked_to_stay
    }

    pub fn typed(&mut self, text: &str) {
        if self.at == ASSISTANT {
            self.connections.typed(text);
        } else if self.is_about_lines() {
            if self.draft != text {
                text.clone_into(&mut self.draft);
                self.is_asked_to_stay = false;
                self.problem = None;
            }
        } else if let Some(blank) = self.blank() {
            let before = self.answers.blank(blank.ask).to_owned();
            self.answers.fill(blank.ask, text);
            if self.answers.blank(blank.ask) != before {
                self.problem = None;
            }
        }
    }

    pub fn editing(&self) -> Option<Editing> {
        if self.at == ASSISTANT {
            return self.connections.editing();
        }
        if self.is_about_lines() {
            let place = (100 + self.at, self.edition);
            return Some(Editing { place, text: self.draft.clone(), is_secret: false });
        }
        let blank = self.blank().filter(|blank| blank.ask != Ask::Sex)?;
        let text = self.answers.blank(blank.ask).to_owned();
        Some(Editing { place: (200 + self.at, self.field), text, is_secret: false })
    }

    pub fn page(&self) -> Page {
        let count = FINISH + 1;
        Page {
            heading: "First setup",
            aside: match self.at {
                WELCOME => "about two minutes".to_owned(),
                at => format!("{} of {}", at + 1, count),
            },
            steps: self.steps(),
            at: self.at,
            rows: match self.at {
                WELCOME => welcome(self.empty_folder.as_deref()),
                ASSISTANT => self.connections.rows(),
                FINISH => self.summary(),
                _ => self.question_rows(),
            },
            hints: self.hints(),
        }
    }

    fn steps(&self) -> Vec<(&'static str, StepState)> {
        let state = |step: usize, is_answered: bool| match () {
            () if is_answered && step <= self.furthest => StepState::Answered,
            () if step < self.furthest => StepState::Skipped,
            () => StepState::Ahead,
        };
        let mut steps = vec![("Welcome", state(WELCOME, true))];
        steps.extend(QUESTIONS.iter().enumerate().map(|(index, question)| {
            let is_answered = self.answers.is_answered(question.topic);
            (question.name, state(FIRST_QUESTION + index, is_answered))
        }));
        steps.push(("Assistant", state(ASSISTANT, self.connections.preferences.is_chosen())));
        steps.push(("Finish", state(FINISH, false)));
        steps
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        match self.at {
            WELCOME => vec![("Enter", "start"), ("Esc", "later")],
            ASSISTANT => self.connections.hints(),
            FINISH => vec![("Enter", "save"), ("Esc", "back"), ("Ctrl+C", "leave without saving")],
            _ if self.is_about_lines() => {
                vec![
                    ("Enter", "add, or go on when empty"),
                    ("Backspace", "correct the last"),
                    ("Esc", "back"),
                ]
            }
            _ if self.is_about_ticks() => {
                vec![("Enter", "take it"), ("Space", "tick"), ("j k", "move"), ("Esc", "back")]
            }
            _ => vec![("Enter", "next"), ("Tab", "next line"), ("PgDn", "go on"), ("Esc", "back")],
        }
    }

    fn buttons(&self) -> Row {
        let is_untouched = self.topic().is_some_and(|topic| self.answers.is_untouched(topic));
        let next =
            if is_untouched && !self.is_about_ticks() && self.draft.is_empty() { "Skip" } else { "Go on" };
        Row::Buttons {
            next: next.to_owned(),
            next_key: if self.enter_moves_on() { "Enter" } else { "PgDn" },
            back: "Back".to_owned(),
        }
    }

    fn question_rows(&self) -> Vec<Row> {
        let Some(question) = question(self.at) else { return Vec::new() };
        let mut rows = vec![
            Row::Title(question.title.to_owned()),
            Row::Words(question.about.to_owned(), Tone::Quiet),
            Row::Space,
        ];
        if self.is_about_lines() {
            rows.extend(self.line_rows(question));
        } else if self.is_about_ticks() {
            rows.extend(TICKS.iter().enumerate().map(|(index, tick)| {
                Row::Item(Item {
                    index,
                    mark: Some(self.answers.is_ticked(index)),
                    is_a_tick: true,
                    name: tick.name.to_owned(),
                    note: tick.about.to_owned(),
                    is_active: index == self.field,
                    ..Item::default()
                })
            }));
        } else {
            rows.extend(
                self.asked(question)
                    .into_iter()
                    .enumerate()
                    .map(|(index, blank)| self.blank_row(index, blank)),
            );
            rows.push(Row::Space);
            rows.push(match (&self.problem, self.blank()) {
                (Some(problem), _) => Row::Words(problem.text.clone(), Tone::Warn),
                (None, Some(blank)) => Row::Words(blank.help.to_owned(), Tone::Plain),
                (None, None) => Row::Space,
            });
        }
        rows.extend([Row::Space, self.buttons()]);
        rows
    }

    fn blank_row(&self, index: usize, blank: &Blank) -> Row {
        let is_active = index == self.field;
        let value = self.answers.blank(blank.ask);
        if blank.ask == Ask::Sex {
            let chosen = SEXES.iter().position(|(_, known)| *known == value).unwrap_or(0);
            let options = SEXES.iter().map(|(name, _)| (*name).to_owned()).collect();
            return Row::Picks { index, label: blank.label.to_owned(), options, chosen, is_active };
        }
        Row::Field(Field {
            index,
            label: blank.label.to_owned(),
            value: value.to_owned(),
            is_active,
            ..Field::default()
        })
    }

    fn line_rows(&self, question: &Question) -> Vec<Row> {
        let told = self.answers.told_lines(question.topic);
        let mut rows: Vec<Row> =
            told.into_iter().enumerate().map(|(index, line)| Row::Told(Spot::Line(index), line)).collect();
        if !rows.is_empty() {
            rows.push(Row::Space);
        }
        let label = if question.topic == Topic::Bills { "Add a payment" } else { "Add an account" };
        rows.push(Row::Field(Field {
            index: 0,
            label: label.to_owned(),
            value: self.draft.clone(),
            ghost: self.example().to_owned(),
            is_active: true,
            is_secret: false,
        }));
        rows.push(Row::Space);
        let preview = self.answers.preview(question.topic, &self.draft);
        let missing_rate = self.answers.missing_rate().filter(|_| question.topic == Topic::Accounts);
        let (text, tone) = match (&self.problem, preview, missing_rate) {
            _ if self.is_asked_to_stay => ("Enter adds it, Esc goes back".to_owned(), Tone::Plain),
            (Some(problem), _, _) => (problem.text.clone(), Tone::Warn),
            (None, Some(preview), _) => (format!("{preview}. Enter adds it"), Tone::Good),
            (None, None, _) if !self.draft.trim().is_empty() => {
                (format!("Go on typing, like this: {}", self.example()), Tone::Plain)
            }
            (None, None, Some((foreign, main))) => {
                let example = format!("rate {foreign} 0.02 {main}").to_lowercase();
                (
                    format!(
                        "To count {foreign} in your total, add how much 1 {foreign} costs, like this: {example}"
                    ),
                    Tone::Plain,
                )
            }
            (None, None, None) => {
                ("One line for each. Press Enter on an empty line to go on.".to_owned(), Tone::Plain)
            }
        };
        rows.push(Row::Words(text, tone));
        rows
    }

    fn summary(&self) -> Vec<Row> {
        let facts = QUESTIONS.iter().filter_map(|question| {
            let told = self.answers.summary(question.topic)?;
            Some(Row::Fact(question.name.to_owned(), told))
        });
        let usual = "This is what Life will save. You can change all of it later.";
        let mut rows = vec![
            Row::Title("Everything is ready".to_owned()),
            match &self.problem {
                Some(problem) => {
                    Row::Words(format!("{}. Your answers are still here.", problem.text), Tone::Warn)
                }
                None => Row::Words(usual.to_owned(), Tone::Quiet),
            },
            Row::Space,
        ];
        rows.extend(facts);
        let preferences = &self.connections.preferences;
        let assistant = if preferences.is_chosen() { preferences.agent().name() } else { "not chosen yet" };
        rows.push(Row::Fact("Assistant".to_owned(), assistant.to_owned()));
        rows.push(Row::Space);
        for (key, does) in [
            ("a", "add anything: a task, weight 82.4, coffee 4 usd"),
            ("c", "ask your assistant"),
            ("?", "see all keys"),
        ] {
            rows.push(Row::Fact(format!("Press {key}"), does.to_owned()));
        }
        rows.push(Row::Space);
        rows.push(Row::Buttons {
            next: "Save and start".to_owned(),
            next_key: "Enter",
            back: "Back".to_owned(),
        });
        rows
    }
}

fn welcome(empty_folder: Option<&str>) -> Vec<Row> {
    let saved = "Your answers are saved on this computer, in plain text files that belong to you.";
    let saved = match empty_folder {
        Some(folder) => format!(
            "{saved} There is nothing in {folder} yet. If you used Life before, put that folder back first."
        ),
        None => saved.to_owned(),
    };
    vec![
        Row::Big("LIFE".to_owned()),
        Row::Space,
        Row::Title("Let's set up your control panel".to_owned()),
        Row::Space,
        Row::Words(
            "A few questions about your goals, a habit, your health, your money and your assistant. Skip any of them, and change every answer later."
                .to_owned(),
            Tone::Plain,
        ),
        Row::Space,
        Row::Words(saved, Tone::Quiet),
        Row::Space,
        Row::Buttons { next: "Start".to_owned(), next_key: "Enter", back: "Later".to_owned() },
    ]
}
