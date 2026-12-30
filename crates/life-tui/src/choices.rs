use crate::canvas::{Area, Canvas, Ink};
use crate::days::DaysPart;
use crate::details::Detail;
use crate::focus::RhythmPart;
use crate::keys::Act;
use crate::theme::{Palette, Rgb};
use crate::watching::WatchWish;
use life_core::arrange::{Grouping, Sorting};
use life_core::countdown::CountdownState;
use life_core::habit::HabitState;
use life_core::layout::on_us_layout;
use life_core::matrix::{Level, Near, Quarter};
use life_core::own_filter::{Part, TagsMatch, When};
use life_core::place::Place as PlaceOfLight;
use life_core::timeline::Scale;
use life_core::timer::{Kept, Subject};
use life_core::today::Priority;
use life_core::tracked::OwnMeasure;
use life_core::views::{Layer, Shelf, Showing};
use opentui::prelude::{Component, Painter};

const REVEALED: f32 = 1.0;
const MOST_NUMBERS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulePart {
    Whole,
    Priorities,
    Date,
    Lists,
    Tags,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RuleValue {
    Name,
    Level(Level),
    Date(Near),
    List(String),
    Tag(String),
    Usual,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Part(Part),
    List(String),
    Folder(String),
    Tag(String),
    TagsMatch(TagsMatch),
    Level(Level),
    When(When),
    Words(Option<String>),
    Repeats(Option<bool>),
    Length(Option<bool>),
    Save,
    StartOver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tied {
    List(String),
    Goal(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Place { list: Option<String>, section: Option<String> },
    NewList(String),
    NewSection { list: String, title: String },
    Priority(Option<Priority>),
    Tag(String),
    Goal(Option<String>),
    Folder(Option<String>),
    Color(Option<&'static str>),
    Group(Grouping),
    Sort(Sorting),
    Scale(Scale),
    Rule(Quarter, RulePart),
    RuleValue(Quarter, RuleValue),
    Asked(Asked),
    Filter(String),
    FilterColor(String, &'static str),
    Shelf(Shelf),
    Shelves,
    Showing(Shelf, Showing),
    Field(Detail),
    Act(Act),
    Show(Layer),
    Focus(Option<Subject>),
    Keep(Kept),
    Rhythm(RhythmPart),
    RhythmValue(RhythmPart, String),
    Days(DaysPart),
    DaysValue(DaysPart, String),
    PlaceOfLight(Option<PlaceOfLight>),
    HabitState(HabitState),
    CountdownState(CountdownState),
    Remove(&'static str),
    TieTo(Option<String>),
    TieToANewOne,
    TieHere(Tied),
    TieANewProject(String),
    TakeUpAgain(String),
    LineToSave(String),
    Nothing,
    CountAccount(String),
    OpenLink(String),
    DropLink(String),
    AddLink,
    Attach(String),
    Manager(Option<&'static str>),
    Follow(String),
    FollowOwn(OwnMeasure),
    Watch(WatchWish),
    Archive,
    BringBack,
    DropList,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub aside: String,
    pub mark: Option<(&'static str, Rgb)>,
    pub is_current: bool,
    pub is_inside: bool,
    pub is_exact: bool,
    pub pick: Pick,
}

impl Choice {
    pub fn new(label: impl Into<String>, pick: Pick) -> Self {
        Self {
            label: label.into(),
            aside: String::new(),
            mark: None,
            is_current: false,
            is_inside: false,
            is_exact: false,
            pick,
        }
    }

    pub fn aside(self, aside: impl Into<String>) -> Self {
        Self { aside: aside.into(), ..self }
    }

    pub fn marked(self, mark: &'static str, color: Rgb) -> Self {
        Self { mark: Some((mark, color)), ..self }
    }

    pub fn current(self, is_current: bool) -> Self {
        Self { is_current, ..self }
    }

    pub fn exact(self, is_exact: bool) -> Self {
        Self { is_exact, ..self }
    }

    pub fn inside(self) -> Self {
        Self { is_inside: true, ..self }
    }
}

pub type Maker = Box<dyn Fn(&str) -> Vec<Choice>>;
const NOTHING_FOUND: &str = "Nothing with this name";
const WIDEST: i32 = 200;

pub struct ChoiceList {
    pub palette: Palette,
    choices: Vec<Choice>,
    maker: Option<Maker>,
    search: Option<Maker>,
    says_when_empty: &'static str,
    shown: Vec<Choice>,
    has_numbers: bool,
    at: usize,
}

impl ChoiceList {
    pub fn new(palette: Palette) -> Self {
        Self {
            palette,
            choices: Vec::new(),
            maker: None,
            search: None,
            says_when_empty: NOTHING_FOUND,
            shown: Vec::new(),
            has_numbers: false,
            at: 0,
        }
    }

    pub fn offer(&mut self, choices: Vec<Choice>, maker: Option<Maker>) {
        self.has_numbers = maker.is_none() && choices.len() <= MOST_NUMBERS;
        self.choices = choices;
        self.maker = maker;
        self.search = None;
        self.says_when_empty = NOTHING_FOUND;
        self.narrow("");
        self.at = self.shown.iter().position(|choice| choice.is_current).unwrap_or(0);
    }

    pub fn make_with(&mut self, maker: Maker) {
        self.has_numbers = false;
        self.says_when_empty = "Type a name to make a new project";
        self.maker = Some(maker);
    }

    pub fn search_with(&mut self, search: Maker, says_when_empty: &'static str) {
        self.has_numbers = false;
        self.search = Some(search);
        self.says_when_empty = says_when_empty;
    }

    pub fn say_when_empty(&mut self, says: &'static str) {
        self.says_when_empty = says;
    }

    pub fn is_searching(&self) -> bool {
        self.search.is_some()
    }

    pub fn stand_on(&mut self, pick: &Pick) {
        self.at = self.shown.iter().position(|choice| choice.pick == *pick).unwrap_or(self.at);
    }

    pub fn stand_first(&mut self) {
        self.at = 0;
    }

    pub fn narrow(&mut self, typed: &str) {
        if let Some(search) = self.search.as_ref().filter(|_| !typed.trim().is_empty()) {
            self.shown = search(typed.trim());
            self.at = 0;
            return;
        }
        let typed = typed.trim().to_lowercase();
        let found = |wanted: &str| -> Vec<Choice> {
            let holds = |choice: &&Choice| choice.label.to_lowercase().contains(wanted);
            let mut found: Vec<Choice> = self.choices.iter().filter(holds).cloned().collect();
            found.sort_by_key(|choice| !choice.label.to_lowercase().starts_with(wanted));
            found
        };
        self.shown = if typed.is_empty() { self.choices.clone() } else { found(&typed) };
        if self.shown.is_empty() {
            self.shown = found(&on_us_layout(&typed).to_lowercase());
        }
        self.at = 0;
    }

    pub fn offer_new(&mut self, typed: &str) {
        if let Some(maker) = &self.maker {
            let mut made = maker(typed.trim());
            for exact in made.extract_if(.., |made| made.is_exact) {
                let known = self.shown.iter().position(|choice| choice.pick == exact.pick);
                let first = known.map_or(exact, |known| self.shown.remove(known));
                self.shown.insert(0, first);
            }
            made.retain(|made| !self.shown.iter().any(|choice| choice.pick == made.pick));
            self.shown.extend(made);
        }
    }

    pub fn step(&mut self, by: isize) {
        let count = self.shown.len().max(1) as isize;
        self.at = (self.at as isize + by).rem_euclid(count) as usize;
    }

    pub fn picked(&self) -> Option<Pick> {
        self.shown.get(self.at).map(|choice| choice.pick.clone())
    }

    pub fn label(&self) -> Option<String> {
        self.shown.get(self.at).map(|choice| choice.label.clone())
    }

    pub fn numbered(&self, digit: char) -> Option<Pick> {
        let number = digit.to_digit(10).filter(|_| self.has_numbers)? as usize;
        let index = if number == 0 { MOST_NUMBERS } else { number } - 1;
        self.shown.get(index).map(|choice| choice.pick.clone())
    }

    pub fn labels(&self) -> Vec<&str> {
        self.shown.iter().map(|choice| choice.label.as_str()).collect()
    }

    pub fn len(&self) -> usize {
        self.shown.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    pub fn widest(&self, measure: impl Fn(&str) -> i32) -> i32 {
        let width = |choice: &Choice| {
            measure(&choice.label) + measure(&choice.aside) + if choice.is_inside { 2 } else { 0 }
        };
        if self.is_searching() {
            return WIDEST;
        }
        self.choices.iter().map(width).max().unwrap_or_default()
    }

    fn first_shown(&self, rows: usize) -> usize {
        (self.at + 1).saturating_sub(rows)
    }

    pub fn point_at(&mut self, row: usize, rows: usize) -> Option<Pick> {
        let index = self.first_shown(rows) + row;
        if index >= self.shown.len() {
            return None;
        }
        self.at = index;
        self.picked()
    }
}

impl Component for ChoiceList {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        let area = canvas.area();
        let rows = area.height.max(0) as usize;
        if self.shown.is_empty() {
            canvas.text(1, 0, self.says_when_empty, Ink::new(palette.muted));
        }
        let first = self.first_shown(rows);
        let has_marks = self.shown.iter().any(|choice| choice.mark.is_some());
        for (y, (index, choice)) in (0..).zip(self.shown.iter().enumerate().skip(first).take(rows)) {
            let is_selected = index == self.at;
            if is_selected {
                canvas.fill(Area::new(0, y, area.width, 1), palette.selection);
            }
            let mut x = 1;
            if self.has_numbers {
                let number = (index + 1) % MOST_NUMBERS;
                canvas.text(x, y, &number.to_string(), Ink::new(palette.muted));
                x += 3;
            }
            if choice.is_inside {
                x += 2;
            }
            if let Some((mark, color)) = choice.mark {
                canvas.text(x, y, mark, Ink::new(color).bold());
            }
            if has_marks && !choice.is_inside {
                x += 2;
            }
            let mut end = area.width - 1;
            if choice.is_current {
                end = canvas.right(end, y, "✓", Ink::new(palette.good)) - 2;
            }
            end = canvas.right(end, y, &choice.aside, Ink::new(palette.muted)) - 1;
            let ink = Ink::new(if is_selected { palette.bright } else { palette.text });
            canvas.text(x, y, &canvas.fit(&choice.label, end - x), ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(labels: &[&str], maker: Option<Maker>) -> ChoiceList {
        let mut list = ChoiceList::new(Palette::default());
        let tag = |label: &&str| Choice::new(*label, Pick::Tag((*label).to_owned()));
        list.offer(labels.iter().map(tag).collect(), maker);
        list
    }

    #[test]
    fn typing_narrows_the_choices_on_both_layouts_and_names_come_first() {
        let mut list = list(&["Homework", "Work", "Дача"], None);
        list.narrow("work");
        assert_eq!(list.labels(), ["Work", "Homework"]);
        list.narrow("цщкл");
        assert_eq!(list.labels(), ["Work", "Homework"], "typed on the Russian layout");
        list.narrow("дач");
        assert_eq!(list.labels(), ["Дача"]);
        list.narrow("nothing");
        assert_eq!((list.picked(), list.is_empty()), (None, true));
    }

    #[test]
    fn a_new_name_is_offered_last_and_numbers_pick_from_short_lists() {
        let maker: Maker =
            Box::new(|typed| vec![Choice::new(format!("New {typed}"), Pick::Tag(typed.to_owned()))]);
        let mut makes = list(&["one", "two"], Some(maker));
        makes.narrow("tw");
        makes.offer_new("tw");
        assert_eq!(makes.labels(), ["two", "New tw"]);
        assert_eq!(makes.numbered('1'), None);
        let list = list(&["one", "two"], None);
        assert_eq!(list.numbered('2'), Some(Pick::Tag("two".to_owned())));
        assert_eq!((list.numbered('0'), list.numbered('3')), (None, None));
    }
}
