use super::before::{what_was_said, whereabouts};
use super::{AtTheShelf, DONE_ONCE_BEFORE, News, begun_on};
use crate::agent::{Agent, Seat, ToolServer};
use crate::desk::{Desk, Note, Reply};
use crate::destination::Destination;
use crate::preferences::Preferences;
use crate::session::{Ending, Models, Report, Session, Trouble};
use crate::talk::note::told_to_the_assistant;
use life_core::about::About;
use life_tools::errands::Stage;
use life_tools::errands::shelf::Errand;
use life_tools::person::Answer;
use std::time::{Duration, Instant};

const BETWEEN_TWO_WRITES: Duration = Duration::from_millis(700);
const LONGEST_WAIT_FOR_A_STOP: Duration = Duration::from_secs(5);
const LONGEST_SILENCE: Duration = Duration::from_secs(5 * 60);
const LETTERS_OF_AN_ANSWER: usize = 20_000;
const AT_THE_PHONE: &str = "The person is at their phone and sees no page: tell it in words.";
const TOO_MUCH: &str = "This is too much to ask on a phone at once. Propose less.";

pub(super) enum Heard {
    Report(Report),
    Note(Note, Reply),
}

pub(super) struct Work {
    from: String,
    id: String,
    words: String,
    agent: Agent,
    session: Session,
    desk: Desk,
    models: Option<Models>,
    is_sent: bool,
    last_heard: Instant,
    stopped_at: Option<Instant>,
    unwritten: String,
    written_at: Instant,
}

impl AtTheShelf {
    pub(super) fn begin(&mut self, errand: &Errand, agent: Agent, preferences: &Preferences) {
        let (from, id, words) = (&errand.from, &errand.asked.id, &errand.asked.words);
        if !self.setting.shelf.begin(from, id).unwrap_or_default() {
            return;
        }
        if self.store().is_some_and(|store| store.has_saved_for(id)) {
            return self.close(from, id, Stage::CutOff, DONE_ONCE_BEFORE);
        }
        (self.tell)(News::Began { id: id.clone(), words: words.clone() });
        self.number += 1;
        let (number, reports, notes) = (self.number, self.sender.clone(), self.sender.clone());
        let opened = Desk::open(move |note, reply| {
            let _ = notes.send((number, Heard::Note(note, reply)));
        });
        let opened = opened.map_err(|error| format!("Life could not open its desk: {error}"));
        let connected = opened.and_then(|desk| {
            let seat = Seat {
                root: &self.setting.location.root,
                device: &self.setting.location.device,
                desk: &desk.socket(),
                asks_always: preferences.asks_always,
                said_at: Some(&errand.asked.said_at),
            };
            let tools = ToolServer::of(&self.setting.program, &seat)?;
            let (link, opening) = (self.setting.connect)(agent, &tools)?;
            let session = Session::open(link, opening, move |report| {
                let _ = reports.send((number, Heard::Report(report)));
            });
            Ok((session, desk))
        });
        match connected {
            Ok((session, desk)) => {
                self.work = Some(Work {
                    from: from.clone(),
                    id: id.clone(),
                    words: words.clone(),
                    agent,
                    session,
                    desk,
                    models: None,
                    is_sent: false,
                    last_heard: Instant::now(),
                    stopped_at: None,
                    unwritten: String::new(),
                    written_at: Instant::now(),
                });
            }
            Err(problem) => self.close(from, id, Stage::Failed, &problem),
        }
    }

    pub(super) fn end(&mut self, stage: Stage, problem: &str) {
        self.write_what_was_said();
        let Some(Work { from, id, session, desk, .. }) = self.work.take() else { return };
        drop(desk);
        drop(session);
        self.number += 1;
        self.close(&from, &id, stage, problem);
    }

    fn change_the_errand(&self, change: impl FnOnce(&mut Errand)) {
        if let Some(work) = &self.work {
            let _ = self.setting.shelf.change(&work.from, &work.id, change);
        }
    }

    fn write_what_was_said(&mut self) {
        let Some(work) = &mut self.work else { return };
        let said = std::mem::take(&mut work.unwritten);
        work.written_at = Instant::now();
        if !said.is_empty() {
            self.change_the_errand(|errand| {
                let room = LETTERS_OF_AN_ANSWER.saturating_sub(errand.text.chars().count());
                errand.text.extend(said.chars().take(room));
            });
        }
    }

    pub(super) fn stop_what_is_not_wanted(&mut self, errands: &[Errand]) {
        let Some(work) = &mut self.work else { return };
        let own = errands.iter().find(|errand| errand.from == work.from && errand.asked.id == work.id);
        if own.is_some_and(|errand| !errand.is_stop_wanted) || work.stopped_at.is_some() {
            return;
        }
        work.desk.work_for(None);
        if own.is_none() || !work.is_sent {
            return self.end(Stage::Stopped, "");
        }
        work.session.stop();
        work.stopped_at = Some(Instant::now());
    }

    pub(super) fn watch_the_work(&mut self) {
        let Some(work) = &self.work else { return };
        if work.stopped_at.is_some_and(|stopped| stopped.elapsed() >= LONGEST_WAIT_FOR_A_STOP) {
            self.end(Stage::Stopped, "");
        } else if work.last_heard.elapsed() >= LONGEST_SILENCE {
            let problem = format!("{} said nothing for five minutes", work.agent.name());
            self.end(Stage::Failed, &problem);
        } else if !work.unwritten.is_empty() && work.written_at.elapsed() >= BETWEEN_TWO_WRITES {
            self.write_what_was_said();
        }
    }

