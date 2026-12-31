use super::{Typing, Ui, form_context};
use crate::canvas::Area;
use crate::details::{Detail, wrap};
use crate::form;
use crate::pages::calendar::parts_of;
use crate::pages::tasks::{HEADER, Placed, columns, details_area, placed_details};
use crate::screen::{Message, RowId, Screen};
use crate::theme::Palette;
use life_core::capture::{parse_subtask, time_and_length};
use life_core::event::{Fields, Value};
use life_core::repeat::Repeat;
use life_core::text::merged;
use life_core::{Change, fields, schema};
use opentui::prelude::*;
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
struct Writing {
    task: String,
    title: String,
    detail: Detail,
    before: String,
}

pub(super) struct Writer {
    pub(super) line: Input,
    pub(super) text: Textarea,
    writing: RefCell<Option<Writing>>,
}

impl Writer {
    pub fn new(app: &App) -> Self {
        let writer = Self {
            line: Input::new(app).scroll_margin(0.0).absolute().visible(false),
            text: Textarea::new(app).wrap(WrapMode::Word).absolute().visible(false),
            writing: RefCell::default(),
        };
        app.root().add(&writer.line).add(&writer.text);
        writer
    }

    pub fn apply_palette(&self, palette: Palette) {
        let paper = palette.raised.mix(palette.text, 0.1);
        self.line
            .focused_colors(palette.bright.color(), paper.color())
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.color());
        self.text
            .focused_colors(palette.bright.color(), paper.color())
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.color());
    }

    fn is_on_text(&self) -> bool {
        self.writing.borrow().as_ref().is_some_and(|writing| writing.detail == Detail::Notes)
    }

    fn typed(&self) -> String {
        if self.is_on_text() { self.text.text() } else { self.line.value() }
    }
}

fn hint_of(detail: &Detail) -> String {
    let field =
        detail.field().and_then(|name| schema::kind("entry")?.fields.iter().find(|field| field.name == name));
    match detail {
        Detail::Notes => "Enter starts a new line, Esc saves".to_owned(),
        Detail::NewSubtask => "Enter adds it and starts the next one, Esc ends".to_owned(),
        Detail::Title | Detail::Subtask(_) => "Enter saves, Esc leaves it as it was".to_owned(),
        Detail::Time => "9:30, 3pm or 15:00-16:30. Empty takes it away. Enter saves, Esc cancels".to_owned(),
        _ => {
            let help = field.map(|field| form::help("entry", field)).unwrap_or_default();
            format!("{help}. Empty takes it away. Enter saves, Esc cancels")
        }
    }
}

