use super::lists::Naming;
use super::matrix::{fields_told, turned};
use super::{Typing, Ui};
use crate::choices::{Asked, Choice, Maker, Pick};
use crate::screen::{RowId, Screen, counted};
use crate::tasks::Column;
use life_core::filter::Filter;
use life_core::layout::on_us_layout;
use life_core::lists::beside;
use life_core::matrix::{INBOX_NAME, Level};
use life_core::money::capitalized;
use life_core::own_filter::{Conditions, OwnFilter, Part, TagsMatch, When, folder_changed, new_filter};
use life_core::schema::LIST_COLORS;
use life_core::tasks::{INBOX, List};
use life_core::today::{Entry, EntryState};
use life_core::views::{Shelf, Showing};
use life_core::{Change, Fields, action, fields};
use std::collections::BTreeSet;

const DATES_OFFERED: [When; 7] =
    [When::Late, When::Today, When::Next(3), When::Next(7), When::Next(30), When::After(7), When::NoDate];
const ASKS_FOR_SOMETHING: &str = "Choose at least one thing first";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterStep {
    Whole,
    Part(Part),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Draft {
    pub reference: Option<String>,
    pub asks: Conditions,
}

pub(super) struct Watched {
    shown: BTreeSet<String>,
    known: BTreeSet<String>,
}

fn with_date(dates: &[When], when: When) -> Vec<When> {
    let replaces = |one: &When| {
        matches!(
            (one, when),
            (When::Next(_), When::Next(_) | When::Today)
                | (When::Today, When::Next(_))
                | (When::After(_), When::After(_))
        )
    };
    let mut all = turned(dates, &when);
    if all.contains(&when) {
        all.retain(|one| *one == when || !replaces(one));
    }
    all.sort_unstable();
    all
}

fn after(asks: Conditions, asked: &Asked) -> Conditions {
    match asked {
        Asked::List(list) => Conditions { lists: turned(&asks.lists, list), ..asks },
        Asked::Folder(folder) => Conditions { folders: turned(&asks.folders, folder), ..asks },
        Asked::Tag(tag) => {
            let tags = turned(&asks.tags, tag);
            let has_a_way = !tags.is_empty() && !asks.tags.is_empty();
            let tags_match = if has_a_way { asks.tags_match } else { TagsMatch::Any };
            Conditions { tags, tags_match, ..asks }
        }
        Asked::TagsMatch(how) if asks.tags.is_empty() && asks.tags_match == *how => {
            Conditions { tags_match: TagsMatch::Any, ..asks }
        }
        Asked::TagsMatch(how) => Conditions { tags_match: *how, ..asks },
        Asked::Level(level) => {
            let mut priorities = turned(&asks.priorities, level);
            priorities.sort_unstable();
            Conditions { priorities, ..asks }
        }
        Asked::When(when) => Conditions { dates: with_date(&asks.dates, *when), ..asks },
        Asked::Words(words) => Conditions { words: words.clone(), ..asks },
        Asked::Repeats(repeats) => Conditions { repeats: *repeats, ..asks },
        Asked::Length(has_length) => Conditions { has_length: *has_length, ..asks },
        Asked::Part(_) | Asked::Save | Asked::StartOver => asks,
    }
}

fn choice(label: &str, asked: Asked) -> Choice {
    Choice::new(label, Pick::Asked(asked))
}

fn suggested_name(asks: &Conditions, screen: &Screen) -> String {
    let told = asks.told(&screen.data.tasks);
    let told = told.strip_prefix("in ").unwrap_or(&told).replace("; ", ", ").replace('"', "");
    capitalized(told.strip_suffix(" in the title").unwrap_or(&told))
}

impl Ui {
    pub(super) fn own_filter(&self, reference: &str) -> Option<OwnFilter> {
        self.0.screen.with(|screen| screen.data.tasks.filter(reference).cloned())
    }

    pub(super) fn draft_a_filter(&self) {
        let goes_on = self.0.filter_draft.borrow().as_ref().is_some_and(|draft| draft.reference.is_none());
        if !goes_on {
            self.0.filter_draft.replace(Some(Draft::default()));
        }
        self.choose_part_of_a_filter(None);
    }

    pub(super) fn draft_from_search(&self, asks: Conditions) {
        self.0.filter_draft.replace(Some(Draft { reference: None, asks }));
        self.choose_part_of_a_filter(None);
        self.stand_in_chooser(&Pick::Asked(Asked::Save));
    }

    pub(super) fn change_a_filter(&self, reference: &str) {
        let Some(filter) = self.own_filter(reference) else { return };
        let reference = Some(filter.reference.clone());
        let goes_on = self.0.filter_draft.borrow().as_ref().is_some_and(|draft| draft.reference == reference);
        if !goes_on {
            self.0.filter_draft.replace(Some(Draft { reference, asks: filter.asks }));
        }
        self.choose_part_of_a_filter(None);
    }

    fn filter_draft(&self) -> Draft {
        self.0.filter_draft.borrow().clone().unwrap_or_default()
    }

    fn title_of_draft(&self, about: &str) -> String {
        let Draft { reference, asks } = self.filter_draft();
        self.0.screen.with(|screen| {
            let own = reference.and_then(|own| screen.data.tasks.filter(&own).map(|own| own.title.clone()));
            let title = own.unwrap_or_else(|| "New filter".to_owned());
            let title = if about.is_empty() { title } else { format!("{title}, {about}") };
            match asks.is_empty() {
                true => title,
                false => format!(
                    "{title}: {}",
                    counted(asks.tasks(&screen.data.tasks, screen.data.today.day).len(), "task")
                ),
            }
        })
    }

    fn choose_part_of_a_filter(&self, stand_on: Option<Part>) {
        let draft = self.filter_draft();
        let saved = draft.reference.as_ref().and_then(|own| self.own_filter(own));
        let is_changed = saved.as_ref().is_some_and(|saved| saved.asks != draft.asks);
        let is_started = saved.is_none() && !draft.asks.is_empty();
        let mut choices: Vec<Choice> = self.0.screen.with(|screen| {
            let part = |part: Part| {
                let told = draft.asks.told_part(part, &screen.data.tasks);
                let choice = Choice::new(part.title(), Pick::Asked(Asked::Part(part)));
                choice.aside(told.unwrap_or_else(|| "any".to_owned()))
            };
            Part::ALL.map(part).into()
        });
        if is_changed || is_started {
            let save = if is_changed { "Save the changes" } else { "Save the filter" };
            choices.push(Choice::new(save, Pick::Asked(Asked::Save)));
            choices.push(Choice::new("Start over", Pick::Asked(Asked::StartOver)));
        }
        self.choose(&self.title_of_draft(""), Vec::new(), choices, None);
        self.0.filter_step.set(Some(FilterStep::Whole));
        self.hint_in_chooser("Every chosen part must fit. Esc closes");
        self.stand_in_chooser(&Pick::Asked(Asked::Part(stand_on.unwrap_or(Part::Lists))));
    }

    pub(super) fn step_back_in_draft(&self) {
        match self.0.filter_step.take() {
            Some(FilterStep::Part(part)) => self.choose_part_of_a_filter(Some(part)),
            Some(FilterStep::Whole) => self.leave_the_draft(),
            None => {}
        }
    }

    fn leave_the_draft(&self) {
        let Draft { reference, asks } = self.filter_draft();
        let saved = reference.as_ref().and_then(|own| self.own_filter(own)).map(|saved| saved.asks);
        if saved.unwrap_or_default() == asks {
            self.0.filter_draft.take();
        } else {
            let key = if reference.is_some() { "e" } else { "O" };
            self.say(&format!("Not saved yet. {key} goes on with it"));
        }
    }

    fn choose_in_part(&self, part: Part, stand_on: Option<Asked>) {
        let Draft { asks, .. } = self.filter_draft();
        let mut maker: Option<Maker> = None;
        let mut hint = "Enter turns it on or off, Esc goes back";
        let choices: Vec<Choice> = match part {
            Part::Lists => self.lists_to_ask_for(&asks),
            Part::Tags => self.tags_to_ask_for(&asks),
            Part::Priority => {
                let choice = |level: Level| {
                    choice(level.title(), Asked::Level(level)).current(asks.priorities.contains(&level))
                };
                Level::ALL.map(choice).into()
            }
            Part::Date => {
                hint = "One of them is enough. Or type a number of days";
                let own = asks.dates.iter().copied().filter(|when| !DATES_OFFERED.contains(when));
                let mut offered: Vec<When> = DATES_OFFERED.into_iter().chain(own).collect();
                offered.sort_unstable();
                let one = |when: When| choice(&capitalized(&when.told()), Asked::When(when));
                maker = Some(Box::new(move |typed| {
                    let typed = on_us_layout(typed).to_lowercase();
                    let days = |days: u16| [format!("next {days} days"), format!("after {days} days")];
                    let number = typed.trim().parse::<u16>().ok().map(days);
                    let told = number.into_iter().flatten().chain([typed]);
                    told.filter_map(|told| When::parse(&told)).map(one).collect()
                }));
                offered.into_iter().map(|when| one(when).current(asks.dates.contains(&when))).collect()
            }
            Part::Words => {
                hint = "Type words that the title must have, in any order";
                let with = |words: &str| {
                    choice(&format!("Titles with \"{words}\""), Asked::Words(Some(words.to_owned())))
                };
                maker = Some(Box::new(move |typed| vec![with(typed)]));
                let any = choice("Any title", Asked::Words(None)).current(asks.words.is_none());
                std::iter::once(any).chain(asks.words.as_deref().map(|own| with(own).current(true))).collect()
            }
            Part::Repeats => {
                hint = "Enter picks, Esc goes back";
                let one = |label: &str, value: Option<bool>| {
                    choice(label, Asked::Repeats(value)).current(asks.repeats == value)
                };
                vec![
                    one("Does not matter", None),
                    one("Only what repeats", Some(true)),
                    one("Only what does not repeat", Some(false)),
                ]
            }
            Part::Length => {
                hint = "Enter picks, Esc goes back";
                let one = |label: &str, value: Option<bool>| {
                    choice(label, Asked::Length(value)).current(asks.has_length == value)
                };
                vec![
                    one("Does not matter", None),
                    one("Only with a length", Some(true)),
                    one("Only without a length", Some(false)),
                ]
            }
        };
        if choices.is_empty() {
            self.choose_part_of_a_filter(Some(part));
            self.say("There are no tags yet. Press # on a task to add one");
            return;
        }
        let title = self.title_of_draft(&part.title().to_lowercase());
        let picks_one = matches!(part, Part::Words | Part::Repeats | Part::Length);
        self.choose(&title, Vec::new(), choices, maker);
        self.0.filter_step.set(Some(FilterStep::Part(part)));
        self.hint_in_chooser(hint);
        match stand_on {
            Some(asked) => self.stand_in_chooser(&Pick::Asked(asked)),
            None if !picks_one => self.stand_first_in_chooser(),
            None => {}
        }
    }

    fn lists_to_ask_for(&self, asks: &Conditions) -> Vec<Choice> {
        self.0.screen.with(|screen| {
            let (tasks, palette) = (&screen.data.tasks, screen.palette);
            let one = |reference: &String, title: &str| {
                choice(title, Asked::List(reference.clone())).current(asks.lists.contains(reference))
            };
            let mut choices = vec![one(&INBOX_NAME.to_owned(), INBOX).marked("▽", palette.muted)];
            let mut folders: Vec<&String> = Vec::new();
            let is_offered = |list: &&List| list.is_active() || asks.lists.contains(&list.reference);
            for list in tasks.lists.iter().filter(is_offered) {
                choices.push(one(&list.reference, &list.title).marked("●", palette.of_list(list)));
                let folder = list.folder.as_ref().filter(|folder| list.is_active() && !folder.is_empty());
                folders.extend(folder.filter(|folder| !folders.contains(folder)));
            }
            let is_gone = |list: &&String| *list != INBOX_NAME && tasks.list(list).is_none();
            let gone = asks.lists.iter().filter(is_gone);
            choices.extend(gone.map(|list| one(list, list).aside("gone").marked("●", palette.muted)));
            let gone = asks.folders.iter().filter(|folder| !folders.contains(folder)).collect::<Vec<_>>();
            let told = std::iter::repeat_n("all its lists", folders.len()).chain(std::iter::repeat("gone"));
            choices.extend(folders.into_iter().chain(gone).zip(told).map(|(folder, told)| {
                let one = choice(folder, Asked::Folder(folder.clone())).marked("▾", palette.muted);
                one.aside(told).current(asks.folders.contains(folder))
            }));
            choices
        })
    }

    fn tags_to_ask_for(&self, asks: &Conditions) -> Vec<Choice> {
        let mut tags: Vec<String> =
            self.0.screen.with(|screen| screen.data.tasks.tags.keys().cloned().collect());
        tags.extend(asks.tags.iter().filter(|tag| !tags.contains(tag)).cloned().collect::<Vec<_>>());
        if tags.is_empty() && asks.tags_match != TagsMatch::None {
            return Vec::new();
        }
        let how = |how: TagsMatch, label: &str| {
            choice(label, Asked::TagsMatch(how)).current(asks.tags_match == how)
        };
        let hows = match asks.tags.len() {
            0 => vec![how(TagsMatch::None, "Without any tag")],
            1 => vec![how(TagsMatch::Any, "Has this tag"), how(TagsMatch::None, "Does not have it")],
            _ => vec![
                how(TagsMatch::Any, "Has one of them"),
                how(TagsMatch::All, "Has all of them"),
                how(TagsMatch::None, "Has none of them"),
            ],
        };
        let one = |tag: &String| {
            choice(&format!("#{tag}"), Asked::Tag(tag.clone())).current(asks.tags.contains(tag))
        };
        tags.iter().map(one).chain(hows).collect()
    }

    pub(super) fn follow_asked(&self, asked: Asked) {
        let draft = self.filter_draft();
        let step = self.0.filter_step.take();
        match asked {
            Asked::Part(part) => self.choose_in_part(part, None),
            Asked::Save => self.save_draft(),
            Asked::StartOver => {
                let saved = draft.reference.as_ref().and_then(|own| self.own_filter(own));
                let asks = saved.map(|saved| saved.asks).unwrap_or_default();
                self.0.filter_draft.replace(Some(Draft { asks, ..draft }));
                self.choose_part_of_a_filter(None);
            }
            asked => {
                let asks = after(draft.asks, &asked);
                self.0.filter_draft.replace(Some(Draft { asks, ..draft }));
                match step {
                    Some(FilterStep::Part(part @ (Part::Words | Part::Repeats | Part::Length))) => {
                        self.choose_part_of_a_filter(Some(part));
                    }
                    Some(FilterStep::Part(part)) => self.choose_in_part(part, Some(asked)),
                    _ => self.choose_part_of_a_filter(None),
                }
            }
        }
    }

    fn save_draft(&self) {
        let Draft { reference, asks } = self.filter_draft();
        if asks.is_empty() {
            self.choose_part_of_a_filter(None);
            self.say(ASKS_FOR_SOMETHING);
            return;
        }
        let Some(reference) = reference else {
            self.open_capture(Typing::Naming(Naming::Filter), "");
            return;
        };
        if self.commit(vec![Change::set("filter", &reference, asks.fields())]).is_some() {
            self.0.filter_draft.take();
            let told = self.0.screen.with(|screen| asks.told(&screen.data.tasks));
            self.say(&format!("Changed: {told}. Press u to undo"));
        }
    }

    pub(super) fn suggested_name_of_draft(&self) -> String {
        let Draft { asks, .. } = self.filter_draft();
        self.0.screen.with(|screen| suggested_name(&asks, screen))
    }

    pub(super) fn name_draft(&self, name: &str) {
        let Draft { asks, .. } = self.filter_draft();
        let name = if name.is_empty() { self.suggested_name_of_draft() } else { name.to_owned() };
        let is_taken = self.0.screen.with(|screen| {
            screen.data.tasks.filters.iter().any(|filter| filter.title.to_lowercase() == name.to_lowercase())
        });
        if is_taken {
            self.complain(&format!("There is a filter {name} already. O goes on with yours"));
            return;
        }
        let new = self.0.screen.with(|screen| new_filter(&name, &asks, &screen.data.tasks));
        let Some((reference, change)) = new else {
            self.complain("A filter needs a name with letters. O goes on with yours");
            return;
        };
        if self.commit(vec![change]).is_some() {
            self.0.filter_draft.take();
            self.0.screen.update(|screen| {
                screen.tasks.select(RowId::List(Filter::Own(reference)), &screen.data);
            });
            self.say(&format!("Your filter {name} is ready. e changes it, dd removes it"));
        }
    }

    pub(super) fn rename_filter(&self, reference: &str, name: &str) {
        let is_taken = |other: &OwnFilter| {
            other.reference != reference && other.title.to_lowercase() == name.to_lowercase()
        };
        if self.0.screen.with(|screen| screen.data.tasks.filters.iter().any(is_taken)) {
            self.complain(&format!("There is a filter {name} already"));
        } else {
            self.commit(vec![Change::set("filter", reference, fields! { "title": name })]);
        }
    }

    pub(super) fn choose_color_of_a_filter(&self, reference: &str) {
        let Some(filter) = self.own_filter(reference) else { return };
        let palette = self.0.screen.with(|screen| screen.palette);
        let choices = LIST_COLORS.iter().zip(palette.lists).map(|(name, color)| {
            let pick = Pick::FilterColor(reference.to_owned(), name);
            let is_current = filter.color.as_deref() == Some(name);
            Choice::new(capitalized(name), pick).marked("●", color).current(is_current)
        });
        self.choose(&format!("Color of {}", filter.title), Vec::new(), choices.collect(), None);
    }

    pub(super) fn color_filter(&self, reference: &str, color: &str) {
        let Some(filter) = self.own_filter(reference) else { return };
        if self.commit(vec![Change::set("filter", reference, fields! { "color": color })]).is_some() {
            self.0.screen.update(|screen| screen.tasks.enter(Column::Lists));
            self.say(&format!("New color for {}", filter.title));
        }
    }

    pub(super) fn remove_filter(&self, reference: &str) {
        let Some(filter) = self.own_filter(reference) else { return };
        if self.commit(vec![Change::drop("filter", reference)]).is_some() {
            self.say(&format!("Removed the filter {}. Its tasks stay. Press u to undo", filter.title));
        }
    }

    pub(super) fn step_filter(&self, reference: &str, by: isize) -> Result<Vec<Change>, String> {
        let end = || "It is at the end already".to_owned();
        let filters: Vec<String> = self
            .0
            .screen
            .with(|screen| screen.data.tasks.filters.iter().map(|filter| filter.reference.clone()).collect());
        let at = filters.iter().position(|one| one == reference).ok_or_else(end)?;
        let beside = at.checked_add_signed(by).and_then(|to| filters.get(to)).ok_or_else(end)?;
        Ok(self.filter_moved(reference, beside, by > 0))
    }

    pub(super) fn filter_moved(&self, own: &str, target: &str, is_after: bool) -> Vec<Change> {
        let order = self.0.screen.with(|screen| {
            let filters = screen.data.tasks.filters.iter();
            let places: Vec<(&str, &str)> =
                filters.map(|filter| (filter.reference.as_str(), filter.order.as_str())).collect();
            beside(&places, own, target, is_after)
        });
        order.map(|order| Change::set("filter", own, fields! { "order": order })).into_iter().collect()
    }

    pub(super) fn filters_after_folder(&self, folder: &str, to: Option<&str>) -> Vec<Change> {
        self.0.screen.with(|screen| folder_changed(&screen.data.tasks, folder, to))
    }

    pub(super) fn drop_on_filter(&self, targets: &[String], reference: &str) {
        let Some(filter) = self.own_filter(reference) else { return };
        let (entries, today) = (self.entries(targets), self.today());
        let mut changes = Vec::new();
        let mut told: Vec<String> = Vec::new();
        for entry in &entries {
            match filter.joining(entry, today) {
                Ok(joined) => {
                    for text in self.0.screen.with(|screen| fields_told(screen, &joined)) {
                        if !told.contains(&text) {
                            told.push(text);
                        }
                    }
                    changes.extend(self.changes_to(entry, joined));
                }
                Err(part) => {
                    let needed = self.0.screen.with(|screen| filter.asks.needed(part, &screen.data.tasks));
                    self.say(&format!("{} takes only tasks {needed}. Nothing changed", filter.title));
                    return;
                }
            }
        }
        if changes.is_empty() {
            self.say(&format!("Already in {}", filter.title));
        } else if self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.unmark());
            let what = super::tasks::told(&entries);
            self.say(&format!("In {} now, {}: {what}. Press u to undo", filter.title, told.join(", ")));
        }
    }

    fn changes_to(&self, entry: &Entry, joined: Fields) -> Vec<Change> {
        let today = self.today();
        let mut fields =
            if joined.contains_key("list") { self.taken_out_of_its_task(entry) } else { Fields::new() };
        fields.extend(joined);
        let mut changes = Vec::new();
        if let Some(day) = super::tasks::day_of(&fields) {
            fields.remove("day");
            fields.remove("month");
            changes.extend(action::move_this_one(entry, day, today));
        }
        if !fields.is_empty() {
            changes.push(Change::set("entry", &entry.reference, fields));
        }
        changes
    }

    pub(super) fn watch_the_filter(&self) -> Option<Watched> {
        self.0.screen.with(|screen| {
            let page = &screen.tasks;
            let filter = page.which.own(&screen.data.tasks).filter(|_| screen.is_on_tasks())?;
            let shown = filter.tasks(&screen.data.tasks, screen.data.today.day);
            let known = screen.data.tasks.all().map(|entry| entry.reference.clone());
            Some(Watched {
                shown: shown.into_iter().map(|entry| entry.reference.clone()).collect(),
                known: known.collect(),
            })
        })
    }

    pub(super) fn tell_what_left_the_filter(&self, before: Option<Watched>, changed: &[String]) {
        let Some(before) = before else { return };
        let note = self.0.screen.with(|screen| {
            let (tasks, today) = (&screen.data.tasks, screen.data.today.day);
            let filter = screen.tasks.which.own(tasks)?;
            let was_expected = |task: &&String| before.shown.contains(*task) || !before.known.contains(*task);
            let is_whole = |entry: &&Entry| entry.state == EntryState::Open && entry.stands_alone();
            let mut left = changed.iter().filter(was_expected).filter_map(|task| {
                let entry = tasks.find(task).filter(is_whole)?;
                filter.missed(entry, today)
            });
            left.next().map(|part| format!("Not shown here, only tasks {}", filter.asks.needed(part, tasks)))
        });
        if let Some(note) = note {
            self.say(&note);
            self.0.filter_note.replace(Some(note));
            let ui = self.clone();
            self.0.app.set_timeout(std::time::Duration::ZERO, move |_| {
                ui.0.filter_note.take();
            });
        }
    }

    pub(super) fn with_filter_note(&self, text: &str) -> String {
        match self.0.filter_note.take() {
            Some(note) => format!("{note}. {text}"),
            None => text.to_owned(),
        }
    }

    pub(super) fn choose_showing(&self, shelf: &Shelf) {
        let title = match shelf {
            Shelf::Smart(filter) => self.0.screen.with(|screen| filter.title(&screen.data.tasks)),
            Shelf::Tags => "Tags".to_owned(),
        };
        let now = self.0.screen.with(|screen| screen.tasks.views.showing(shelf));
        let choice = |label: &str, showing: Showing| {
            Choice::new(label, Pick::Showing(shelf.clone(), showing)).current(now == showing)
        };
        let mut choices = vec![choice("Always show it", Showing::Always)];
        if *shelf != Shelf::Tags {
            choices.push(choice("Only when it is not empty", Showing::WhenNotEmpty));
        }
        choices.push(choice("Hide it", Showing::Never).aside("search still finds it"));
        choices.push(Choice::new("All of them", Pick::Shelves));
        self.choose(&format!("{title}, beside your tasks"), Vec::new(), choices, None);
    }

    pub(super) fn choose_shelf(&self) {
        let choices = self.0.screen.with(|screen| {
            let smart = Filter::SMART.into_iter().map(Shelf::Smart);
            let choice = |shelf: Shelf| {
                let title = match &shelf {
                    Shelf::Smart(filter) => filter.title(&screen.data.tasks),
                    Shelf::Tags => "Tags".to_owned(),
                };
                let told = match screen.tasks.views.showing(&shelf) {
                    Showing::Always => "shown",
                    Showing::WhenNotEmpty => "when not empty",
                    Showing::Never => "hidden",
                };
                Choice::new(title, Pick::Shelf(shelf)).aside(told)
            };
            smart.chain([Shelf::Tags]).map(choice).collect()
        });
        self.choose("What stands beside your tasks", Vec::new(), choices, None);
    }

    pub(super) fn show_shelf(&self, shelf: &Shelf, showing: Showing) {
        self.0.screen.update(|screen| {
            screen.tasks.views.show_beside(shelf, showing);
            screen.tasks.learn(&screen.data);
        });
        self.remember_views();
        let title = match shelf {
            Shelf::Smart(filter) => self.0.screen.with(|screen| filter.title(&screen.data.tasks)),
            Shelf::Tags => "Tags".to_owned(),
        };
        self.say(&match showing {
            Showing::Always => format!("{title}: always shown"),
            Showing::WhenNotEmpty => format!("{title}: shown when not empty"),
            Showing::Never => format!("{title}: hidden. Find it with / and dd shows it again"),
        });
    }
}
