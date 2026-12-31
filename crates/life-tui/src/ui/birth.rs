use super::{Typing, Ui};
use crate::birth::{Birth, Born, CHANGES_IN, LONG, Look, OnBirth, title_of_the_tied};
use crate::canvas::Area;
use crate::keys::{Act, on_us_layout};
use crate::page::Page;
use crate::pages::goals::birth::{Parts, placeholder};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Palette;
use life_core::Change;
use life_core::big_goal::{DAY_OFFERS, Draft, Question, text_of_offer};
use life_core::today::Entry;
use life_core::views::GoalsView;
use opentui::prelude::*;
use std::cell::Cell;

const NEEDS_A_NAME: &str = "A name with a letter or a digit is enough";

pub(super) struct Midwife {
    pub(super) line: Input,
    movement: Cell<u64>,
}

impl Midwife {
    pub fn new(app: &App) -> Self {
        let line = Input::new(app).scroll_margin(0.0).absolute().visible(false);
        app.root().add(&line);
        Self { line, movement: Cell::new(0) }
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.line
            .colors(palette.bright.color(), palette.selection.color())
            .focused_colors(palette.bright.color(), palette.selection.color())
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.legible_on(palette.selection, 4.5).color());
    }
}

impl Ui {
    pub(super) fn listen_to_the_birth(&self) {
        let line = &self.0.midwife.line;
        let ui = self.clone();
        line.on_key(move |cx, key| {
            if ui.steer_the_birth(key) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        line.on_change(move |_, text| ui.hear_an_answer(text));
        let ui = self.clone();
        line.on_submit(move |_, _| ui.go_on_with_the_birth());
    }

    fn in_the_birth<Said>(&self, ask: impl FnOnce(&Birth) -> Said) -> Option<Said> {
        self.0.screen.with(|screen| screen.birth.as_ref().map(ask))
    }

    fn change_the_birth(&self, change: impl FnOnce(&mut Birth)) {
        self.0.screen.update(|screen| {
            let Screen { birth, data, .. } = screen;
            if let Some(birth) = birth {
                change(birth);
                birth.read(data);
            }
        });
    }

    pub(super) fn is_creating(&self) -> bool {
        *self.0.typing.borrow() == Typing::BigGoal
    }

    fn kept_draft(&self) -> Draft {
        self.0.screen.with(|screen| {
            let mut draft = Draft::kept_in(screen.tasks.views.folder());
            draft.tied = title_of_the_tied(&draft, &screen.data).and(draft.tied.take());
            draft
        })
    }

    pub(super) fn begin_a_big_goal(&self, tied: Option<String>) {
        let mut draft = self.kept_draft();
        draft.tied = tied.or(draft.tied);
        self.open_the_birth(draft);
    }

    pub(super) fn go_on_with_the_name(&self, name: &str) {
        let mut draft = self.kept_draft();
        draft.answer(Question::What, name);
        draft.go_to(Question::What);
        self.open_the_birth(draft);
        self.go_on_with_the_birth();
    }

    fn open_the_birth(&self, draft: Draft) {
        self.forget_half_a_command();
        *self.0.typing.borrow_mut() = Typing::BigGoal;
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.birth = Some(Birth::new(draft, &screen.data));
        });
        self.ask_the_question();
    }

    fn ask_the_question(&self) {
        let today = self.today();
        let Some((text, placeholder)) = self.in_the_birth(|birth| {
            (birth.draft.answer_to(birth.draft.at).to_owned(), placeholder(birth, today))
        }) else {
            return;
        };
        let is_about_the_day = self.in_the_birth(|birth| birth.draft.at) == Some(Question::ByWhen);
        let is_chosen = |choice: &usize| !text.is_empty() && text_of_offer(*choice, today) == text;
        let choice = (0..DAY_OFFERS.len()).find(is_chosen).filter(|_| is_about_the_day);
        self.change_the_birth(|birth| {
            birth.choice = choice;
            birth.problem = None;
        });
        let line = &self.0.midwife.line;
        line.placeholder(placeholder);
        line.set_value(if choice.is_some() { "" } else { &text });
        line.perform(EditorAction::BufferEnd);
        line.visible(true).focus();
        self.place_the_birth();
        self.let_the_picture_follow();
    }

