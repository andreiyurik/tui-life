use crate::birth::{Birth, Look, OnBirth, title_of_the_tied};
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::panel::wrapped;
use crate::pixels::Squares;
use crate::range::EDGE;
use crate::range::birth::Newborn;
use crate::raster::{Drawing, Size};
use crate::screen::{Hit, Screen};
use crate::theme::Rgb;
use jiff::civil::Date;
use life_core::big_goal::{DAY_OFFERS, Question, by_told, name_of_sign};
use life_core::series::days_between;

const ROOMY_FROM: i32 = 30;
const ROWS_OF_A_ROOMY_PANEL: i32 = 9;
const ROWS_OF_A_TIGHT_PANEL: i32 = 7;
const LEAST_PICTURE: i32 = 7;
const BIG_PICTURE_FROM: i32 = 17;
const ROOM_FOR_KEYS: i32 = 12;
const NARROW_BELOW: i32 = 66;
const WIDEST_FIELD: i32 = 76;
const ROOM_BESIDE_THE_FIELD: i32 = 92;
const LEGIBLE: f32 = 4.5;
const MIST_OF_AN_EMPTY_PAGE: f32 = 0.74;
const LEADS_THERE: &str = " leads there";
const OWN_DAY: &str = "or type:";
const ASKED_AT_FIRST: &str = "What do you want in the years ahead?";
const SAVE: &str = "Save";
const SAVE_NOW: &str = "Save now";
const KEY_BACK: &str = "Shift+Tab";
const LIKE_AT_FIRST: &str = "Buy a house, ride across all Japan, 100 000 on YouTube";

struct Words {
    name: &'static str,
    asks: &'static str,
    hint: &'static str,
}

fn words_of(question: Question) -> Words {
    let (name, asks, hint) = match question {
        Question::What => {
            ("What", "What do you want?", "The name is enough. Everything after it may stay empty")
        }
        Question::ByWhen => ("By when", "By when?", "No day is fine. You can set one later"),
        Question::DoneWhen => (
            "Done when",
            "How will you know you are there?",
            "1000 customers, 60000 usd, or in your own words",
        ),
        Question::Why => ("Why", "Why does it matter to you?", "Your words come back to you on the top"),
        Question::InTheWay => {
            ("In the way", "What may stop you?", "The one thing most likely to get in the way")
        }
        Question::FirstStep => {
            ("First step", "What is the smallest first step?", "It becomes a task that leads there")
        }
    };
    Words { name, asks, hint }
}

pub struct Parts {
    picture: Area,
    years: i32,
    panel: Area,
    is_tight: bool,
}

impl Parts {
    pub fn of(body: Area) -> Self {
        let is_tight = body.height < ROOMY_FROM;
        let rows = if is_tight { ROWS_OF_A_TIGHT_PANEL } else { ROWS_OF_A_ROOMY_PANEL };
        let above = body.height - rows - 1;
        let height = if above < LEAST_PICTURE { 0 } else { above };
        let picture = Area::new(body.x - EDGE, body.y, body.width + EDGE * 2, height);
        let top = if height > 0 { picture.bottom() + 1 } else { body.y };
        let panel = Area::new(body.x, top, body.width, body.bottom() - top);
        Self { picture, years: picture.bottom(), panel, is_tight }
    }

    fn inner(&self) -> Area {
        let side = if self.is_narrow() { 2 } else { 3 };
        Area::new(self.panel.x + side, self.panel.y, self.panel.width - side * 2, self.panel.height)
    }

    fn choices(&self) -> (i32, i32) {
        let (inner, y) = (self.inner(), self.question_row());
        let beside_the_question = words_of(Question::ByWhen).asks.len() as i32 + 2;
        if self.is_narrow() { (inner.x + beside_the_question, y) } else { (inner.x, y + 1) }
    }

    pub fn field(&self, question: Question) -> Area {
        let (inner, y) = (self.inner(), self.question_row() + 1);
        let before = match question {
            Question::ByWhen if !self.is_narrow() => width_of_choices() + OWN_DAY.len() as i32 + 1,
            _ => 0,
        };
        Area::new(inner.x + before, y, (inner.width - before).min(WIDEST_FIELD), 1)
    }

