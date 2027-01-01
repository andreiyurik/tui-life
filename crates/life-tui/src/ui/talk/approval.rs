use super::{CHANGED_MEANWHILE, Proposal};
use crate::ask::{Tone, Undone};
use crate::screen::{LEAST_FOR_A_SIGN, RowId};
use crate::ui::{Ui, row_for};
use life_agent::desk::{Note, Reply};
use life_core::need::NeedType;
use life_core::store::TakenBack;
use life_core::{Author, Change, Error, Origin};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;
use life_tools::outside::IN_THE_CHAT;
use life_tools::person::Answer;
use std::time::Duration;

const STOP_IT_FIRST: &str = "It is still at work. Ctrl+C stops it, then Ctrl+Z takes it back";
const LIT_FOR: Duration = Duration::from_secs(7);
const LIT_SOFTLY_FOR: Duration = Duration::from_secs(2);

impl Ui {
    pub(super) fn drop_proposals(&self) {
        let dropped = self.0.talk.proposals.take();
        if !dropped.is_empty() {
            self.forget_an_answer_without_its_card();
        }
        for proposal in dropped {
            self.tell_what_is_declined(&proposal);
            let _ = proposal.reply.send(&Answer::Refused(String::new()));
        }
        self.show_proposal();
    }

    fn tell_what_is_declined(&self, proposal: &Proposal) {
        self.0.talk.window.decline(&proposal.said, &proposal.shown);
    }

    pub(super) fn hear_note(&self, note: Note, reply: Reply) {
        let talk = &self.0.talk;
        match note {
            Note::Looked(what) => {
                if let Some(said) = self.request_at_work() {
                    talk.window.look_at(&said, &what);
                }
            }
            Note::Saved { said, shown } => {
                self.show_what_was_saved(&said, &shown);
                self.refresh();
                self.light_what_changed_for(&said);
            }
            Note::TookBack { said, told } => {
                self.remember_what_was_saved(&said, std::slice::from_ref(&told));
                talk.window.tell(&format!("✓ {told}"), Tone::Good);
                self.refresh();
            }
            Note::Opens { said, view } => {
                let answer = self.open_for_the_assistant(&said, &view);
                let _ = reply.send(&answer);
            }
            Note::Asks { said, .. } if talk.talk.borrow().queue().wanted() != Some(said.as_str()) => {
                let _ = reply.send(&Answer::Refused(String::new()));
            }
            Note::Asks { said, changes, shown } => {
                talk.proposals.borrow_mut().push_back(Proposal { said, changes, shown, reply });
                if talk.proposals.borrow().len() == 1 {
                    self.let_an_older_line_not_answer();
                    self.show_proposal();
                }
                if !talk.is_open.get() && self.size().0 < LEAST_FOR_A_SIGN {
                    let name = talk.agent().name();
                    self.say(&format!("{name} wants to save something. Press Ctrl+L to look"));
                }
                self.show_the_sign();
            }
        }
    }

    pub(super) fn show_proposal(&self) {
        let talk = &self.0.talk;
        let proposals = talk.proposals.borrow();
        talk.window.show_card(proposals.front().map(|proposal| proposal.shown.as_slice()));
        drop(proposals);
        self.show_the_sign();
        self.show_hints();
    }

    pub(in crate::ui) fn agree(&self) {
        let talk = &self.0.talk;
        if !talk.window.card.may_be_saved() {
            return;
        }
        let Some(proposal) = talk.proposals.borrow_mut().pop_front() else { return };
        let origin = Origin::of(IN_THE_CHAT).approved().said_in(Some(&proposal.said));
        let mut looks_different = None;
        let saved = self.0.store.borrow_mut().commit_from(Author::Llm, Some(origin), |store| {
            let now = before_and_after(&proposal.changes, store);
            if now != proposal.shown {
                looks_different = Some(now);
                return Err(Error::invalid(CHANGED_MEANWHILE));
            }
            Ok(proposal.changes.clone())
        });
        if let Some(shown) = looks_different {
            talk.window.tell(CHANGED_MEANWHILE, Tone::Problem);
            talk.proposals.borrow_mut().push_front(Proposal { shown, ..proposal });
            self.reload();
            self.show_the_next_proposal();
            return;
        }
        let answer = match saved {
            Ok(references) => {
                self.show_what_was_saved(&proposal.said, &proposal.shown);
                Answer::Saved(references)
            }
            Err(error) => {
                talk.window.fail_to_save(&proposal.said, &format!("Not saved: {error}"));
                Answer::Failed(error.to_string())
            }
        };
        let _ = proposal.reply.send(&answer);
        self.reload();
        self.light_what_changed_for(&proposal.said);
        self.show_the_next_proposal();
    }

