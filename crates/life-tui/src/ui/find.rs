use super::{Typing, Ui};
use crate::calendar::Way;
use crate::commands::{Command, Doing, History, commands};
use crate::details::Detail;
use crate::finder::{Deed, FinderList, Finding, Row, Target, deeds, rows_of_deeds};
use crate::habits::OnHabit;
use crate::keys::{Act, on_us_layout};
use crate::page::Page;
use crate::screen::{RowId, Screen};
use crate::tasks::Column;
use crate::theme::Palette;
use jiff::civil::Date;
use life_core::action;
use life_core::arrange::{Arrangement, GroupKey, Grouping};
use life_core::filter::Filter;
use life_core::find::{Index, What};
use life_core::focus::Period;
use life_core::today::{Entry, EntryState, EntryType};
use life_core::views::{CalendarView, TasksView};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};

const MOST_WIDTH: i32 = 96;
const PADDING: i32 = 1;
const ROWS_AROUND: i32 = 6;
const MOST_ROWS: i32 = 16;
const ROWS_KEPT_FREE: i32 = 2;
const PAGE_OF_ROWS: isize = 10;
const ASKS_FOR_ANYTHING: &str = "Find a task, a file, a page, a command, a day";
const ASKS_WHAT_TO_DO: &str = "What to do with it";
const PUT_IT_DOWN: &str = "Put it down first: Enter leaves it here, Esc takes it back";

struct Acting {
    what: What,
    title: String,
    typed: String,
    at: usize,
}

pub(super) struct Finder {
    panel: View,
    pub(super) input: Input,
    list: Custom<FinderList>,
    hint: Text,
    index: RefCell<Index>,
    commands: RefCell<Vec<Command>>,
    acting: RefCell<Option<Acting>>,
    beneath: RefCell<Typing>,
    was_in_chat: Cell<bool>,
    shows_all: Cell<bool>,
}

impl Finder {
    pub fn new(app: &App, palette: Palette) -> Self {
        let finder = Self {
            panel: View::new(app).absolute().padding_x(PADDING as u32).padding_y(1).visible(false),
            input: Input::new(app).scroll_margin(0.0).grow(1.0).placeholder(ASKS_FOR_ANYTHING),
            list: Custom::new(app, FinderList::new(palette)).shrink(0.0),
            hint: Text::new(app, "").truncate(true),
            index: RefCell::default(),
            commands: RefCell::default(),
            acting: RefCell::default(),
            beneath: RefCell::new(Typing::Nothing),
            was_in_chat: Cell::new(false),
            shows_all: Cell::new(false),
        };
        let indented = || View::new(app).row().height(1).padding_x(2);
        let line = indented().child(&finder.input);
        let hint = indented().child(&finder.hint);
        finder.panel.add(&line).add(&Text::new(app, " ")).add(&finder.list);
        finder.panel.add(&Text::new(app, " ")).add(&hint);
        app.root().add(&finder.panel);
        finder
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.panel.bg(palette.raised.mix(palette.text, 0.06).color());
        self.input
            .focused_colors(palette.bright.color(), Color::TRANSPARENT)
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.color());
        self.hint.fg(palette.muted.color());
        self.list.update(|list| list.palette = palette);
    }

    fn chosen(&self) -> Option<Target> {
        self.list.with(|list| list.chosen().map(|line| line.target.clone()))
    }

    fn chosen_thing(&self) -> Option<What> {
        match self.chosen()? {
            Target::Thing(what) => Some(what),
            Target::Deed(_) => self.acting.borrow().as_ref().map(|acting| acting.what.clone()),
            _ => None,
        }
    }
}

const HINT_GAP: &str = "   ";

