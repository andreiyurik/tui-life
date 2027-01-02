mod again;
mod answer;
mod line;
mod own;
mod who;

use super::Ui;
use crate::ask::{Form, Press, Tone, form_in};
use crate::card::Pressed;
use crate::key_row::{BETWEEN, How, button, key, told};
use crate::keys::{Asking, key_of_the_window};
use crate::orders::{self, Order};
use crate::page::Page;
use answer::Answered;
use jiff::civil::Date;
use life_agent::agent::Agent;
use life_core::find::What;
use life_core::text::shortened;
use life_tools::person::{Answer, View};
use opentui::input::KeyEventKind;
use opentui::prelude::*;
use std::rc::Rc;

const LETTERS_OF_AN_ORDER: usize = 40;
const WINDOW_IS_CLOSED: &str =
    "The person closed the window and does something else. Tell it in your answer.";
const SOMETHING_IS_WRITTEN: &str = "The person is writing something else there. Tell it in your answer.";
const TIPS: [&str; 3] =
    ["What first, with one free hour?", "How did my last week go?", "What can wait until next week?"];
const TIPS_ON_TASKS: [&str; 3] =
    ["What can wait until next week?", "Which tasks have stood still?", "What first, with one free hour?"];
const TIPS_ON_TIME: [&str; 3] =
    ["When am I free tomorrow?", "What did I do yesterday?", "Is next week too full?"];
const TIPS_ON_GOALS: [&str; 3] = [
    "Which goals had no time last week?",
    "What is the next step for my main goal?",
    "Which habits am I losing?",
];
const TIPS_ON_HEALTH: [&str; 3] =
    ["How has my weight changed?", "How did I sleep this week?", "What changed most this month?"];
const TIPS_ON_MONEY: [&str; 3] =
    ["Which budgets are over?", "What did I spend most on?", "Which bills are next?"];
const TIPS_ON_PROJECTS: [&str; 3] =
    ["Which project stands still?", "What is the next step here?", "What did I decide last?"];

fn tips_on(page: Page) -> &'static [&'static str; 3] {
    match page {
        Page::Tasks => &TIPS_ON_TASKS,
        Page::Calendar | Page::Journal => &TIPS_ON_TIME,
        Page::Goals => &TIPS_ON_GOALS,
        Page::Health => &TIPS_ON_HEALTH,
        Page::Money => &TIPS_ON_MONEY,
        Page::Projects => &TIPS_ON_PROJECTS,
        Page::Cockpit | Page::Library | Page::Review => &TIPS,
    }
}

fn what_of(kind: &str, reference: &str) -> Option<What> {
    let reference = reference.to_owned();
    Some(match kind {
        "entry" => What::Entry(reference),
        "goal" => What::Goal(reference),
        "big_goal" => What::BigGoal(reference),
        "habit" => What::Habit(reference),
        "countdown" => What::Countdown(reference),
        "item" => What::Item(reference),
        "account" => What::Account(reference),
        "bill" => What::Bill(reference),
        "budget" => What::Budget(reference),
        "transaction" => What::Transaction(reference),
        _ => return None,
    })
}