    pub(super) fn place_the_birth(&self) {
        let Some(question) = self.in_the_birth(|birth| birth.draft.at) else { return };
        let height = i32::from(self.0.app.size().1);
        let (_, _, body) = Screen::inside(Area::new(0, 0, self.0.across.get(), height));
        let field = Parts::of(body).field(question);
        self.0
            .midwife
            .line
            .width((field.width - 2).max(1) as u32)
            .height(1)
            .position(Edge::Left, (field.x + 1).max(0) as u32)
            .position(Edge::Top, field.y.max(0) as u32);
    }

    fn hear_an_answer(&self, text: &str) {
        if !self.is_creating() {
            return;
        }
        self.change_the_birth(|birth| {
            if text.is_empty() && birth.choice.is_some() {
                return;
            }
            birth.choice = None;
            birth.problem = None;
            birth.draft.answer(birth.draft.at, text);
        });
        self.let_the_picture_follow();
    }

    fn let_the_picture_follow(&self) {
        let number = self.0.midwife.movement.get() + 1;
        self.0.midwife.movement.set(number);
        let Some((from, to)) = self.in_the_birth(|birth| (birth.look, birth.look_wanted())) else { return };
        if from == to {
            return;
        }
        let show = move |screen: &mut Screen, look: Look| {
            if let Some(birth) = screen.birth.as_mut().filter(|birth| birth.born.is_none()) {
                birth.look = look;
            }
        };
        if self.moves_calmly() {
            self.0.screen.update(|screen| show(screen, to));
            return;
        }
        let ui = self.clone();
        self.animate_until(CHANGES_IN, move |screen, time| {
            let is_the_last = ui.0.midwife.movement.get() == number;
            if is_the_last {
                let share = 1.0 - (1.0 - time / CHANGES_IN).powi(3);
                show(screen, if time >= CHANGES_IN { to } else { from.toward(to, share) });
            }
            is_the_last
        });
    }

    fn steer_the_birth(&self, key: &KeyEvent) -> bool {
        let Some((question, is_empty)) = self.in_the_birth(|birth| {
            let is_empty = birth.choice.is_some() || birth.draft.answer_to(birth.draft.at).is_empty();
            (birth.draft.at, is_empty)
        }) else {
            return false;
        };
        match () {
            () if key.matches("escape") || on_us_layout(key).matches("ctrl+c") => self.leave_the_birth(),
            () if on_us_layout(key).matches("ctrl+s") => self.save_the_birth(),
            () if key.matches("shift+tab") => self.go_back_in_the_birth(),
            () if key.matches("tab") && question == Question::FirstStep => {}
            () if key.matches("tab") => self.go_on_with_the_birth(),
            () if key.matches("down") && question == Question::What => self.pick_a_sign_at_birth(),
            () if question == Question::ByWhen && is_empty && key.matches("right") => self.choose_years(1),
            () if question == Question::ByWhen && is_empty && key.matches("left") => self.choose_years(-1),
            () => return false,
        }
        true
    }

    fn choose_years(&self, by: isize) {
        let now = self.in_the_birth(|birth| birth.choice).flatten();
        let last = DAY_OFFERS.len() - 1;
        let next = match (now, by) {
            (None, 1..) => 0,
            (None, _) => last,
            (Some(at), _) => at.saturating_add_signed(by).min(last),
        };
        self.choose_the_years(next);
    }

    fn choose_the_years(&self, choice: usize) {
        let text = text_of_offer(choice, self.today());
        self.change_the_birth(|birth| {
            birth.choice = Some(choice);
            birth.problem = None;
            birth.draft.answer(Question::ByWhen, &text);
        });
        self.0.midwife.line.set_value("");
        self.let_the_picture_follow();
    }

    fn refuse_in_the_birth(&self, question: Question, problem: String) {
        if self.in_the_birth(|birth| birth.draft.at) != Some(question) {
            self.change_the_birth(|birth| birth.draft.go_to(question));
            self.ask_the_question();
        }
        self.change_the_birth(|birth| birth.problem = Some(problem));
    }

    fn lacks_a_name(&self) -> bool {
        let lacks = self.in_the_birth(|birth| !birth.draft.has_a_name()).unwrap_or_default();
        if lacks {
            self.refuse_in_the_birth(Question::What, NEEDS_A_NAME.to_owned());
        }
        lacks
    }

    fn has_an_unclear_day(&self) -> bool {
        let today = self.today();
        let problem = self.in_the_birth(|birth| birth.draft.unclear_day(today)).flatten();
        let is_unclear = problem.is_some();
        problem.into_iter().for_each(|problem| self.refuse_in_the_birth(Question::ByWhen, problem));
        is_unclear
    }