    fn is_narrow(&self) -> bool {
        self.panel.width < NARROW_BELOW
    }

    fn question_row(&self) -> i32 {
        self.panel.y + if self.is_tight { 2 } else { 3 }
    }
}

fn width_of_choices() -> i32 {
    DAY_OFFERS.iter().map(|choice| choice.len() as i32 + 3).sum()
}

pub fn placeholder(birth: &Birth, today: Date) -> String {
    match birth.draft.at {
        Question::What => "Buy a house, Ride across all Japan".to_owned(),
        Question::ByWhen if birth.draft.is_said_by_the_name(Question::ByWhen, today) => {
            birth.plan.by.map(|day| format!("{}, from the name", by_told(day))).unwrap_or_default()
        }
        Question::ByWhen => "2031, summer 2029".to_owned(),
        Question::DoneWhen if birth.draft.is_said_by_the_name(Question::DoneWhen, today) => {
            birth.plan.told_aim().map(|aim| format!("{aim}, from the name")).unwrap_or_default()
        }
        _ => String::new(),
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen, birth: &Birth) {
    let parts = Parts::of(body);
    paint_picture(canvas, parts.picture, screen, birth, birth.sign());
    if parts.picture.height > 0 {
        paint_years(canvas, Area::new(body.x, parts.years, body.width, 1), screen, birth);
    }
    canvas.fill(parts.panel, canvas.palette.raised);
    let before = canvas.legible_on(Some(canvas.palette.raised));
    match &birth.born {
        Some(_) => paint_end(canvas, &parts, screen, birth),
        None => paint_question(canvas, &parts, screen, birth),
    }
    canvas.legible_on(before);
}

pub fn paint_picture(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, birth: &Birth, sign: &str) {
    if area.height < LEAST_PICTURE {
        return;
    }
    let size = Size { columns: area.width, rows: area.height };
    let newborn = birth.newborn((size, canvas.palette, screen.squares == Squares::Joined), sign);
    if let Some(sign) = newborn.sign().filter(|_| birth.born.is_none()) {
        let place = Area { x: area.x + sign.x, y: area.y + sign.y, ..sign };
        screen.mark(place, Hit::OnBirth(OnBirth::Signs));
    }
    let drawing = birth.drawing(newborn);
    drawing.paint(canvas, area);
    paint_sky(canvas, area, &drawing, birth);
}

struct Sky<'a> {
    area: Area,
    drawing: &'a Drawing,
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

impl Sky<'_> {
    fn write(
        &self,
        canvas: &mut Canvas<'_, '_>,
        (side, row): (Side, i32),
        lines: &[String],
        (color, share): (Rgb, f32),
        dress: fn(Ink) -> Ink,
    ) {
        let before = canvas.legible_on(None);
        for (line, row) in lines.iter().zip(row..).filter(|_| share > 0.0) {
            let width = canvas.width_of(line);
            let x = match side {
                Side::Left => self.area.x + EDGE + 1,
                Side::Right => self.area.right() - EDGE - 1 - width,
            };
            let column = x - self.area.x + width / 2;
            let paper = self.drawing.paper_at(column, row).unwrap_or(canvas.palette.base);
            let ink = dress(Ink::new(paper.mix(color.legible_on(paper, LEGIBLE), share)));
            canvas.text(x, self.area.y + row, line, ink);
        }
        canvas.legible_on(before);
    }
}

fn lines_of(canvas: &Canvas<'_, '_>, text: &str, width: i32, most: usize) -> Vec<String> {
    let mut lines = wrapped(canvas, text, width);
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(canvas.fit(&rest, width));
    }
    lines
}