impl Ui {
    pub(super) fn listen_to_writer(&self) {
        let writer = &self.0.writer;
        let ui = self.clone();
        writer.line.on_key(move |cx, key| {
            match () {
                () if key.matches("escape") || key.matches("ctrl+c") => ui.close_writer(),
                () if key.matches("return") => ui.enter_line(),
                () if key.matches("tab") || key.matches("shift+tab") => {
                    ui.finish_writing();
                }
                () => return,
            }
            cx.stop_propagation();
            cx.prevent_default();
        });
        let ui = self.clone();
        writer.text.on_key(move |cx, key| {
            let ends = ["escape", "ctrl+c", "tab", "shift+tab"].into_iter().any(|end| key.matches(end));
            if ends {
                ui.finish_writing();
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        writer.line.on_focus(move |_, has_focus| ui.save_when_left(has_focus));
        let ui = self.clone();
        writer.text.on_focus(move |_, has_focus| ui.save_when_left(has_focus));
        let ui = self.clone();
        writer.text.on_change(move |_, _| ui.place_writer());
    }

    fn save_when_left(&self, has_focus: bool) {
        let Writer { line, text, .. } = &self.0.writer;
        if !has_focus && !line.is_focused() && !text.is_focused() {
            self.finish_writing();
        }
    }

    pub(super) fn width_of(&self, text: &str) -> i32 {
        let app = &self.0.app;
        let measured = app.session().context().text_width(text, app.width_method());
        measured.map_or_else(|_| text.chars().count() as i32, |width| width as i32)
    }

    pub(super) fn write(&self, detail: Detail) {
        let Some(task) = self.0.screen.with(|screen| screen.shown_task().map(str::to_owned)) else {
            return;
        };
        let about = if let Detail::Subtask(subtask) = &detail { subtask.clone() } else { task.clone() };
        let Some(entry) = self.0.screen.with(|screen| screen.entry(&about).cloned()) else { return };
        let before = match &detail {
            Detail::Title | Detail::Subtask(_) => entry.text.clone(),
            Detail::Time => entry.ends_at().map_or_else(
                || entry.time.clone().unwrap_or_default(),
                |end| format!("{}-{end}", entry.time.as_deref().unwrap_or_default()),
            ),
            Detail::Length => entry.minutes.map(life_core::text::short_length).unwrap_or_default(),
            Detail::Repeat => entry.repeat.as_ref().map(ToString::to_string).unwrap_or_default(),
            Detail::Remind => entry.remind.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "),
            Detail::Notes => entry.details.clone().unwrap_or_default(),
            _ => String::new(),
        };
        self.forget_half_a_command();
        let writer = &self.0.writer;
        *writer.writing.borrow_mut() =
            Some(Writing { task, title: entry.text, detail: detail.clone(), before: before.clone() });
        *self.0.typing.borrow_mut() = Typing::Writing;
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.writing_hint = Some(Message { text: hint_of(&detail), is_problem: false });
            screen.select(RowId::Detail(detail.clone()));
            screen.tasks.is_held = true;
            screen.writing = Some((detail.clone(), 1));
        });
        if detail == Detail::Notes {
            writer.line.visible(false);
            writer.text.set_text(&before);
            writer.text.perform(EditorAction::BufferEnd).visible(true).focus();
        } else {
            writer.text.visible(false);
            writer.line.placeholder(if detail == Detail::NewSubtask { "A small step" } else { "" });
            writer.line.set_value(&before);
            writer.line.visible(true).focus();
        }
        self.place_writer();
    }

    pub(super) fn is_a_line_of_details_changed(&self) -> bool {
        let writer = &self.0.writer;
        let is_changed = |writing: &Writing| {
            writing.detail != Detail::Notes && writer.typed().trim() != writing.before.trim()
        };
        writer.writing.borrow().as_ref().is_some_and(is_changed)
    }

    pub(super) fn close_writer(&self) {
        if self.0.writer.writing.take().is_none() {
            return;
        }
        *self.0.typing.borrow_mut() = Typing::Nothing;
        self.0.app.blur();
        self.0.writer.line.visible(false);
        self.0.writer.text.visible(false);
        self.0.screen.update(|screen| {
            screen.writing = None;
            screen.writing_hint = None;
            screen.tasks.is_held = false;
            screen.tasks.arrange(&screen.data);
            if screen.is_on_calendar() {
                screen.learn_calendar();
            }
            screen.choose_a_detail();
        });
    }

    fn enter_line(&self) {
        let writing = self.0.writer.writing.borrow().clone();
        let Some(writing) = writing else { return };
        let is_empty = self.0.writer.typed().trim().is_empty();
        if self.finish_writing() && writing.detail == Detail::NewSubtask && !is_empty {
            self.write(Detail::NewSubtask);
        }
    }

    pub(super) fn finish_writing(&self) -> bool {
        let writing = self.0.writer.writing.borrow().clone();
        let Some(writing) = writing else { return true };
        let typed = self.0.writer.typed();
        let changes = match self.changes_written(&writing, &typed) {
            Ok(changes) => changes,
            Err(problem) => return self.keep_writing(problem),
        };
        if !changes.is_empty()
            && let Err(problem) = self.try_commit(changes)
        {
            return self.keep_writing(problem);
        }
        self.close_writer();
        true
    }

    fn keep_writing(&self, problem: String) -> bool {
        let hint = Message { text: problem, is_problem: true };
        self.0.screen.update(|screen| screen.writing_hint = Some(hint));
        false
    }

    fn changes_written(&self, writing: &Writing, typed: &str) -> Result<Vec<Change>, String> {
        let Writing { task, title, detail, before } = writing;
        let text = typed.trim();
        let about = if let Detail::Subtask(subtask) = detail { subtask } else { task };
        let set = |fields: Fields| vec![Change::set("entry", about, fields)];
        let is_gone = self.0.store.borrow().record("entry", about).is_none();
        if *detail == Detail::Notes {
            let mine = typed.trim_end();
            if mine == before.trim_end() {
                return Ok(Vec::new());
            }
            if is_gone {
                let kept = fields! { "type": "task", "text": title, "state": "open", "details": mine };
                self.say("This task was removed on another device. Your text is kept in a new one");
                return Ok(vec![Change::create("entry", kept)]);
            }
            let now = self.entry_now(about).and_then(|entry| entry.details).unwrap_or_default();
            let all = merged(before, mine, &now);
            let details = if all.trim().is_empty() { Value::Null } else { Value::from(all) };
            return Ok(set(fields! { "details": details }));
        }
        if text == before.trim() || is_gone {
            return Ok(Vec::new());
        }
        let nothing = Value::Null;
        Ok(match detail {
            Detail::NewSubtask => {
                let screen = &self.0.screen;
                let capture = screen
                    .with(|screen| parse_subtask(text, task, screen.data.today.day, &screen.data.known));
                capture.map(|capture| capture.changes).unwrap_or_default()
            }
            Detail::Title | Detail::Subtask(_) if text.is_empty() => Vec::new(),
            Detail::Title | Detail::Subtask(_) => set(fields! { "text": text }),
            Detail::Time if text.is_empty() => set(fields! { "time": nothing }),
            Detail::Time => {
                let read = time_and_length(text).ok_or("That is not a time. Try 9:30, 3pm or 15:00-16:30")?;
                let (time, minutes) = read;
                let mut fields = fields! { "time": time };
                if let Some(minutes) = minutes {
                    fields.extend(fields! { "minutes": minutes });
                }
                set(fields)
            }
            _ => {
                let name = detail.field().unwrap_or_default();
                let field =
                    schema::kind("entry").and_then(|kind| kind.fields.iter().find(|one| one.name == name));
                let Some(field) = field else { return Ok(Vec::new()) };
                let value = self.0.screen.with(|screen| form::value_of(field, text, &form_context(screen)));
                if !value.is_null() && !schema::accepts(field.field_type, &value) {
                    return Err(format!("That is not clear. {}", form::help("entry", field)));
                }
                let mut fields = Fields::new();
                if let Some(repeat) = value.as_str().filter(|_| name == "repeat").and_then(Repeat::parse) {
                    let has_day = self.entry_now(about).is_some_and(|entry| entry.day.is_some());
                    if !has_day {
                        fields.extend(fields! { "day": repeat.first_on_or_after(self.today()) });
                    }
                }
                fields.insert(name.to_owned(), value);
                self.for_a_series(set(fields), false)
            }
        })
    }

    pub(super) fn place_writer(&self) {
        let detail = self.0.writer.writing.borrow().as_ref().map(|writing| writing.detail.clone());
        let Some(detail) = detail else { return };
        let (width, height) = self.0.app.size();
        let across = self.0.chat.place((i32::from(width), i32::from(height)));
        let (_, _, body) = Screen::inside(Area::new(0, 0, across, i32::from(height)));
        let measure = |text: &str| self.width_of(text);
        let area = self.0.screen.update(|screen| {
            let (details, is_beside) = if screen.is_on_calendar() {
                let parts = parts_of(screen, body);
                (parts.details, parts.days.is_some())
            } else {
                let columns = columns(body, screen.tasks.column, screen.tasks.view());
                let below = |area: Area| Area::new(area.x, area.y + HEADER, area.width, area.height - HEADER);
                let is_beside = columns.tasks.is_some();
                (columns.details.map(|area| if is_beside { below(area) } else { area }), is_beside)
            };
            let area = details_area(details?, is_beside);
            let rows = if detail == Detail::Notes {
                let text = self.0.writer.text.text();
                wrap(&text, area.width - 1, &measure).len() as i32
                    + i32::from(text.ends_with('\n') || text.is_empty())
            } else {
                1
            };
            screen.writing = Some((detail.clone(), rows));
            let entry = screen.shown_task().and_then(|task| screen.entry(task))?;
            let placed: Placed = placed_details(screen, area, entry, &measure);
            placed.place_of(&detail).map(|own| {
                let bottom = own.bottom().min(area.bottom());
                let top = own.y.min(area.bottom() - 1).max(area.y);
                Area::new(own.x, top, own.width, (bottom - top).max(1))
            })
        });
        let area = area.unwrap_or_else(|| Area::new(body.x, body.y, body.width, body.height.min(8)));
        let (x, y) = (area.x.max(0) as u32, area.y.max(0) as u32);
        let (width, height) = (area.width.max(1) as u32, area.height.max(1) as u32);
        let Writer { line, text, .. } = &self.0.writer;
        if detail == Detail::Notes {
            text.width(width).height(height).position(Edge::Left, x).position(Edge::Top, y);
        } else {
            line.width(width).height(1).position(Edge::Left, x).position(Edge::Top, y);
        }
    }
}