    fn has_an_unclear_step(&self) -> bool {
        let problem = self.0.screen.with(|screen| {
            screen.birth.as_ref()?.draft.unclear_step(&screen.data.known, screen.data.today.day)
        });
        let is_unclear = problem.is_some();
        problem.into_iter().for_each(|problem| self.refuse_in_the_birth(Question::FirstStep, problem));
        is_unclear
    }

    fn go_on_with_the_birth(&self) {
        let Some(question) = self.in_the_birth(|birth| birth.draft.at) else { return };
        if self.lacks_a_name() || (question == Question::ByWhen && self.has_an_unclear_day()) {
            return;
        }
        let today = self.today();
        let mut has_more = false;
        self.change_the_birth(|birth| has_more = birth.draft.goes_on(&Question::ALL, today));
        if has_more {
            self.keep_the_draft();
            self.ask_the_question();
        } else {
            self.save_the_birth();
        }
    }

    fn go_back_in_the_birth(&self) {
        if let Some(before) = self.in_the_birth(|birth| birth.draft.at.before(&Question::ALL)).flatten() {
            self.turn_to_the_question(before);
        }
    }

    fn turn_to_the_question(&self, question: Question) {
        if self.lacks_a_name() {
            return;
        }
        self.change_the_birth(|birth| birth.draft.go_to(question));
        self.keep_the_draft();
        self.ask_the_question();
    }

    pub(super) fn keep_the_draft(&self) {
        if !self.is_creating() {
            return;
        }
        let kept = self.0.screen.with(|screen| {
            screen.birth.as_ref().map(|birth| birth.draft.keep_in(screen.tasks.views.folder()))
        });
        if let Some(Err(error)) = kept {
            self.complain(&format!("Could not keep your words: {error}"));
        }
        self.0.screen.update(Screen::learn_the_kept_draft);
    }

    fn forget_the_draft(&self) {
        let forgotten = self.0.screen.with(|screen| Draft::forget_in(screen.tasks.views.folder()));
        if let Err(error) = forgotten {
            self.complain(&format!("Your words could not be cleared: {error}"));
        }
        self.0.screen.update(Screen::learn_the_kept_draft);
    }

    pub(super) fn clear_the_draft(&self) {
        let (draft, cleared) =
            (self.kept_draft(), self.0.screen.update(|screen| screen.mountains.cleared.take()));
        if let Some(name) = draft.name() {
            self.forget_the_draft();
            self.say(&format!("Cleared {name}. X brings it back"));
            self.0.screen.update(|screen| screen.mountains.cleared = Some(draft));
        } else if let Some(cleared) = cleared {
            self.begin_a_big_goal_again(cleared);
        }
    }

    fn begin_a_big_goal_again(&self, draft: Draft) {
        self.open_the_birth(draft);
        self.leave_the_birth();
    }

    pub(super) fn leave_the_birth(&self) {
        self.keep_the_draft();
        let has_words = self.in_the_birth(|birth| birth.draft.has_a_name()).unwrap_or_default();
        self.0.screen.update(|screen| screen.birth = None);
        self.stop_listening_to_the_birth();
        if has_words {
            self.say("Your words are kept. O on Goals goes on with them");
        }
    }

    fn stop_listening_to_the_birth(&self) {
        *self.0.typing.borrow_mut() = Typing::Nothing;
        self.0.midwife.line.visible(false);
        self.0.app.blur();
    }

    fn save_the_birth(&self) {
        if self.lacks_a_name() || self.has_an_unclear_day() || self.has_an_unclear_step() {
            return;
        }
        let changes = self.0.screen.with(|screen| screen.birth.as_ref()?.draft.changes(&screen.data));
        let Some(changes) = changes else { return };
        let own = match changes.first() {
            Some(Change::Set { reference: Some(own), .. }) => own.clone(),
            _ => return,
        };
        let saved = match self.try_commit(changes) {
            Ok(saved) => saved,
            Err(problem) => return self.change_the_birth(|birth| birth.problem = Some(problem)),
        };
        self.forget_the_draft();
        self.stop_listening_to_the_birth();
        self.show_the_birth(own, &saved);
    }