fn hint_for(target: Option<&Target>, deeds: &[(Deed, &'static str, &'static str)]) -> String {
    let first = match target {
        None => return "Esc closes".to_owned(),
        Some(Target::Thing(_)) => "Enter opens",
        Some(Target::Command(_) | Target::Deed(_)) => "Enter does it",
        Some(Target::File(_)) => "Enter shows it in its project",
        Some(Target::More) => "Enter shows them all",
        Some(Target::SaveAsFilter(_)) => "Enter makes a filter of it",
        Some(Target::Write(_)) => "Enter starts a new entry with it",
    };
    let is_acting = matches!(target, Some(Target::Deed(_)));
    let mut hints = vec![first.to_owned()];
    if deeds.len() > 1 && !is_acting {
        hints.push("Tab more".to_owned());
        let with_keys = deeds.iter().filter(|(_, _, key)| key.starts_with("Ctrl"));
        hints.extend(with_keys.map(|(_, told, key)| format!("{key} {}", told.to_lowercase())));
    }
    hints.push(if is_acting { "Esc goes back" } else { "Esc closes" }.to_owned());
    hints.join(HINT_GAP)
}

impl Ui {
    pub(super) fn listen_to_finder(&self) {
        let finder = &self.0.finder;
        let ui = self.clone();
        finder.input.on_key(move |cx, key| {
            if ui.steer_finder(key) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        finder.input.on_change(move |_, _| {
            ui.0.finder.shows_all.set(false);
            ui.search();
        });
        let ui = self.clone();
        finder.list.on_mouse(move |cx, event| {
            ui.feel(event);
            let list = &ui.0.finder.list;
            let point = || {
                let row = (f64::from(event.y) - list.rect().screen_y).max(0.0) as usize;
                list.update(|list| list.point_at(row))
            };
            match event.kind {
                MouseEventKind::ScrollUp => list.update(|list| list.leap(-1)),
                MouseEventKind::ScrollDown => list.update(|list| list.leap(1)),
                MouseEventKind::Down(MouseButton::Left) if point() => ui.follow_found(),
                MouseEventKind::Down(MouseButton::Right) if point() => ui.offer_deeds(),
                MouseEventKind::Down(MouseButton::Left | MouseButton::Right | MouseButton::Middle) => {}
                _ => return,
            }
            ui.tell_in_finder();
            cx.prevent_default();
            cx.stop_propagation();
        });
        let ui = self.clone();
        finder.hint.on_mouse(move |cx, event| {
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                let x = f64::from(event.x) - ui.0.finder.hint.rect().screen_x;
                ui.click_on_finder_hint(x.max(0.0) as usize);
                cx.prevent_default();
                cx.stop_propagation();
            }
        });
    }

    fn click_on_finder_hint(&self, x: usize) {
        let told = self.finder_hint();
        let mut start = 0;
        for hint in told.split(HINT_GAP) {
            let end = start + hint.chars().count();
            if (start..end).contains(&x) {
                match hint.split(' ').next() {
                    Some("Enter") => self.follow_found(),
                    Some("Tab") => self.offer_deeds(),
                    Some("Ctrl+D") => self.do_with_key(&[Deed::Finish, Deed::Reopen]),
                    Some("Ctrl+T") => self.do_with_key(&[Deed::Today]),
                    _ if self.0.finder.acting.borrow().is_some() => self.return_to_found(),
                    _ => self.close_finder(),
                }
                return;
            }
            start = end + HINT_GAP.len();
        }
    }

    pub(super) fn is_finding(&self) -> bool {
        *self.0.typing.borrow() == Typing::Finding
    }

    pub(super) fn open_finder(&self) {
        let is_held = self.0.screen.with(|screen| {
            let is_a_draft = screen.draft.as_ref().is_some_and(|draft| draft.way != Way::Nudged);
            is_a_draft || screen.tasks.carrying.is_some()
        });
        if is_held {
            self.say(PUT_IT_DOWN);
            return;
        }
        if self.is_finding() {
            return;
        }
        self.settle_nudges();
        let finder = &self.0.finder;
        self.forget_half_a_command();
        finder.was_in_chat.set(self.0.chat.has_focus());
        *finder.beneath.borrow_mut() = self.0.typing.replace(Typing::Finding);
        finder.acting.take();
        finder.shows_all.set(false);
        finder.input.set_value("").perform(EditorAction::VisualLineHome);
        finder.input.placeholder(ASKS_FOR_ANYTHING);
        self.learn_what_is_there();
        self.search();
        self.0.screen.update(|screen| screen.projects.grow_stale());
        self.look_at_files();
        self.cover_the_page();
        finder.panel.visible(true);
        finder.input.focus();
        self.place_finder();
    }

    fn learn_what_is_there(&self) {
        let finder = &self.0.finder;
        let store = self.0.store.borrow();
        let history = History { can_undo: store.can_undo(), can_redo: store.can_redo() };
        self.0.screen.with(|screen| {
            *finder.index.borrow_mut() = Index::of(&store, &screen.data);
            *finder.commands.borrow_mut() = commands(screen, history);
        });
        let ui = self.clone();
        self.0.app.set_timeout(std::time::Duration::ZERO, move |_| {
            ui.0.finder.index.borrow().vocabulary();
        });
    }

    pub(super) fn renew_finder(&self) {
        if self.is_finding() {
            self.learn_what_is_there();
            self.renew_found();
        }
    }

    pub(super) fn renew_found(&self) {
        if self.is_finding() {
            let rows = self.rows_found();
            self.0.finder.list.update(|list| list.renew(rows));
            self.tell_in_finder();
        }
    }

    pub(super) fn keep_the_finder_open(&self) -> bool {
        let has_typed = !self.0.finder.input.value().trim().is_empty();
        if has_typed {
            self.0.finder.hint.set_text(super::back::HOW_TO_OPEN);
        }
        has_typed
    }

    pub(super) fn close_finder(&self) {
        if !self.is_finding() {
            return;
        }
        let finder = &self.0.finder;
        let beneath = finder.beneath.replace(Typing::Nothing);
        finder.panel.visible(false);
        finder.list.update(|list| list.offer(Vec::new()));
        *finder.index.borrow_mut() = Index::default();
        self.0.app.blur();
        self.0.typing.replace(beneath.clone());
        self.cover_the_page();
        match beneath {
            Typing::Choosing => self.focus_chooser(),
            Typing::Nothing if finder.was_in_chat.get() => self.focus_chat(),
            Typing::Nothing => {}
            _ => self.0.capture.input.focus(),
        }
    }

    fn leave_everything_open(&self) {
        let was_in_chat = self.0.finder.was_in_chat.get();
        self.close_finder();
        self.close_chooser();
        if *self.0.typing.borrow() != Typing::Nothing {
            self.close_capture();
        }
        if was_in_chat {
            self.leave_chat();
        }
        self.close_picker();
    }

    pub(super) fn place_finder(&self) {
        let finder = &self.0.finder;
        let (width, height) = (i32::from(self.0.app.size().0), i32::from(self.0.app.size().1));
        let own = MOST_WIDTH.min(width - 2).max(1);
        let rows = MOST_ROWS.min(height - ROWS_AROUND - ROWS_KEPT_FREE).max(1);
        let tall = rows + ROWS_AROUND;
        finder.list.height(rows as u32);
        finder
            .panel
            .width(own as u32)
            .height(tall as u32)
            .position(Edge::Left, ((width - own) / 2).max(0) as u32)
            .position(Edge::Top, ((height - tall) / 3).max(0) as u32);
    }

    fn rows_found(&self) -> Vec<Row> {
        let finder = &self.0.finder;
        let text = finder.input.value();
        let (index, commands) = (finder.index.borrow(), finder.commands.borrow());
        self.0.screen.with(|screen| match &*finder.acting.borrow() {
            Some(acting) => rows_of_deeds(&acting.title, &acting.what, screen, &text),
            None => {
                let recent = screen.tasks.views.recent();
                let shows_all = finder.shows_all.get();
                Finding { index: &index, commands: &commands, recent, screen, shows_all }.rows(&text)
            }
        })
    }

    fn search(&self) {
        let rows = self.rows_found();
        self.0.finder.list.update(|list| list.offer(rows));
        self.tell_in_finder();
    }

    fn tell_in_finder(&self) {
        self.0.finder.hint.set_text(self.finder_hint());
    }

    fn finder_hint(&self) -> String {
        let chosen = self.0.finder.chosen();
        let deeds = match &chosen {
            Some(Target::Thing(what)) => self.0.screen.with(|screen| deeds(what, screen)),
            _ => Vec::new(),
        };
        hint_for(chosen.as_ref(), &deeds)
    }

    pub fn found(&self) -> Vec<String> {
        let title = |row: &Row| match row {
            Row::Heading(heading) => format!("[{heading}]"),
            Row::Line(line) => line.title.clone(),
        };
        if !self.is_finding() {
            return Vec::new();
        }
        self.0.finder.list.with(|list| list.rows().iter().map(title).collect())
    }

    fn steer_finder(&self, key: &KeyEvent) -> bool {
        let list = &self.0.finder.list;
        let us = on_us_layout(key);
        let is = |name: &str| key.matches(name) || us.matches(name);
        match () {
            () if is("escape") && self.0.finder.acting.borrow().is_some() => self.return_to_found(),
            () if is("escape") || is("ctrl+c") || is("ctrl+k") => {
                self.close_finder();
                return true;
            }
            () if is("return") => {
                self.follow_found();
                return true;
            }
            () if is("down") || is("ctrl+n") || is("ctrl+j") => list.update(|list| list.step(1)),
            () if is("up") || is("ctrl+p") => list.update(|list| list.step(-1)),
            () if is("pagedown") => list.update(|list| list.leap(PAGE_OF_ROWS)),
            () if is("pageup") => list.update(|list| list.leap(-PAGE_OF_ROWS)),
            () if is("tab") => self.offer_deeds(),
            () if is("shift+tab") => self.return_to_found(),
            () if is("ctrl+d") => self.do_with_key(&[Deed::Finish, Deed::Reopen]),
            () if is("ctrl+t") => self.do_with_key(&[Deed::Today]),
            () => return false,
        }
        self.tell_in_finder();
        true
    }

    fn do_with_key(&self, wanted: &[Deed]) {
        let Some(what) = self.0.finder.chosen_thing() else { return };
        let offered = self.0.screen.with(|screen| deeds(&what, screen));
        match offered.iter().find(|(deed, _, _)| wanted.contains(deed)) {
            Some((deed, _, _)) => self.do_deed(*deed, &what),
            None => self.say("That works on tasks and events"),
        }
    }

    fn offer_deeds(&self) {
        let finder = &self.0.finder;
        let Some(Target::Thing(what)) = finder.chosen() else { return };
        if self.0.screen.with(|screen| deeds(&what, screen)).len() < 2 {
            return;
        }
        let (title, at) =
            finder.list.with(|list| (list.chosen().map(|line| line.title.clone()), list.place()));
        let typed = finder.input.value();
        *finder.acting.borrow_mut() = Some(Acting { what, title: title.unwrap_or_default(), typed, at });
        finder.input.set_value("");
        finder.input.placeholder(ASKS_WHAT_TO_DO);
        self.search();
    }

    fn return_to_found(&self) {
        let finder = &self.0.finder;
        let Some(acting) = finder.acting.take() else { return };
        let shows_all = finder.shows_all.get();
        finder.input.placeholder(ASKS_FOR_ANYTHING);
        finder.input.set_value(&acting.typed);
        finder.shows_all.set(shows_all);
        self.search();
        finder.list.update(|list| list.stand_at(acting.at));
        self.tell_in_finder();
    }

    fn follow_found(&self) {
        match self.0.finder.chosen() {
            Some(Target::Thing(what)) => self.open_found(&what),
            Some(Target::Command(command)) => self.run(&command),
            Some(Target::Deed(deed)) => {
                if let Some(what) = self.0.finder.chosen_thing() {
                    self.do_deed(deed, &what);
                }
            }
            Some(Target::File(path)) => {
                self.0.history.borrow_mut().jumps();
                self.leave_everything_open();
                self.go(Page::Projects);
                self.0.screen.update(|screen| screen.show_file(&path));
                self.follow_files();
            }
            Some(Target::More) => {
                self.0.finder.shows_all.set(true);
                let at = self.0.finder.list.with(FinderList::place);
                self.search();
                self.0.finder.list.update(|list| list.stand_at(at));
                self.tell_in_finder();
            }
            Some(Target::SaveAsFilter(asks)) => {
                self.leave_everything_open();
                self.go(Page::Tasks);
                self.draft_from_search(*asks);
            }
            Some(Target::Write(text)) => {
                self.leave_everything_open();
                self.open_capture(Typing::New, &text);
            }
            None => {}
        }
    }

    fn remember_as_recent(&self, name: String) {
        self.0.screen.update(|screen| screen.tasks.views.chose(name));
        self.remember_views();
    }

    fn run(&self, command: &Command) {
        self.leave_everything_open();
        self.remember_as_recent(command.name());
        match command.doing {
            Doing::Act(Act::AddList) => {
                self.go(Page::Tasks);
                self.name_a_list();
            }
            Doing::Act(Act::AddFilter) => {
                self.go(Page::Tasks);
                self.draft_a_filter();
            }
            Doing::ChangeFilter => {
                let which = self.0.screen.with(|screen| screen.tasks.which.clone());
                if let Filter::Own(own) = which {
                    self.change_a_filter(&own);
                }
            }
            Doing::Shelves => {
                self.go(Page::Tasks);
                self.choose_shelf();
            }
            Doing::MeasureAll => self.measure_all(),
            Doing::Attach => self.open_attach(),
            Doing::Obsidian => self.open_obsidian(),
            Doing::Manager => self.choose_manager(),
            Doing::Act(act) => self.perform(act),
            Doing::Page(page) => self.go(page),
            Doing::Statistics => self.open_statistics(Period::Week, self.today()),
            Doing::TasksView(view) => {
                self.go(Page::Tasks);
                self.show_tasks_view(view);
            }
            Doing::ProjectsView(view) => {
                self.go(Page::Projects);
                self.show_projects_view(view);
            }
            Doing::GoalsView(view) => {
                self.go(Page::Goals);
                self.show_goals_view(view);
            }
            Doing::Links => self.choose_link(),
            Doing::TakeUpAgain => {
                self.choose_what_was_let_go();
            }
            Doing::TieToABigGoal => self.perform(Act::TakeBreak),
            Doing::Calm(is_calm) => {
                self.0.screen.update(|screen| screen.tasks.views.move_calmly(is_calm));
                self.remember_views();
                self.say(if is_calm { "Pictures stand still now" } else { "Animations play again" });
            }
            Doing::CalendarView(view) => {
                self.go(Page::Calendar);
                self.show_view(view);
            }
            Doing::Group(group) => self.arrange(|now| Arrangement { group, ..now }),
            Doing::Sort(sort) => self.arrange(|now| Arrangement { sort, ..now }),
            Doing::New { form: Some(kind), .. } => self.open_form(kind, None),
            Doing::New { word: "", .. } => self.open_capture(Typing::New, ""),
            Doing::New { word, .. } => self.open_capture(Typing::New, &format!("{word} ")),
        }
    }

    fn do_deed(&self, deed: Deed, what: &What) {
        let What::Entry(reference) = what else {
            match (deed, what) {
                (Deed::Finish, What::Habit(habit)) => {
                    self.do_on_habit(&RowId::Habit(habit.clone()), OnHabit::Press);
                    self.return_to_found();
                }
                (Deed::Pin, What::Countdown(countdown)) => {
                    self.pin_countdown(countdown);
                    self.return_to_found();
                }
                (Deed::Drop, _) => {
                    self.open_found(what);
                    self.perform(Act::Drop);
                }
                (Deed::Fields, _) => {
                    self.leave_everything_open();
                    self.edit_found(what);
                }
                _ => self.open_found(what),
            }
            return;
        };
        let today = self.today();
        match deed {
            Deed::Open => return self.open_found(what),
            Deed::Fields => {
                self.leave_everything_open();
                return self.edit_found(what);
            }
            Deed::AnotherDay => {
                self.open_found(what);
                return self.perform(Act::Move);
            }
            Deed::Finish | Deed::Reopen => self.finish_named(reference),
            Deed::Today => self.move_one(reference, today, "Planned for today"),
            Deed::Tomorrow => {
                self.move_one(reference, today.tomorrow().unwrap_or(today), "Moved to tomorrow");
            }
            Deed::Drop => self.drop_named(reference),
            Deed::Pin => {}
        }
        self.return_to_found();
    }

    pub(super) fn drop_named(&self, reference: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        let changes = action::let_go(&self.0.store.borrow(), &entry);
        if self.commit(changes).is_some() {
            self.say(&format!("Dropped: {}. Press u to undo", entry.text));
        }
    }

    pub(super) fn open_found(&self, what: &What) {
        self.0.history.borrow_mut().jumps();
        self.leave_everything_open();
        self.0.screen.update(|screen| screen.message = None);
        self.remember_as_recent(what.name());
        let is_there = match what {
            What::Entry(reference) => self.show_entry(reference),
            What::Tasks(filter) => self.show_filter(filter),
            What::Section { list, section } => self.show_section(list, section),
            What::Folder(name) => self.show_folder(name),
            What::Calendar(day) => {
                self.open_calendar(*day);
                true
            }
            What::Journal(day) => {
                self.open_day(*day);
                true
            }
            What::BigGoal(goal) if self.is_let_go(goal) => {
                self.choose_what_was_let_go_from(goal);
                true
            }
            What::Goal(_) | What::BigGoal(_) | What::Milestone { .. } => self.show_on(Page::Goals, what),
            What::Habit(reference) => {
                self.show_on_goals(RowId::Habit(reference.clone()));
                true
            }
            What::Countdown(reference) => {
                self.show_on_goals(RowId::Countdown(reference.clone()));
                true
            }
            What::Measure(_) => self.show_on(Page::Health, what),
            What::Item(_) => self.show_on(Page::Library, what),
            What::Account(_) | What::Bill(_) | What::Budget(_) | What::Transaction(_) => {
                self.show_on(Page::Money, what)
            }
            What::Review(_) => self.show_on(Page::Review, what),
        };
        if !is_there {
            self.edit_found(what);
        }
        self.remember_views();
    }

    fn edit_found(&self, what: &What) {
        match what {
            What::Tasks(Filter::List(list)) => self.open_form("list", Some(list.clone())),
            What::Tasks(Filter::Own(own)) => {
                self.show_filter(&Filter::Own(own.clone()));
                self.change_a_filter(own);
            }
            what => {
                if let Some(id) = row_of(what) {
                    self.edit_fields_of(id);
                }
            }
        }
    }

    fn show_on(&self, page: Page, what: &What) -> bool {
        self.go(page);
        let is_a_measure = page == Page::Health && matches!(what, What::Measure(_));
        let id = row_of(what).filter(|id| is_a_measure || self.shows(id));
        let is_there = id.is_some();
        self.select(id);
        is_there
    }

    pub(super) fn show_entry(&self, reference: &str) -> bool {
        self.0.history.borrow_mut().jumps();
        let Some(entry) = self.entry_now(reference) else {
            self.say("It is gone");
            return true;
        };
        let day = entry.day_nearest(self.today()).unwrap_or(self.today());
        match entry.entry_type {
            EntryType::Task => self.show_task(&entry),
            EntryType::Event => self.show_event(&entry, day) || self.show_in_journal(&entry, day),
            EntryType::Note => self.show_in_journal(&entry, day),
        }
    }

    fn show_task(&self, entry: &Entry) -> bool {
        let task = entry.reference.as_str();
        self.go(Page::Tasks);
        self.0.screen.update(|screen| {
            let Screen { tasks: page, data, .. } = screen;
            if page.is_stale() {
                page.learn(data);
            }
            let own = page.home_of(task, data);
            let everywhere = if entry.state == EntryState::Done { Filter::Done } else { Filter::All };
            [own, everywhere].into_iter().any(|place| {
                page.uncover(&place, data);
                page.go_to(place, task, data);
                let stands_on = |task: &str| page.selected() == Some(&RowId::Entry(task.to_owned()));
                let is_inside = entry.parent.as_deref().is_some_and(stands_on);
                if stands_on(task) {
                    return true;
                }
                if is_inside {
                    page.select(RowId::Detail(Detail::Subtask(task.to_owned())), data);
                }
                is_inside
            })
        })
    }

    fn show_event(&self, entry: &Entry, day: Date) -> bool {
        self.open_calendar(day);
        if self.0.screen.with(|screen| screen.calendar.view() == CalendarView::Year) {
            self.zoom_into(day);
        }
        let id = RowId::Entry(entry.reference.clone());
        let is_there = self.0.screen.with(|screen| screen.visible_day_of(&id).is_some());
        if is_there {
            self.0.screen.update(|screen| screen.choose_thing(id, day));
        }
        is_there
    }

    fn show_in_journal(&self, entry: &Entry, day: Date) -> bool {
        self.open_day(day);
        let id = Some(RowId::Entry(entry.reference.clone())).filter(|id| self.shows(id));
        let is_there = id.is_some();
        self.select(id);
        is_there
    }

    pub(super) fn show_filter(&self, filter: &Filter) -> bool {
        self.go(Page::Tasks);
        self.0.screen.update(|screen| {
            screen.tasks.uncover(filter, &screen.data);
            screen.tasks.select(RowId::List(filter.clone()), &screen.data);
            screen.tasks.enter(Column::Tasks);
        });
        true
    }

    fn show_folder(&self, name: &str) -> bool {
        self.go(Page::Tasks);
        self.0.screen.update(|screen| {
            screen.tasks.views.fold_folder(name, false);
            screen.tasks.learn(&screen.data);
            screen.tasks.select(RowId::Folder(name.to_owned()), &screen.data);
        });
        true
    }

    fn show_section(&self, list: &str, section: &str) -> bool {
        let filter = Filter::List(list.to_owned());
        self.show_filter(&filter);
        let key = GroupKey::Section(Some(section.to_owned()));
        let id = RowId::Group(key.clone());
        self.0.screen.update(|screen| screen.tasks.views.fold_group(&filter, &key, false));
        self.arrange(|now| now);
        if !self.shows(&id) {
            if self.0.screen.with(|screen| screen.tasks.view() != TasksView::Board) {
                self.show_tasks_view(TasksView::List);
            }
            self.arrange(|now| Arrangement { group: Grouping::Section, ..now });
            self.say("Grouped by section to show it. S changes it");
        }
        self.select(Some(id));
        true
    }
}

fn row_of(what: &What) -> Option<RowId> {
    Some(match what {
        What::Entry(reference) => RowId::Entry(reference.clone()),
        What::Tasks(filter) => RowId::List(filter.clone()),
        What::Folder(name) => RowId::Folder(name.clone()),
        What::Goal(reference) => RowId::Goal(reference.clone()),
        What::BigGoal(reference) => RowId::BigGoal(reference.clone()),
        What::Milestone { reference, .. } => RowId::Milestone(reference.clone()),
        What::Habit(reference) => RowId::Habit(reference.clone()),
        What::Countdown(reference) => RowId::Countdown(reference.clone()),
        What::Measure(name) => RowId::Measure(name.clone()),
        What::Item(reference) => RowId::Item(reference.clone()),
        What::Account(name) => RowId::Account(name.clone()),
        What::Bill(reference) => RowId::Bill(reference.clone()),
        What::Budget(category) => RowId::Budget(category.clone()),
        What::Transaction(reference) => RowId::Transaction(reference.clone()),
        What::Review(week) => RowId::Review(*week),
        What::Section { .. } | What::Calendar(_) | What::Journal(_) => return None,
    })
}