    pub(super) fn hear(&mut self, heard: Heard) {
        let Some(work) = &mut self.work else { return };
        work.last_heard = Instant::now();
        match heard {
            Heard::Report(report) => self.hear_report(report),
            Heard::Note(note, reply) => self.hear_note(note, reply),
        }
    }

    fn hear_report(&mut self, report: Report) {
        let preferences = self.preferences();
        let Some(work) = &mut self.work else { return };
        let name = work.agent.name();
        match report {
            Report::Ready(models) => {
                let preferred = preferences.model(work.agent);
                let wanted = models.as_ref().and_then(|models| {
                    let known = models.choices.iter().find(|model| Some(model.id.as_str()) == preferred)?;
                    (models.current != known.id).then(|| (models.setting.clone(), known.id.clone()))
                });
                work.models = models;
                match wanted {
                    Some((setting, model)) => work.session.choose_model(&setting, &model),
                    None => self.send(),
                }
            }
            Report::ModelChosen(models) => {
                if models.is_some() {
                    work.models = models;
                }
                self.send();
            }
            Report::ModelRefused(_) => self.send(),
            Report::Models(models) => work.models = Some(models),
            Report::Thinking | Report::Barred(_) => {}
            Report::Said(text) => work.unwritten.push_str(&text),
            Report::Finished(ending) => match ending {
                Ending::Done => self.end(Stage::Done, ""),
                Ending::Stopped => self.end(Stage::Stopped, ""),
                Ending::CutShort => self.end(Stage::Done, "The answer was cut short. Ask to go on"),
                Ending::Declined => self.end(Stage::Failed, &format!("{name} declined to answer this")),
            },
            Report::Failed(trouble) => {
                let problem = match trouble {
                    Trouble::NeedsLogin => format!("{name} needs you to log in on the laptop"),
                    Trouble::Problem(problem) => format!("{name}: {problem}"),
                    Trouble::Left(last) if last.is_empty() => format!("{name} stopped"),
                    Trouble::Left(last) => format!("{name} stopped: {last}"),
                };
                self.end(Stage::Failed, &problem);
            }
        }
    }

    fn send(&mut self) {
        let all = self.setting.shelf.all().unwrap_or_default();
        let note = self.store().and_then(|store| told_to_the_assistant(&About::of(store).text()));
        let now = (self.setting.clock)();
        let preferences = self.preferences();
        let Some(work) = &mut self.work else { return };
        if work.is_sent {
            return;
        }
        let own = all.iter().find(|errand| errand.from == work.from && errand.asked.id == work.id);
        let Some(errand) = own.filter(|errand| !errand.is_stop_wanted) else {
            return self.end(Stage::Stopped, "");
        };
        let (agent, models) = (work.agent, work.models.as_ref());
        let really = Destination::of(agent, models, &preferences);
        let planned = Destination::of(agent, None, &preferences);
        let is_agreed = really.is_agreed_by(&errand.asked.goes, &planned);
        let is_over_the_limit =
            really.may_cost(agent) && begun_on(now.date(), &all) >= preferences.from_the_phone_a_day();
        if really != Destination::StaysHere {
            self.found_to_go = Some((planned, really));
        }
        if !is_agreed || is_over_the_limit {
            return self.put_it_back();
        }
        let with = agent.hears_as(models);
        let before = with.as_deref().and_then(|with| what_was_said(&all, errand, with));
        let whereabouts = whereabouts(&errand.asked.said_at, errand.asked.planned, now.timestamp());
        let parts = [before, note, Some(whereabouts), Some(errand.asked.words.clone())];
        let prompt = parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n");
        work.is_sent = true;
        work.desk.work_for(Some(&work.id));
        self.change_the_errand(|errand| {
            errand.begun_on = Some(now.date());
            errand.with = with.unwrap_or_default();
        });
        if !self.work.as_ref().is_some_and(|work| work.session.prompt(&[prompt])) {
            self.hear_report(Report::Failed(Trouble::Left(String::new())));
        }
    }

    fn put_it_back(&mut self) {
        let Some(Work { from, id, .. }) = self.work.take() else { return };
        self.number += 1;
        let _ = self.setting.shelf.change(&from, &id, |errand| errand.stage = Stage::Waiting);
        (self.tell)(News::Ended { id, stage: Stage::Waiting, waits_for_a_yes: false });
    }

    fn hear_note(&mut self, note: Note, reply: Reply) {
        let Some(work) = &self.work else { return };
        let (id, words) = (work.id.clone(), work.words.clone());
        let is_wanted = |said: &str| work.stopped_at.is_none() && said == id;
        match note {
            Note::Looked(_) => self.change_the_errand(|errand| errand.looked += 1),
            Note::Saved { shown, .. } => {
                self.change_the_errand(|errand| errand.note_what_was_saved(&shown));
                (self.tell)(News::Saved { id, words, shown });
            }
            Note::TookBack { told, .. } => self.change_the_errand(|errand| errand.note(told)),
            Note::Opens { .. } => {
                let _ = reply.send(&Answer::Failed(AT_THE_PHONE.to_owned()));
            }
            Note::Asks { said, changes, shown } => {
                let mut answer = Answer::Refused(String::new());
                if is_wanted(&said) {
                    self.change_the_errand(|errand| {
                        if !errand.is_stop_wanted {
                            let fits = errand.ask(changes, shown);
                            answer = if fits { Answer::Waits } else { Answer::Failed(TOO_MUCH.to_owned()) };
                        }
                    });
                }
                let _ = reply.send(&answer);
            }
        }
    }
}
