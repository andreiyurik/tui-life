use super::{Typing, Ui};
use crate::choices::{Choice, ChoiceList, Maker, Pick};
use crate::keys::on_us_layout;
use crate::theme::Palette;
use opentui::prelude::*;
use std::cell::RefCell;

const LEAST_WIDTH: i32 = 38;
const MOST_WIDTH: i32 = 64;
const MOST_WIDTH_OF_A_SEARCH: i32 = 84;
const PADDING: i32 = 2;
const ROWS_AROUND: i32 = 7;
const MOST_ROWS: i32 = 14;
const ROOM_BESIDE_LABELS: i32 = 14;
const HINT: &str = "Enter picks, Esc cancels";

pub(super) struct Chooser {
    panel: View,
    title: Text,
    pub(super) input: Input,
    list: Custom<ChoiceList>,
    hint: Text,
    targets: RefCell<Vec<String>>,
}

impl Chooser {
    pub fn new(app: &App, palette: Palette) -> Self {
        let chooser = Self {
            panel: View::new(app).absolute().padding_x(PADDING as u32).padding_y(1).visible(false),
            title: Text::new(app, "").bold().truncate(true),
            input: Input::new(app).scroll_margin(0.0).grow(1.0).placeholder("Type to find"),
            list: Custom::new(app, ChoiceList::new(palette)).shrink(0.0),
            hint: Text::new(app, HINT).truncate(true),
            targets: RefCell::default(),
        };
        let line = View::new(app).row().height(1).child(&Text::new(app, " ")).child(&chooser.input);
        chooser.panel.add(&chooser.title).add(&line).add(&Text::new(app, " "));
        chooser.panel.add(&chooser.list).add(&Text::new(app, " ")).add(&chooser.hint);
        app.root().add(&chooser.panel);
        chooser
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.panel.bg(palette.raised.mix(palette.text, 0.06).color());
        self.title.fg(palette.accent.color());
        self.input
            .focused_colors(palette.bright.color(), Color::TRANSPARENT)
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.color());
        self.hint.fg(palette.muted.color());
        self.list.update(|list| list.palette = palette);
    }

    pub fn asks_for(&self, what: &str) {
        self.input.placeholder(what);
    }

    pub fn search_with(&self, search: Maker, says_when_empty: &'static str) {
        self.list.update(|list| list.search_with(search, says_when_empty));
    }

    pub fn is_searching(&self) -> bool {
        self.list.with(ChoiceList::is_searching)
    }

    pub fn typed(&self) -> String {
        self.input.value()
    }

    pub fn picked(&self) -> Option<Pick> {
        self.list.with(ChoiceList::picked)
    }

    fn rows(&self) -> i32 {
        self.list.with(|list| list.len().max(1) as i32)
    }
}