    pub(super) fn show_what_was_saved(&self, said: &str, shown: &[BeforeAndAfter]) {
        self.0.talk.undoing.borrow_mut().saved(said);
        let for_an_assistant: Vec<String> = shown.iter().map(BeforeAndAfter::for_an_assistant).collect();
        self.0.talk.talk.borrow_mut().show_as_saved(said, shown);
        self.remember_what_was_saved(said, &for_an_assistant);
        self.0.talk.window.save(said, shown);
    }

    pub(in crate::ui) fn light_what_changed_for(&self, said: &str) {
        let changed = self.0.store.borrow().changed_for(said);
        let mut rows: Vec<RowId> =
            changed.iter().filter_map(|(change, reference)| row_for(change, reference)).collect();
        rows.extend(changed.iter().filter_map(|(change, _)| budget_touched_by(change)).flatten());
        let turn = self.0.talk.turn_of_the_light.get() + 1;
        self.0.talk.turn_of_the_light.set(turn);
        self.0.screen.update(|screen| (screen.lit, screen.is_lit_softly) = (rows, false));
        for (after, is_over) in [(LIT_FOR, false), (LIT_FOR + LIT_SOFTLY_FOR, true)] {
            let ui = self.clone();
            self.0.app.set_timeout(after, move |_| {
                if ui.0.talk.turn_of_the_light.get() == turn {
                    ui.0.screen.update(|screen| {
                        screen.is_lit_softly = true;
                        if is_over {
                            screen.lit.clear();
                        }
                    });
                }
            });
        }
    }

    pub(super) fn remember_what_was_saved(&self, said: &str, told: &[String]) {
        self.0.talk.talk.borrow_mut().saved(said, told);
        self.keep_the_talk(said);
    }

    pub(in crate::ui) fn refuse(&self, said: &str) {
        let Some(proposal) = self.0.talk.proposals.borrow_mut().pop_front() else { return };
        self.tell_what_is_declined(&proposal);
        let _ = proposal.reply.send(&Answer::Refused(said.to_owned()));
        self.show_the_next_proposal();
    }

    fn show_the_next_proposal(&self) {
        self.forget_an_answer_without_its_card();
        self.let_an_older_line_not_answer();
        self.show_proposal();
    }

    pub(in crate::ui) fn step_through_requests(&self, is_done_again: bool) {
        let talk = &self.0.talk;
        let said = {
            let undoing = talk.undoing.borrow();
            let said = if is_done_again { undoing.to_do_again() } else { undoing.to_take_back() };
            said.map(str::to_owned)
        };
        let Some(said) = said else {
            talk.window.tell(&TakenBack { is_done_again, ..TakenBack::default() }.told(), Tone::Quiet);
            return;
        };
        if talk.talk.borrow().queue().at_work().is_some_and(|request| request.said == said) {
            talk.window.tell(STOP_IT_FIRST, Tone::Quiet);
            return;
        }
        let stepped = {
            let mut store = self.0.store.borrow_mut();
            if is_done_again { store.redo_said(&said) } else { store.undo_said(&said) }
        };
        match stepped {
            Ok(back) => {
                talk.undoing.borrow_mut().step(is_done_again);
                let undone = match (is_done_again, back.stays.is_empty()) {
                    (true, true) => Undone::No,
                    (false, true) => Undone::Wholly,
                    (_, false) => Undone::Partly,
                };
                talk.window.take_back(&said, undone, &back.told());
                self.reload();
                self.light_what_changed_for(&said);
                self.show_hints();
            }
            Err(error) => talk.window.tell(&error.not_saved(), Tone::Problem),
        }
    }

    pub fn proposal(&self) -> Option<Vec<String>> {
        let proposals = self.0.talk.proposals.borrow();
        proposals.front().map(|proposal| proposal.shown.iter().map(BeforeAndAfter::in_one_line).collect())
    }
}

fn budget_touched_by(change: &Change) -> Option<[RowId; 2]> {
    match change {
        Change::Set { kind, fields, .. } if kind == "transaction" => {
            let category = fields.get("category")?.as_str()?.to_owned();
            Some([RowId::Need(NeedType::Budget, category.clone()), RowId::Budget(category)])
        }
        _ => None,
    }
}