impl Ui {
    pub(super) fn listen_to_the_window(&self) {
        let window = &self.0.talk.window;
        window.input.bind("alt+enter", EditorAction::Newline).bind("shift+enter", EditorAction::Newline);
        let ui = self.clone();
        window.input.on_key(move |cx, key| {
            let leaves_the_line = key.matches("shift+tab");
            let holds_enter =
                key.kind == KeyEventKind::Repeat && key.matches("return") && ui.is_choosing_who_answers();
            if leaves_the_line
                || holds_enter
                || ui.speaks_with(key)
                || key_of_the_window(key).is_some_and(|asked| ui.steer_the_window(asked))
            {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        window.input.on_change(move |_, _| {
            if !ui.is_voice_arriving() {
                ui.forget_what_was_told_of_an_older_line();
                ui.hear_the_line();
            }
        });
        let ui = self.clone();
        window.input.on_paste(move |cx, text| {
            ui.is_not_typed_by_hand();
            if ui.is_refused_as_pasted(text) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        window.panel.on_mouse(move |_, event| {
            if event.kind == MouseEventKind::Down(MouseButton::Left) && ui.0.talk.is_open.get() {
                ui.0.talk.window.input.focus();
            }
        });
        let ui = self.clone();
        window.card.on_press(move |pressed| match pressed {
            Pressed::Save => ui.agree(),
            Pressed::Refuse => ui.refuse(""),
            Pressed::ShowWhole => ui.0.talk.window.card.show_whole_or_short(),
            Pressed::AskInstead => {}
        });
        let inner = Rc::downgrade(&self.0);
        window.card.when_enter_does_another_thing(move || {
            if let Some(inner) = inner.upgrade() {
                Ui(inner).show_hints();
            }
        });
        let ui = self.clone();
        window.preview.on_press(move |pressed| match pressed {
            Pressed::Save => ui.submit_in_the_window(),
            Pressed::AskInstead => ui.take_the_other_way(ui.0.talk.window.input.text().trim()),
            Pressed::Refuse | Pressed::ShowWhole => {}
        });
        self.listen_to_the_list();
        let inner = Rc::downgrade(&self.0);
        window.listen_to_the_wheel(move || {
            inner.upgrade().is_some_and(|inner| Ui(inner).0.talk.window.open_by_a_wheel())
        });
        let inner = Rc::downgrade(&self.0);
        window.on_press(move |pressed| {
            if let Some(inner) = inner.upgrade() {
                Ui(inner).press_in_the_window(pressed);
            }
        });
        self.listen_to_the_assistant();
        let draft = self.0.talk.typed.borrow_mut().take_up_the_draft();
        if !draft.text.is_empty() {
            self.0.talk.returned.replace(draft.returned);
            self.write_in_the_line(&draft.text);
            self.show_what_came_back_with_the_draft();
        }
        self.tell_what_was_cut_off();
        self.show_hints();
    }

    fn press_in_the_window(&self, pressed: Press) {
        let window = &self.0.talk.window;
        match pressed {
            Press::Send if self.is_choosing_who_answers() => self.choose_who_answers(),
            Press::Send => self.submit_in_the_window(),
            Press::Stop => self.stop_the_assistant(),
            Press::Close => self.close_the_window(),
            Press::Earlier => window.scroll(ScrollAction::PageUp),
            Press::Later => window.scroll(ScrollAction::PageDown),
            Press::Undo => self.step_through_requests(false),
            Press::Redo => self.step_through_requests(true),
            Press::Unfold(turn) => window.unfold(turn),
            Press::Steps(turn) => window.show_steps(turn),
            Press::TakeFromTheQueue(said) => self.take_from_the_queue(Some(&said)),
            Press::Commands => self.write_in_the_line("/"),
            Press::Mention => self.write_in_the_line("@"),
            Press::Take => self.take_the_other_way(window.input.text().trim()),
            Press::Speak => self.speak_or_stop(),
            Press::ThrowAway => {
                self.leave_the_dictation(false);
            }
            Press::OtherName => self.take_the_other_name(),
            Press::ChooseWho(_) if self.is_voice_arriving() => {}
            Press::ChooseWho(index) => {
                window.who.update(|who| who.point_at(index));
                self.choose_who_answers();
            }
            Press::AboutYou => self.open_the_note_from_the_window(),
            Press::Try(tip) => self.write_in_the_line(tips_on(self.page())[tip]),
        }
    }

    pub(super) fn turn_the_window(&self) {
        if self.0.talk.is_open.get() {
            self.close_the_window();
        } else {
            self.open_the_window();
        }
    }

    pub(super) fn open_the_window(&self) {
        let talk = &self.0.talk;
        self.forget_half_a_command();
        *talk.came_from.borrow_mut() = self.0.app.focused();
        talk.is_open.set(true);
        talk.is_strip.set(false);
        talk.ended.set(None);
        talk.choice_shown_at.set(None);
        talk.window.card.begin_to_read_again();
        self.show_what_the_phone_saved();
        talk.window.panel.visible(true);
        self.place_the_window();
        talk.window.show_the_newest();
        talk.window.input.focus();
        self.look_who_could_answer();
        self.show_hints();
        self.show_the_sign();
    }

    pub(super) fn keep_the_keys_in_the_window(&self) {
        let talk = &self.0.talk;
        if talk.is_open.get() && !talk.window.input.is_focused() {
            *talk.came_from.borrow_mut() = self.0.app.focused();
            talk.window.input.focus();
        }
    }

    pub(super) fn close_the_window(&self) {
        self.close_the_ear();
        self.forget_what_the_voice_told();
        let talk = &self.0.talk;
        talk.is_open.set(false);
        self.keep_the_line();
        talk.window.panel.visible(false);
        self.forget_the_level();
        self.show_the_sign();
        self.0.app.blur();
        self.cover_the_page();
        if let Some(before) = talk.came_from.take().filter(Widget::is_visible) {
            self.0.app.focus(&before);
        }
    }

    pub(super) fn leave_the_window_by_a_click(&self) -> bool {
        let talk = &self.0.talk;
        let was_open = talk.is_open.get();
        if was_open {
            self.close_the_window();
        }
        was_open && !talk.is_strip.get()
    }

    pub(super) fn is_page_covered_by_the_window(&self) -> bool {
        let talk = &self.0.talk;
        talk.is_open.get() && form_in(self.size(), talk.is_strip.get()) == Form::Framed
    }

    pub(super) fn open_for_the_assistant(&self, said: &str, view: &View) -> Answer {
        let talk = &self.0.talk;
        let is_wanted = talk.talk.borrow().queue().wanted() == Some(said);
        let page = Page::ALL.into_iter().find(|page| page.name().eq_ignore_ascii_case(&view.page));
        let Some(page) = page.filter(|_| is_wanted) else {
            return Answer::Refused(String::new());
        };
        if !talk.is_open.get() {
            return Answer::Refused(WINDOW_IS_CLOSED.to_owned());
        }
        talk.is_open.set(false);
        let is_writing = self.is_typing();
        talk.is_open.set(true);
        if is_writing {
            return Answer::Refused(SOMETHING_IS_WRITTEN.to_owned());
        }
        talk.is_strip.set(true);
        *talk.came_from.borrow_mut() = None;
        let found = view.record.as_ref().and_then(|(kind, reference)| what_of(kind, reference));
        match (found, view.day) {
            (Some(what), _) => self.open_found(&what),
            (None, Some(day)) => self.open_on(page, day),
            (None, None) => self.go(page),
        }
        talk.window.tell(&format!("→ opened {}", self.page().name()), Tone::Quiet);
        self.place_the_window();
        talk.window.input.focus();
        Answer::Saved(Vec::new())
    }

    fn open_on(&self, page: Page, day: Date) {
        match page {
            Page::Calendar => self.open_calendar(day),
            Page::Journal => self.open_day(day),
            _ => self.go(page),
        }
        match page {
            Page::Money => self.show_money_of(day.first_of_month()),
            Page::Review => self.go_to_week(day),
            _ => {}
        }
    }

    pub(super) fn place_the_window(&self) {
        let talk = &self.0.talk;
        talk.window.place(self.size(), talk.is_strip.get());
        self.cover_the_page();
    }

    fn steer_the_window(&self, asked: Asking) -> bool {
        let talk = &self.0.talk;
        let window = &talk.window;
        let has_choice = window.list.with(|list| !list.is_empty());
        let text = window.input.text();
        let is_empty = text.trim().is_empty();
        let is_choosing = self.is_choosing_who_answers() && !has_choice;
        let has_tips = is_empty && !window.has_turns() && !talk.is_asking() && !is_choosing;
        let waits_for_the_voice = !matches!(asked, Asking::Leave | Asking::Stop);
        match asked {
            _ if waits_for_the_voice && self.is_voice_arriving() => {}
            Asking::Send if is_choosing => self.choose_who_answers(),
            Asking::Down if is_choosing => self.step_who_answers(1),
            Asking::Up if is_choosing => self.step_who_answers(-1),
            Asking::Find if text.is_empty() => {
                self.close_the_window();
                self.open_finder();
            }
            Asking::Find => return false,
            Asking::Stop if talk.is_busy() => self.stop_the_assistant(),
            Asking::Stop if !text.is_empty() => self.write_in_the_line(""),
            Asking::Leave if has_choice => {
                window.offer(life_core::complete::Completion::default());
                self.show_hints();
            }
            Asking::Leave if talk.is_asking() => self.refuse(""),
            Asking::Stop | Asking::Leave => self.close_the_window(),
            Asking::Send if window.list.with(|list| list.is_chosen() || list.is_run_by_enter()) => {
                self.do_what_is_highlighted();
            }
            Asking::Send if talk.is_asking() && is_empty => self.agree(),
            Asking::Send => match talk.tip.take().filter(|_| has_tips) {
                Some(tip) => self.write_in_the_line(tips_on(self.page())[tip]),
                None => self.submit_in_the_window(),
            },
            Asking::Take if has_choice => self.accept_in_the_window(),
            Asking::TakeTheOtherName => self.take_the_other_name(),
            Asking::Take if self.is_tab_for_a_name() => self.take_the_other_name(),
            Asking::Take if talk.is_asking() => window.card.show_whole_or_short(),
            Asking::Take => self.take_the_other_way(text.trim()),
            Asking::Down if has_choice => self.step_through_the_list(1),
            Asking::Up if has_choice => self.step_through_the_list(-1),
            Asking::Down if has_tips => self.step_through_tips(1),
            Asking::Up if talk.tip.get().is_some() => self.step_through_tips(-1),
            Asking::Down => return self.walk_through_lines(1),
            Asking::Up => return self.walk_through_lines(-1),
            Asking::TakeBack => self.step_through_requests(false),
            Asking::DoAgain => self.step_through_requests(true),
            Asking::ShowSteps => window.show_last_steps(),
            Asking::TakeFromTheQueue => self.take_from_the_queue(None),
            Asking::Earlier => window.scroll(ScrollAction::PageUp),
            Asking::Later => window.scroll(ScrollAction::PageDown),
            Asking::Speak => return false,
        }
        true
    }

    fn step_through_the_list(&self, by: isize) {
        self.0.talk.window.list.update(|list| list.step(by));
        self.show_hints();
    }

    fn step_through_tips(&self, by: isize) {
        let next = self.0.talk.tip.get().map_or(Some(0), |at| at.checked_add_signed(by));
        self.0.talk.tip.set(next.map(|next| next.min(TIPS.len() - 1)));
        self.show_hints();
    }

    fn take_the_other_way(&self, text: &str) {
        if self.is_voice_arriving() {
            return;
        }
        if self.understood(text).is_some() {
            self.ask_the_assistant(text);
        } else if self.0.talk.offers_a_task.get() && !text.is_empty() && !self.is_partly_saved() {
            self.save_as_a_task(text);
        }
    }

    pub(super) fn ask_the_assistant(&self, text: &str) {
        if self.must_choose_who_answers() {
            return;
        }
        self.keep_as_said(text);
        self.send_with_what_is_saved(text, &self.with_refs(text));
    }

    fn submit_in_the_window(&self) {
        if self.is_voice_arriving() {
            return;
        }
        let talk = &self.0.talk;
        let text = talk.window.input.text();
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if let Some(answer) = self.answered_in_the_line(text) {
            self.answer_with_the_line(answer);
            return;
        }
        let order = orders::read(text);
        if order.is_none() && text.starts_with('/') {
            talk.window.show_hints(vec![told("No such command. Type / to see them all", How::Warn)], "");
            return;
        }
        if order.is_none() && !talk.is_asking() {
            match self.understood(text) {
                Some(understood) => self.save_as_understood(text, understood),
                None => self.ask_the_assistant(text),
            }
            return;
        }
        let needs_an_answer = matches!(order, Some(Order::Ask(_) | Order::Model(_)));
        if needs_an_answer && self.must_choose_who_answers() {
            return;
        }
        if let Some(Order::Ask(message)) = order {
            self.send_with_what_is_saved(text, message);
            return;
        }
        self.write_in_the_line("");
        self.keep_the_line();
        match order {
            None => {
                self.keep_as_said(text);
                self.correct_the_request(text);
                self.refuse(&self.with_refs(text));
            }
            Some(Order::Ask(_)) => {}
            Some(Order::StartAgain) => {
                self.start_again();
                self.forget_what_was_saved_before();
                let forgotten = talk.talk.borrow_mut().forget();
                if let Err(error) = forgotten {
                    talk.window.tell(&format!("Could not delete the earlier talk: {error}"), Tone::Problem);
                }
            }
            Some(Order::Settings) => {
                self.close_the_window();
                self.open_settings();
            }
            Some(Order::AboutYou) => self.open_the_note_from_the_window(),
            Some(Order::Agent(Some(agent))) => self.change_the_agent(agent),
            Some(Order::Agent(None)) => self.write_in_the_line("/agent "),
            Some(Order::Model(Some(model))) => self.choose_model(&model),
            Some(Order::Model(None)) => {
                if talk.line.borrow().is_none() {
                    self.start_session();
                }
                self.write_in_the_line("/model ");
            }
        }
    }

    fn open_the_note_from_the_window(&self) {
        self.close_the_window();
        self.open_the_note();
        self.0.overlay.is_from_the_window.set(true);
    }

    fn change_the_agent(&self, agent: Agent) {
        let is_the_same = self.0.talk.preferences.borrow().is_chosen() && self.0.talk.agent() == agent;
        if is_the_same {
            return;
        }
        self.0.talk.preferences.borrow_mut().prefer_agent(agent);
        self.remember_choice();
        self.start_again();
    }

    pub(super) fn show_hints(&self) {
        let talk = &self.0.talk;
        let text = talk.window.input.text();
        let is_asking = talk.is_asking();
        self.show_the_sign_of_the_voice();
        talk.window.card.lend_enter(!text.trim().is_empty() || self.is_voice_under_way());
        talk.window.card.lend_escape(self.is_voice_arriving());
        let of_the_voice = self.hints_of_the_voice();
        let who = self.show_who_could_answer();
        let what_to_read = if of_the_voice.is_some() { "" } else { text.as_str() };
        let is_understood = self.show_what_is_understood(what_to_read);
        self.show_that_the_note_goes_along(is_understood);
        let placeholder = match () {
            () if is_asking => "or type what is wrong",
            () if !talk.preferences.borrow().is_chosen() => "coffee 4.50 #food saves without an assistant",
            () if talk.window.has_turns() => "type the next thing",
            () => "ask, or say what to change",
        };
        let mut pieces = Vec::new();
        if let Some(of_the_voice) = of_the_voice {
            pieces = of_the_voice;
        } else if let Some(who) = who {
            pieces = who;
        } else if text.trim().is_empty() {
            if let Some(does) = self.what_space_does() {
                pieces.extend(key("Space", does, Press::Speak));
                pieces.extend((!is_asking).then(|| told(BETWEEN, How::Quiet)));
            }
            if !is_asking {
                pieces.extend(key("/", "commands", Press::Commands));
                pieces.push(told(BETWEEN, How::Quiet));
                pieces.extend(key("@", "mention", Press::Mention));
            }
        } else if !is_understood {
            let (save, refuse) = talk.window.card.what_the_keys_do();
            let order =
                self.highlighted_order().or_else(|| orders::read(&text).is_some().then(|| text.clone()));
            let order = order.map(|order| format!("run {}", shortened(order.trim(), LETTERS_OF_AN_ORDER)));
            let (does, other) = match orders::read(&text) {
                None if let Some(answer) = self.answered_in_the_line(&text) => match answer {
                    Answered::Yes => (save, None),
                    Answered::No => (refuse, None),
                    Answered::WithoutAHand => ("empty the line", None),
                },
                _ if let Some(order) = &order => (order.as_str(), None),
                _ if talk.window.list.with(|list| list.is_chosen()) => ("mention it", None),
                None if is_asking => ("correct it", None),
                None if self.is_partly_saved() => (self.what_is_left_to_ask(), None),
                None if talk.offers_a_task.get() => ("try again", Some("save it as a task")),
                _ => ("ask", None),
            };
            pieces.extend(button("Enter", does, Press::Send));
            if let Some(other) = other {
                pieces.push(told(BETWEEN, How::Quiet));
                pieces.extend(key("Tab", other, Press::Take));
            }
            if self.may_add_speech() {
                pieces.push(told(BETWEEN, How::Quiet));
                pieces.extend(key("Ctrl+D", "add more by voice", Press::Speak));
            }
        }
        if let Some(last) = talk.talk.borrow().queue().waiting().last() {
            let press = Press::TakeFromTheQueue(last.said.clone());
            pieces.extend((!pieces.is_empty()).then(|| told(BETWEEN, How::Quiet)));
            pieces.extend(key("Ctrl+X", "takes the waiting one back", press));
        }
        talk.window.show_hints(pieces, placeholder);
        talk.window.show_tips(tips_on(self.page()), talk.tip.get());
        self.show_who_answers();
    }

    pub fn asked_text(&self) -> String {
        self.0.talk.window.input.text()
    }

    pub fn is_window_open(&self) -> bool {
        self.0.talk.is_open.get()
    }

    pub(super) fn size(&self) -> (i32, i32) {
        let (width, height) = self.0.app.size();
        (i32::from(width), i32::from(height))
    }
}