    fn show_the_birth(&self, reference: String, saved: &[String]) {
        let from = self.standing();
        let passed = if self.moves_calmly() { LONG } else { 0.0 };
        self.go(Page::Goals);
        self.show_goals_view(GoalsView::Mountains);
        self.select(Some(RowId::BigGoal(reference.clone())));
        self.remember_where_from(from);
        self.0.screen.update(|screen| {
            let Screen { birth, data, .. } = screen;
            if let (Some(birth), Some(goal)) = (birth, data.big_goals.get(&reference)) {
                let is_its_step = |task: &&Entry| {
                    saved.contains(&task.reference) && data.big_goals.leads.of_task(task) == Some(&*reference)
                };
                birth.tell_what_was_saved(goal, data.tasks.open.iter().find(is_its_step));
                birth.born = Some(Born { reference, passed });
            }
        });
        if passed < LONG {
            self.animate_until(LONG, |screen, time| {
                let born = screen.birth.as_mut().and_then(|birth| birth.born.as_mut());
                let Some(born) = born.filter(|born| born.passed < LONG) else { return false };
                born.passed = time;
                true
            });
        }
    }

    pub(super) fn is_born(&self) -> bool {
        self.in_the_birth(|birth| birth.born.is_some()).unwrap_or_default()
    }

    pub(super) fn end_the_walk(&self) -> bool {
        let is_moving = self.in_the_birth(Birth::is_moving).unwrap_or_default();
        if is_moving {
            self.0.screen.update(|screen| {
                if let Some(born) = screen.birth.as_mut().and_then(|birth| birth.born.as_mut()) {
                    born.passed = LONG;
                }
            });
        }
        is_moving
    }

    pub(super) fn steer_the_end(&self, key: &KeyEvent) -> bool {
        let is_born = self.is_born();
        if is_born {
            match () {
                () if ["return", "escape", "ctrl+c"].iter().any(|name| key.matches(*name)) => {
                    self.go_to_the_mountains();
                }
                () if key.matches("u") => self.perform(Act::Undo),
                () if key.matches("o") => self.perform(Act::AddList),
                () if key.matches("shift+a") => self.perform(Act::AddSubtask),
                () => {}
            }
        }
        is_born
    }

    pub(super) fn leave_the_end(&self) -> Option<String> {
        if !self.is_born() {
            return None;
        }
        let birth = self.0.screen.update(|screen| screen.birth.take())?;
        birth.born.map(|born| born.reference)
    }

    pub(super) fn go_to_the_mountains(&self) -> bool {
        let goal = self.leave_the_end();
        goal.inspect(|goal| self.welcome_big_goal(goal)).is_some()
    }

    pub(super) fn point_at_the_birth(&self, event: &MouseEvent) {
        if event.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }
        let hit = self.0.screen.with(|screen| screen.hit(i32::from(event.x), i32::from(event.y)));
        match hit {
            Some(Hit::OnBirth(what)) => self.do_at_the_birth(what),
            Some(Hit::Key(Act::Close)) => self.leave_the_birth(),
            Some(Hit::Page(page)) => {
                self.leave_the_birth();
                self.go(page);
            }
            Some(Hit::GoalsView(view)) => {
                self.leave_the_birth();
                self.show_goals_view(view);
            }
            _ => {}
        }
        if self.is_creating() && !self.is_picking_a_sign() {
            let line = self.0.midwife.line.clone();
            self.0.app.defer(move |_| {
                line.focus();
            });
        }
    }

    pub(super) fn do_at_the_birth(&self, what: OnBirth) {
        match what {
            OnBirth::GoOn => self.go_on_with_the_birth(),
            OnBirth::Back => self.go_back_in_the_birth(),
            OnBirth::SaveNow => self.save_the_birth(),
            OnBirth::Later => self.leave_the_birth(),
            OnBirth::Question(question) => self.turn_to_the_question(question),
            OnBirth::Choice(choice) => self.choose_the_years(choice),
            OnBirth::Signs => self.pick_a_sign_at_birth(),
            OnBirth::ToTheMountains => {
                self.go_to_the_mountains();
            }
        }
    }

    pub(super) fn take_the_sign_at_birth(&self, sign: Option<&str>) {
        self.change_the_birth(|birth| birth.draft.sign = sign.map(str::to_owned));
        self.ask_the_question();
    }

    pub(super) fn go_back_to_the_name(&self) {
        self.ask_the_question();
    }

    pub(super) fn hide_the_line_of_the_birth(&self) {
        self.0.midwife.line.visible(false);
    }
}