fn paint_sky(canvas: &mut Canvas<'_, '_>, area: Area, drawing: &Drawing, birth: &Birth) {
    let palette = canvas.palette;
    let Look { day, told, why, stone, step, .. } = birth.look;
    let sky = Sky { area, drawing };
    let is_big = area.height >= BIG_PICTURE_FROM;
    let (top, low) = if is_big { (2, area.height / 2 - 1) } else { (0, area.height / 2) };
    let part = area.width / 4;
    let answer = |question: Question| birth.draft.answer_to(question).trim();
    let own = |ink: Ink| ink;
    let by = birth.plan.by.map(by_told).unwrap_or_default();
    sky.write(canvas, (Side::Right, top), &[by], (palette.bright, day), Ink::bold);
    let number = canvas.fit(&birth.told().unwrap_or_default(), part);
    sky.write(canvas, (Side::Right, top + 1), &[number], (palette.text, told), own);
    let words = format!("“{}”", answer(Question::Why));
    let lines = lines_of(canvas, &words, part, if is_big { 3 } else { 2 });
    sky.write(canvas, (Side::Left, top), &lines, (palette.text, why), Ink::italic);
    let narrow = (part * 4 / 5).max(14);
    for (side, question, color, share) in [
        (Side::Right, Question::InTheWay, palette.warn, stone),
        (Side::Left, Question::FirstStep, palette.accent, step),
    ] {
        let name = [words_of(question).name.to_owned()];
        sky.write(canvas, (side, low), &name, (color, share), Ink::bold);
        let lines = lines_of(canvas, answer(question), narrow, 2);
        sky.write(canvas, (side, low + 1), &lines, (palette.text, share), own);
    }
}

fn paint_years(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, birth: &Birth) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let Some(by) = birth.plan.by.filter(|_| birth.look.day > 0.0) else { return };
    let far = line.x + (line.width as f32 * birth.look.day).round() as i32;
    canvas.text(line.x, line.y, &"─".repeat((far - line.x).max(0) as usize), Ink::new(palette.faint));
    let last = by.strftime("%b %Y").to_string();
    let end = line.right() - canvas.width_of(&last);
    let mut free = canvas.text(line.x, line.y, "today ", Ink::new(palette.accent));
    let days = days_between(today, by).max(1) as f32;
    let new_years = (today.year() + 1..=by.year()).filter_map(|year| Date::new(year, 1, 1).ok());
    for day in new_years {
        let x = line.x + (days_between(today, day) as f32 / days * line.width as f32) as i32;
        let told = format!(" {} ", day.year());
        let width = canvas.width_of(&told);
        if x > free + 1 && x + width < end - 2 && x + width <= far {
            free = canvas.text(x, line.y, &told, Ink::new(palette.muted));
        }
    }
    if birth.look.day >= 1.0 {
        canvas.text(end - 1, line.y, " ", Ink::new(palette.accent));
        canvas.text(end, line.y, &last, Ink::new(palette.accent));
    }
}

fn is_answered(birth: &Birth, question: Question, today: Date) -> bool {
    !birth.draft.answer_to(question).is_empty() || birth.draft.is_said_by_the_name(question, today)
}

fn paint_trail(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, birth: &Birth) -> i32 {
    let palette = canvas.palette;
    let is_narrow = line.width < NARROW_BELOW;
    let gap = if line.width > 100 { 4 } else { 2 };
    let mut x = line.x;
    for question in Question::ALL {
        let is_here = question == birth.draft.at;
        let is_answered = is_answered(birth, question, screen.data.today.day);
        let is_past = !is_here && (is_answered || question <= birth.draft.reached);
        let (mark, ink) = match (is_here, is_past, is_answered) {
            (true, ..) => ("●", Ink::new(palette.bright).bold()),
            (_, true, true) => ("✓", Ink::new(palette.good)),
            (_, true, false) => ("·", Ink::new(palette.muted)),
            _ => ("○", Ink::new(palette.muted)),
        };
        let name = if is_narrow && !is_here { "" } else { words_of(question).name };
        let start = x;
        x = canvas.text(x, line.y, format!("{mark} {name}").trim_end(), ink);
        if is_past {
            screen.mark(Area::new(start, line.y, x - start, 1), Hit::OnBirth(OnBirth::Question(question)));
        }
        x += gap;
    }
    x
}