impl Ui {
    pub(super) fn listen_to_chooser(&self) {
        let chooser = &self.0.chooser;
        let ui = self.clone();
        chooser.input.on_key(move |cx, key| {
            if ui.steer_choice(key) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        chooser.input.on_change(move |_, text| ui.narrow_choices(text));
        let ui = self.clone();
        chooser.list.on_mouse(move |cx, event| {
            ui.feel(event);
            let list = &ui.0.chooser.list;
            match event.kind {
                MouseEventKind::ScrollUp => list.update(|list| list.step(-1)),
                MouseEventKind::ScrollDown => list.update(|list| list.step(1)),
                MouseEventKind::Down(MouseButton::Left) => {
                    ui.close_finder();
                    let rect = list.rect();
                    let row = (f64::from(event.y) - rect.screen_y).max(0.0) as usize;
                    let pick = list.update(|list| list.point_at(row, rect.height as usize));
                    ui.finish_choice(pick);
                    cx.prevent_default();
                }
                _ => return,
            }
            cx.stop_propagation();
        });
    }

    fn narrow_choices(&self, text: &str) {
        self.0.chooser.list.update(|list| {
            list.narrow(text);
            if !text.trim().is_empty() {
                list.offer_new(text);
            }
        });
        self.place_chooser();
    }

    pub(super) fn type_in_chooser(&self, text: &str) {
        self.0.chooser.input.set_value(text);
        self.narrow_choices(text);
    }

    pub(super) fn choose(
        &self,
        title: &str,
        targets: Vec<String>,
        choices: Vec<Choice>,
        maker: Option<Maker>,
    ) {
        self.0.filter_step.take();
        self.forget_half_a_command();
        let chooser = &self.0.chooser;
        chooser.title.set_text(title);
        let hint = if maker.is_some() { "Enter picks, or type a new name" } else { HINT };
        chooser.hint.set_text(hint);
        *chooser.targets.borrow_mut() = targets;
        chooser.input.set_value("");
        chooser.input.placeholder("Type to find");
        chooser.list.update(|list| list.offer(choices, maker));
        *self.0.typing.borrow_mut() = Typing::Choosing;
        chooser.panel.visible(true);
        chooser.input.focus();
        self.place_chooser();
    }

    fn open_again(&self, targets: Vec<String>) {
        let chooser = &self.0.chooser;
        *chooser.targets.borrow_mut() = targets;
        *self.0.typing.borrow_mut() = Typing::Choosing;
        chooser.panel.visible(true);
        chooser.input.focus();
    }

    pub(super) fn choose_what_to_turn(&self, title: &str, choices: Vec<Choice>, stand_on: Option<&Pick>) {
        self.choose(title, Vec::new(), choices, None);
        let chooser = &self.0.chooser;
        chooser.hint.set_text("Enter turns it on or off, Esc closes");
        chooser.list.update(|list| match stand_on {
            Some(pick) => list.stand_on(pick),
            None => list.stand_first(),
        });
        self.place_chooser();
    }

    pub(super) fn make_in_chooser(&self, maker: Maker) {
        self.0.chooser.list.update(|list| list.make_with(maker));
    }

    pub(super) fn aim_the_chooser_at(&self, target: &str) {
        *self.0.chooser.targets.borrow_mut() = vec![target.to_owned()];
    }

    pub(super) fn hint_in_chooser(&self, hint: &str) {
        self.0.chooser.hint.set_text(hint);
        self.place_chooser();
    }

    pub(super) fn say_when_nothing_fits(&self, says: &'static str) {
        self.0.chooser.list.update(|list| list.say_when_empty(says));
    }

    pub(super) fn stand_first_in_chooser(&self) {
        self.0.chooser.list.update(ChoiceList::stand_first);
    }

    pub(super) fn stand_in_chooser(&self, pick: &Pick) {
        self.0.chooser.list.update(|list| list.stand_on(pick));
    }

    pub fn offered(&self) -> Vec<String> {
        let labels = |list: &ChoiceList| list.labels().into_iter().map(str::to_owned).collect();
        if self.is_choosing() { self.0.chooser.list.with(labels) } else { Vec::new() }
    }

    pub fn offered_now(&self) -> Option<String> {
        self.0.chooser.list.with(ChoiceList::label).filter(|_| self.is_choosing())
    }

    pub(super) fn place_chooser(&self) {
        let chooser = &self.0.chooser;
        let (width, height) = (i32::from(self.0.app.size().0), i32::from(self.0.app.size().1));
        let measure = |text: &str| self.width_of(text);
        let widest = chooser.list.with(|list| list.widest(measure)).max(measure(&chooser.title.text()));
        let most = if chooser.is_searching() { MOST_WIDTH_OF_A_SEARCH } else { MOST_WIDTH };
        let told = measure(&chooser.hint.text()) + 2 * PADDING;
        let own = (widest + ROOM_BESIDE_LABELS).max(told).clamp(LEAST_WIDTH, most);
        let own = own.min(width - 2).max(1);
        let rows = chooser.rows().min(MOST_ROWS).min(height - ROWS_AROUND - 1).max(1);
        let tall = rows + ROWS_AROUND;
        chooser.list.height(rows as u32);
        chooser
            .panel
            .width(own as u32)
            .height(tall as u32)
            .position(Edge::Left, ((width - own) / 2).max(0) as u32)
            .position(Edge::Top, ((height - tall) / 3).max(0) as u32);
    }

    pub(super) fn focus_chooser(&self) {
        self.0.chooser.input.focus();
    }

    pub(super) fn is_choosing(&self) -> bool {
        *self.0.typing.borrow() == Typing::Choosing
    }

    pub(super) fn keep_the_chooser_open(&self) -> bool {
        let has_typed = !self.0.chooser.typed().trim().is_empty();
        if has_typed {
            self.hint_in_chooser("Enter picks, Esc closes");
        }
        has_typed
    }

    pub(super) fn close_chooser(&self) {
        if self.is_choosing() {
            *self.0.typing.borrow_mut() = Typing::Nothing;
            self.0.app.blur();
            self.0.chooser.panel.visible(false);
        }
    }

    fn steer_choice(&self, key: &KeyEvent) -> bool {
        let list = &self.0.chooser.list;
        let is_empty = self.0.chooser.input.value().is_empty();
        let numbered = match key.code {
            KeyCode::Char(digit) if is_empty && key.modifiers.is_empty() => {
                list.with(|list| list.numbered(digit))
            }
            _ => None,
        };
        match () {
            () if key.matches("escape") || key.matches("ctrl+c") => {
                self.close_chooser();
                self.step_back_in_draft();
            }
            () if on_us_layout(key).matches("ctrl+k") => self.open_finder(),
            () if numbered.is_some() => self.finish_choice(numbered),
            () if key.matches("return") => self.finish_choice(list.with(ChoiceList::picked)),
            () if key.matches("tab") && self.go_into_place() => {}
            () if key.matches("down") || key.matches("ctrl+n") || key.matches("tab") => {
                list.update(|list| list.step(1));
            }
            () if key.matches("up") || key.matches("ctrl+p") || key.matches("shift+tab") => {
                list.update(|list| list.step(-1));
            }
            () => return false,
        }
        true
    }

    fn finish_choice(&self, pick: Option<Pick>) {
        let Some(pick) = pick else { return };
        self.close_chooser();
        let targets = self.0.chooser.targets.take();
        self.0.is_unsaved.set(false);
        self.follow_pick(pick, &targets);
        let has_typed = !self.0.chooser.typed().trim().is_empty();
        if self.0.is_unsaved.take() && has_typed && *self.0.typing.borrow() == Typing::Nothing {
            self.open_again(targets);
        }
    }
}