struct Button {
    name: String,
    key: &'static str,
    hit: Hit,
}

#[derive(Clone, Copy, PartialEq)]
enum Dress {
    Roomy,
    Short,
    NameOnly,
}

impl Dress {
    fn gap(self) -> i32 {
        if self == Self::Roomy { 2 } else { 1 }
    }

    fn name(self, name: &str) -> &str {
        if self == Self::Short && name == SAVE_NOW { SAVE } else { name }
    }

    fn key(self, key: &'static str) -> &'static str {
        match (self, key) {
            (Self::NameOnly, _) => "",
            (Self::Short, KEY_BACK) => "⇧Tab",
            _ => key,
        }
    }
}

fn button(name: &'static str, key: &'static str, does: OnBirth) -> Button {
    Button { name: name.to_owned(), key, hit: Hit::OnBirth(does) }
}

fn paint_buttons(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, buttons: Vec<Button>) {
    let palette = canvas.palette;
    let width = |canvas: &Canvas<'_, '_>, one: &Button, dress: Dress| {
        let key = canvas.width_of(dress.key(one.key));
        canvas.width_of(dress.name(&one.name)) + 2 + if key > 0 { key + dress.gap() } else { 0 }
    };
    let whole = |dress: &Dress| -> i32 {
        buttons.iter().map(|one| width(canvas, one, *dress) + dress.gap()).sum::<i32>() - dress.gap()
    };
    let dress = [Dress::Roomy, Dress::Short].into_iter().find(|dress| whole(dress) <= line.width);
    let dress = dress.unwrap_or(Dress::NameOnly);
    let mut x = line.x;
    for (at, one) in buttons.into_iter().enumerate() {
        let place = Area::new(x, line.y, width(canvas, &one, dress), 1);
        let paper = if at == 0 { palette.selection } else { palette.raised.mix(palette.text, 0.06) };
        canvas.fill(place, paper);
        let before = canvas.legible_on(Some(paper));
        let end = canvas.text(x + 1, line.y, dress.name(&one.name), Ink::new(palette.bright).bold());
        canvas.text(end + dress.gap(), line.y, dress.key(one.key), Ink::new(palette.muted));
        canvas.legible_on(before);
        screen.mark(place, one.hit);
        x = place.right() + dress.gap();
    }
}

fn hint_of(birth: &Birth) -> String {
    let question = birth.draft.at;
    let usual = || words_of(question).hint.to_owned();
    match question {
        Question::ByWhen => birth.plan.by.map_or_else(usual, |day| {
            let years = day.strftime("%-d %B %Y");
            format!("{}, the last day is {years}", life_core::text::with_capital(&by_told(day)))
        }),
        Question::DoneWhen => match birth.plan.told_aim() {
            Some(aim) if birth.plan.accounts.is_empty() => {
                format!("{aim} to reach, you type the number as it grows")
            }
            Some(aim) => format!("{aim} to reach, your savings are counted by themselves"),
            None => usual(),
        },
        Question::What if !birth.draft.has_a_name() && birth.draft.reached > Question::What => {
            "Leaving it empty forgets the other answers too".to_owned()
        }
        _ => usual(),
    }
}

fn paint_question(canvas: &mut Canvas<'_, '_>, parts: &Parts, screen: &Screen, birth: &Birth) {
    let palette = canvas.palette;
    let inner = parts.inner();
    let trail = Area::new(inner.x, parts.panel.y + i32::from(!parts.is_tight), inner.width, 1);
    let end_of_the_trail = paint_trail(canvas, trail, screen, birth);
    let question = birth.draft.at;
    let y = parts.question_row();
    let end = canvas.text(inner.x, y, words_of(question).asks, Ink::new(palette.bright).bold());
    if let Some(tied) = title_of_the_tied(&birth.draft, &screen.data) {
        let (start, y) = if parts.is_narrow() { (end_of_the_trail, trail.y) } else { (end, y) };
        let room = inner.right() - start - 2;
        let title = canvas.fit(&tied, room - canvas.width_of(LEADS_THERE));
        canvas.right(inner.right(), y, &format!("{title}{LEADS_THERE}"), Ink::new(palette.accent));
    }
    let field = parts.field(question);
    if question == Question::ByWhen {
        paint_choices(canvas, parts, screen, birth);
    }
    canvas.fill(field, palette.selection);
    let mut hint = (hint_of(birth), Ink::new(palette.muted));
    if let Some(problem) = &birth.problem {
        hint = (problem.clone(), Ink::new(palette.warn));
    } else if question == Question::What && birth.draft.has_a_name() {
        let name = format!("Sign: {}", name_of_sign(birth.sign()));
        let is_beside = inner.width >= ROOM_BESIDE_THE_FIELD;
        let (x, row) = if is_beside { (field.right() + 3, y + 1) } else { (inner.x, y + 2) };
        let end = canvas.text(x, row, &name, Ink::new(palette.accent));
        let after = if is_beside { "Down" } else { "Down shows the others" };
        let end = canvas.text(end + 2, row, after, Ink::new(palette.muted));
        screen.mark(Area::new(x, row, end - x, 1), Hit::OnBirth(OnBirth::Signs));
        if !is_beside {
            hint.0.clear();
        }
    }
    let told = canvas.fit(&hint.0, inner.width);
    canvas.text(inner.x, y + 2, &told, hint.1);
    let line = Area::new(inner.x, y + 4, inner.width, 1);
    paint_buttons(canvas, line, screen, buttons_of(birth));
}

fn buttons_of(birth: &Birth) -> Vec<Button> {
    let (question, has_a_name) = (birth.draft.at, birth.draft.has_a_name());
    let is_empty = birth.draft.answer_to(question).is_empty();
    let mut buttons = Vec::new();
    if has_a_name || question != Question::What {
        let name = match question {
            Question::FirstStep => SAVE,
            _ if is_empty => "Skip",
            _ => "Go on",
        };
        buttons.push(button(name, "Enter", OnBirth::GoOn));
    }
    if question != Question::What {
        buttons.push(button("Back", KEY_BACK, OnBirth::Back));
    }
    if has_a_name && question != Question::FirstStep {
        buttons.push(button(SAVE_NOW, "Ctrl+S", OnBirth::SaveNow));
    }
    buttons.push(button("Later", "Esc", OnBirth::Later));
    buttons
}

fn paint_choices(canvas: &mut Canvas<'_, '_>, parts: &Parts, screen: &Screen, birth: &Birth) {
    let palette = canvas.palette;
    let (mut x, y) = parts.choices();
    for (at, choice) in DAY_OFFERS.into_iter().enumerate() {
        let is_chosen = birth.choice == Some(at);
        let place = Area::new(x, y, choice.len() as i32 + 2, 1);
        let paper = if is_chosen { palette.selection } else { palette.raised.mix(palette.text, 0.06) };
        canvas.fill(place, paper);
        let before = canvas.legible_on(Some(paper));
        let ink = if is_chosen { Ink::new(palette.bright).bold() } else { Ink::new(palette.text) };
        canvas.text(x + 1, y, choice, ink);
        canvas.legible_on(before);
        screen.mark(place, Hit::OnBirth(OnBirth::Choice(at)));
        x = place.right() + 1;
    }
    if !parts.is_narrow() {
        canvas.text(x, y, OWN_DAY, Ink::new(palette.muted));
    }
}

fn paint_end(canvas: &mut Canvas<'_, '_>, parts: &Parts, screen: &Screen, birth: &Birth) {
    let palette = canvas.palette;
    let inner = parts.inner();
    let y = parts.panel.y + 1;
    let title = canvas.fit(&birth.plan.title, inner.width * 3 / 5);
    let end = canvas.text(inner.x, y, &title, Ink::new(palette.bright).bold());
    let facts = [birth.told(), birth.plan.by.map(by_told)];
    let facts = facts.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let facts = canvas.fit(&facts, inner.right() - end - 3);
    canvas.text(end + 3, y, &facts, Ink::new(palette.muted));
    let step = birth.draft.answer_to(Question::FirstStep).trim();
    if step.is_empty() {
        let hint = canvas.fit("It is in front of you. o adds the first step", inner.width);
        canvas.hint(inner.x, y + 1, &hint, Ink::new(palette.muted));
    } else {
        let end = canvas.text(inner.x, y + 1, "Now in Tasks: ", Ink::new(palette.muted));
        canvas.text(end, y + 1, &canvas.fit(step, inner.right() - end), Ink::new(palette.text));
    }
    let buttons = vec![
        button("To the mountains", "Enter", OnBirth::ToTheMountains),
        Button { name: "Take it all back".to_owned(), key: "u", hit: Hit::Key(Act::Undo) },
    ];
    paint_buttons(canvas, Area::new(inner.x, y + 3, inner.width, 1), screen, buttons);
}

pub fn paint_empty(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    let (parts, palette) = (Parts::of(body), canvas.palette);
    if parts.picture.height > 0 {
        let size = Size { columns: parts.picture.width, rows: parts.picture.height };
        let is_plain = screen.squares == Squares::Joined;
        let awaited = Newborn::awaited((size, palette, is_plain), MIST_OF_AN_EMPTY_PAGE);
        screen.mountains.awaited.get(awaited, Newborn::draw).paint(canvas, parts.picture);
    }
    canvas.fill(parts.panel, palette.raised);
    let before = canvas.legible_on(Some(palette.raised));
    let (inner, y) = (parts.inner(), parts.panel.y + 1);
    canvas.text(inner.x, y, ASKED_AT_FIRST, Ink::new(palette.bright).bold());
    if screen.mountains.kept.is_some() {
        let end = canvas.text(inner.x, y + 1, "Your words are kept.", Ink::new(palette.muted));
        paint_the_way_to_clear(canvas, (end + 2, y + 1));
    } else {
        let like = canvas.fit(LIKE_AT_FIRST, inner.width);
        canvas.text(inner.x, y + 1, &like, Ink::new(palette.muted));
    }
    let small = if screen.mountains.kept.is_some() { "A small goal" } else { "A small goal or a habit" };
    let room = inner.width - canvas.width_of(small) - ROOM_FOR_KEYS;
    let big = canvas.fit(&screen.way_to_a_big_goal(), room);
    let buttons = vec![
        Button { name: big, key: "O", hit: Hit::Key(Act::AddFilter) },
        Button { name: small.to_owned(), key: "v", hit: Hit::Key(Act::NextView) },
    ];
    paint_buttons(canvas, Area::new(inner.x, y + 3, inner.width, 1), screen, buttons);
    if !screen.data.big_goals.let_go.is_empty() {
        let hint = canvas.fit("z shows what you let go, to take it up again", inner.width);
        canvas.hint(inner.x, y + 4, &hint, Ink::new(palette.muted));
    }
    canvas.legible_on(before);
}

fn paint_the_way_to_clear(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32)) {
    let end = canvas.text(x, y, "X", Ink::new(canvas.palette.bright));
    let end = canvas.text(end + 1, y, "drops the draft", Ink::new(canvas.palette.muted));
    canvas.press(Area::new(x, y, end - x, 1), Act::Fill);
}

pub fn paint_what_is_kept(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) {
    let is_beside_goals = screen.is_on_mountains() && screen.shown_big_goal().is_some();
    let is_busy = screen.birth.is_some() || screen.sign_picker.is_some() || screen.is_line_below;
    if screen.mountains.kept.is_none() || !is_beside_goals || is_busy {
        return;
    }
    let palette = canvas.palette;
    let end = canvas.text(line.x, line.y, "O", Ink::new(palette.bright));
    let way = canvas.fit(&screen.way_to_a_big_goal(), line.right() - end - 16);
    let end = canvas.text(end + 1, line.y, &way, Ink::new(palette.accent));
    canvas.press(Area::new(line.x, line.y, end - line.x, 1), Act::AddFilter);
    paint_the_way_to_clear(canvas, (end + 2, line.y));
}
