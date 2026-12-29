use jiff::Timestamp;
use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::action::as_meant;
use life_core::brief::{self, Brief};
use life_core::capture::{Known, Target, parse, parse_into};
use life_core::exchange;
use life_core::lists::drop_list;
use life_core::need::NeedType;
use life_core::project::{Project, Stage, attach, put_in_stage, put_to_wait, tasks_by_step};
use life_core::tasks::new_list;
use life_core::text::length_text;
use life_core::{Author, Change, Fields, Snapshot, Store, fields};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 29);

thread_local! {
    static CLOCK: Cell<Date> = const { Cell::new(TODAY) };
}

fn now() -> Timestamp {
    CLOCK.get().at(12, 0, 0, 0).to_zoned(jiff::tz::TimeZone::system()).unwrap().timestamp()
}

struct Desk {
    folder: TempDir,
    store: Store,
}

impl Desk {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(now);
        Self { folder, store }
    }

    fn save_on(&mut self, day: Date, changes: Vec<Change>) {
        CLOCK.set(day);
        self.store.commit(Author::Me, changes).unwrap();
        CLOCK.set(TODAY);
    }

    fn save(&mut self, changes: Vec<Change>) {
        self.save_on(TODAY, changes);
    }

    fn refused(&mut self, change: Change) -> String {
        let changes = as_meant(&self.store, vec![change], TODAY);
        self.store.commit(Author::Me, changes).unwrap_err().to_string()
    }

    fn seen(&self) -> Snapshot {
        Snapshot::of(&self.store, TODAY, TODAY)
    }

    fn project(&self, list: &str) -> Project {
        self.seen().projects.get(list).unwrap().clone()
    }

    fn type_line(&mut self, line: &str) {
        let known = self.seen().known;
        let changes = parse(line, TODAY, &known).unwrap().changes;
        self.save(changes);
    }
}

fn task(text: &str, list: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": text, "state": "open", "list": list };
    fields.extend(more);
    Change::set("entry", text, fields)
}

fn dated(text: &str, day: &str) -> Change {
    task(text, "site", fields! { "day": day })
}

#[test]
fn a_list_without_a_stage_is_active_with_files_and_tasks_and_writes_nothing() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[]), attach("site", "~/Site")]);
    let project = desk.project("site");
    assert_eq!((project.state, project.state_is_assumed), (Some(Stage::Idea), true));
    desk.save(vec![task("Draft", "site", fields! { "state": "done" })]);
    let project = desk.project("site");
    assert_eq!((project.state, project.since), (Some(Stage::Active), None));
    assert_eq!(desk.store.records("project").count(), 0);
}

#[test]
fn a_plain_list_is_not_on_the_board() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Groceries", &[]), task("Milk", "groceries", fields! {})]);
    assert_eq!(desk.project("groceries").state, None);
    desk.save(vec![put_in_stage("groceries", Stage::Idea)]);
    let project = desk.project("groceries");
    assert_eq!((project.state, project.since), (Some(Stage::Idea), Some(TODAY)));
}

#[test]
fn the_next_step_is_the_main_task_then_what_is_near_then_what_has_no_day() {
    let mut desk = Desk::new();
    desk.save(vec![
        new_list("Site", &[]),
        dated("Renew", "2027-01-07"),
        task("Fonts", "site", fields! {}),
        task("Colors", "site", fields! { "priority": "high" }),
        task("Spring", "site", fields! { "month": "2027-03" }),
        task("Invoice", "site", fields! { "day": "2026-12-29", "priority": "high" }),
        dated("Photos", "2027-01-05"),
        task("Pricing", "site", fields! { "day": "2026-12-29", "top": true }),
        dated("Late", "2026-12-20"),
    ]);
    let seen = desk.seen();
    let order: Vec<&str> =
        tasks_by_step(&seen.tasks, "site", TODAY).iter().map(|task| task.text.as_str()).collect();
    assert_eq!(order, ["Pricing", "Late", "Invoice", "Photos", "Colors", "Fonts", "Renew", "Spring"]);
    assert_eq!(desk.project("site").next_step.as_deref(), Some("Pricing"));
    assert_eq!(desk.project("site").nearest_date, Some(date(2026, 12, 20)));
}

#[test]
fn a_repeating_task_is_a_step_only_when_nothing_else_is_there() {
    let mut desk = Desk::new();
    let stats = task("Stats", "site", fields! { "day": "2026-12-29", "repeat": "every week" });
    desk.save(vec![new_list("Site", &[]), stats, dated("Renew", "2027-03-07")]);
    assert_eq!(desk.project("site").next_step.as_deref(), Some("Renew"));
    desk.save(vec![Change::set("entry", "Renew", fields! { "state": "done" })]);
    let project = desk.project("site");
    assert_eq!(project.next_step.as_deref(), Some("Stats"));
    assert_eq!((project.tasks_done, project.tasks_to_finish), (1, 1));
}

fn full_desk() -> Desk {
    let mut desk = Desk::new();
    let note = |text: &str, day: &str, tags: &[&str]| {
        let fields = fields! {
            "type": "note", "text": text, "state": "open", "day": day, "list": "site", "tags": tags,
        };
        Change::create("entry", fields)
    };
    let mut changes = vec![
        new_list("Site", &[]),
        attach("site", "~/Site"),
        task(
            "Pricing",
            "site",
            fields! {
                "day": "2026-12-29", "top": true, "priority": "high", "minutes": 90, "details": "Three plans\n## Not a heading",
            },
        ),
        task(
            "Letter",
            "site",
            fields! { "day": "2027-01-01", "last_day": "2027-01-03", "tags": ["writing"], "details": "Hidden words" },
        ),
        Change::create("focus", fields! { "day": "2026-12-28", "minutes": 25, "entry": "Pricing" }),
        Change::create("focus", fields! { "day": "2026-12-29", "minutes": 25, "entry": "Pricing" }),
        note("One page first", "2026-12-18", &["decision"]),
        note("Olga makes the photos", "2026-12-10", &["fact"]),
        note("A calm idea", "2026-12-11", &[]),
        Change::set(
            "entry",
            "Headline",
            fields! { "type": "task", "text": "Headline", "state": "done", "parent": "Pricing" },
        ),
    ];
    changes.push(Change::create("entry", fields! {
        "type": "event", "text": "Call Olga", "state": "open", "day": "2027-01-05", "time": "10:00", "list": "site",
    }));
    desk.save(changes);
    desk.save(vec![put_to_wait("site", "the photos", date(2027, 1, 8))]);
    desk.save(vec![Change::set(
        "project",
        "site",
        fields! { "purpose": "Sell more.\n# Big words\n- a list" },
    )]);
    desk
}

fn brief(desk: &Desk, which: &str) -> Brief {
    brief::read(&desk.seen(), Some(which)).unwrap()
}

fn every_fact(value: &Value, name: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in
                fields.iter().filter(|(name, _)| !matches!(name.as_str(), "left_out" | "form"))
            {
                every_fact(value, name, found);
            }
        }
        Value::Array(values) => values.iter().for_each(|value| every_fact(value, name, found)),
        Value::String(text) if name != "next_step" => {
            found.extend(text.lines().map(|line| line.trim().to_owned()))
        }
        Value::Number(minutes) if name.contains("minutes") => {
            found.push(length_text(minutes.as_u64().unwrap() as u32));
        }
        Value::Number(count) if name.starts_with("tasks") => found.push(count.to_string()),
        _ => {}
    }
}

#[test]
fn the_brief_and_its_json_hold_the_same_facts() {
    let desk = full_desk();
    for which in ["site", "site all"] {
        let brief = brief(&desk, which);
        let text = brief.markdown();
        let mut facts = Vec::new();
        every_fact(&serde_json::to_value(&brief).unwrap(), "", &mut facts);
        assert!(facts.len() > 30, "{facts:?}");
        for fact in facts.into_iter().filter(|fact| fact != "site/~/Site") {
            assert!(text.contains(&fact), "{fact} is missing in\n{text}");
        }
    }
}

#[test]
fn a_title_with_markdown_cannot_make_a_heading() {
    let mut desk = full_desk();
    desk.save(vec![
        Change::set("list", "site", fields! { "title": "# Site" }),
        Change::set("entry", "Letter", fields! { "text": "## Decisions" }),
    ]);
    let text = brief(&desk, "site all").markdown();
    let headings: Vec<&str> = text.lines().filter(|line| line.trim_start().starts_with('#')).collect();
    assert_eq!(
        headings,
        [
            "# # Site",
            "## Open tasks, 2",
            "## Events",
            "## Decisions",
            "## Facts",
            "## Notes",
            "## Last 14 days",
            "## Files, paths only",
        ]
    );
    assert!(text.contains("\n> # Big words\n") && text.contains("\n  > ## Not a heading\n"), "{text}");
}

#[test]
fn the_brief_says_what_it_left_out_and_all_leaves_out_only_old_done_tasks() {
    let mut desk = full_desk();
    let done = |at: usize| {
        let day = date(2026, 12, 1).saturating_sub((at as i64).days());
        task(&format!("Old {at}"), "site", fields! { "state": "done", "day": day })
    };
    desk.save(
        (0..120).map(done).chain((0..30).map(|at| task(&format!("Open {at}"), "site", fields! {}))).collect(),
    );
    let usual = brief(&desk, "site");
    assert_eq!((usual.open_tasks.len(), usual.left_out.open_tasks, usual.left_out.done_tasks), (12, 20, 120));
    assert_eq!(usual.left_out.details, 1);
    let text = usual.markdown();
    assert!(text.contains("Left out: 20 open tasks, 1 text of details,"), "{text}");
    assert!(text.contains("120 done tasks. To read it: life show project site all"), "{text}");
    assert!(!text.contains("Hidden words"));
    let whole = brief(&desk, "site all");
    assert_eq!((whole.open_tasks.len(), whole.done_tasks.len()), (32, 100));
    assert!(whole.markdown().ends_with("Left out: 20 done tasks. To read it: life show tasks ~site done\n"));
}

#[test]
fn a_project_is_found_by_its_whole_name_and_an_unknown_one_tells_the_names() {
    let mut desk = full_desk();
    desk.save(vec![new_list("Milk", &[]), new_list("Site all", &[]), put_in_stage("site-all", Stage::Idea)]);
    assert_eq!(brief(&desk, "SITE").reference, "site");
    assert_eq!(brief(&desk, "site all").reference, "site-all");
    assert_eq!(brief(&desk, "site all all").reference, "site-all");
    let seen = desk.seen();
    let refused = |which: Option<&str>| brief::read(&seen, which).unwrap_err();
    assert_eq!(refused(Some("stie")), "there is no project \"stie\": use one of Site, Site all");
    assert_eq!(refused(None), "show project needs a name: one of Site, Site all");
}

#[test]
fn one_list_of_tasks_leaves_out_what_is_done_and_tells_how_much() {
    let mut desk = Desk::new();
    desk.save(vec![
        new_list("Site", &[]),
        task("Draft", "site", fields! {}),
        task("Old", "site", fields! { "state": "done" }),
    ]);
    let seen = desk.seen();
    let shown = |which: &str| exchange::show(&seen, "tasks", Some(which)).unwrap();
    let texts = |shown: &Value| {
        let groups = shown["groups"].as_array().unwrap().iter();
        let tasks = groups.flat_map(|group| group["tasks"].as_array().unwrap());
        tasks.map(|task| task["text"].as_str().unwrap().to_owned()).collect::<Vec<_>>().join(" ")
    };
    let usual = shown("~site");
    assert_eq!((texts(&usual), &usual["left_out"]["done"]), ("Draft".to_owned(), &json!(1)));
    assert_eq!(usual["left_out"]["more"], "life show tasks ~site done");
    assert_eq!(texts(&shown("~site done")), "Old");
    assert_eq!(texts(&shown("~site all")), "Draft Old");
    assert!(shown("~site all").get("left_out").is_none());
    assert!(exchange::show(&seen, "tasks", Some("~nothing done")).is_err());
}

fn quiet_desk() -> Desk {
    let mut desk = Desk::new();
    desk.save_on(
        date(2026, 12, 1),
        vec![new_list("Site", &[]), put_in_stage("site", Stage::Active), task("Draft", "site", fields! {})],
    );
    desk
}

#[test]
fn quiet_days_count_from_the_last_task_focus_note_or_file() {
    let mut desk = quiet_desk();
    assert_eq!((desk.project("site").quiet_days, desk.project("site").is_quiet()), (28, true));
    desk.save_on(date(2026, 12, 5), vec![Change::set("entry", "Draft", fields! { "minutes": 30 })]);
    assert_eq!(desk.project("site").quiet_days, 24);
    let note =
        fields! { "type": "note", "text": "Idea", "state": "open", "day": "2026-12-08", "list": "site" };
    desk.save_on(date(2026, 12, 8), vec![Change::create("entry", note)]);
    assert_eq!(desk.project("site").quiet_days, 21);
    desk.save_on(date(2026, 12, 12), vec![attach("site", "~/Site")]);
    assert_eq!(desk.project("site").quiet_days, 17);
    let focus = fields! { "day": "2026-12-15", "minutes": 25, "entry": "Draft" };
    desk.save_on(date(2026, 12, 20), vec![Change::create("focus", focus)]);
    assert_eq!(desk.project("site").quiet_days, 14);
    let project = desk.project("site");
    assert!(project.is_quiet());
    desk.save_on(date(2026, 12, 23), vec![put_in_stage("site", Stage::Active)]);
    assert_eq!((desk.project("site").quiet_days, desk.project("site").is_quiet()), (6, false));
}

#[test]
fn a_planned_step_or_a_waiting_date_ends_the_quiet() {
    let mut desk = quiet_desk();
    desk.save_on(date(2026, 12, 2), vec![Change::set("entry", "Draft", fields! { "day": "2027-01-04" })]);
    assert!(!desk.project("site").is_quiet());
    desk.save_on(date(2026, 12, 2), vec![Change::set("entry", "Draft", fields! { "day": "2026-12-20" })]);
    assert!(desk.project("site").is_quiet());
    desk.save_on(date(2026, 12, 3), vec![put_to_wait("site", "their answer", date(2027, 1, 8))]);
    assert!(!desk.project("site").is_quiet());
}

#[test]
fn coloring_a_list_is_not_work_on_it() {
    let mut desk = quiet_desk();
    desk.save(vec![Change::set("list", "site", fields! { "color": "red", "title": "Website" })]);
    assert_eq!(desk.project("site").quiet_days, 28);
}

#[test]
fn waiting_needs_a_reason_and_a_day_and_leaving_it_clears_both() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[])]);
    let set = |fields: Fields| Change::set("project", "site", fields);
    let refused = desk.refused(set(fields! { "state": "waiting" }));
    assert!(refused.contains("waiting needs \"waiting_for\" and \"ask_on\""), "{refused}");
    let refused = desk.refused(set(fields! { "state": "active", "ask_on": "2027-01-08" }));
    assert!(refused.contains("need the state waiting"), "{refused}");
    let wait = fields! { "state": "waiting", "waiting_for": "their answer", "ask_on": "2027-01-08" };
    let changes = as_meant(&desk.store, vec![set(wait)], TODAY);
    desk.save(changes);
    assert_eq!(desk.project("site").waiting_for.as_deref(), Some("their answer"));
    let changes = as_meant(&desk.store, vec![set(fields! { "state": "done" })], TODAY);
    desk.save(changes);
    let project = desk.project("site");
    assert_eq!((project.state, project.waiting_for, project.ask_on), (Some(Stage::Done), None, None));
}

#[test]
fn refusals_tell_where_the_stage_is_and_which_projects_there_are() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[]), new_list("Bank loan", &[])]);
    let hint = "the stage is in the project record, like life set project site state=";
    let refused = desk.refused(Change::set("list", "site", fields! { "stage": "active" }));
    assert!(refused.contains("list has no field \"stage\"") && refused.contains(hint), "{refused}");
    let refused = desk.refused(Change::set("list", "site", fields! { "state": "waiting" }));
    assert!(refused.contains(&format!("{hint}waiting")), "{refused}");
    let refused = desk.refused(Change::set("project", "stie", fields! { "state": "idea" }));
    assert!(refused.contains("there is no project \"stie\": use one of bank-loan, site"), "{refused}");
}

#[test]
fn two_devices_that_move_a_project_agree_on_the_whole_move() {
    let mut desk = Desk::new();
    desk.save_on(date(2026, 12, 1), vec![new_list("Site", &[]), put_in_stage("site", Stage::Active)]);
    let other = tempfile::tempdir().unwrap();
    let copy = |from: &TempDir, to: &TempDir, device: &str| {
        let folder = to.path().join("events").join(device);
        fs::create_dir_all(&folder).unwrap();
        for log in fs::read_dir(from.path().join("events").join(device)).unwrap() {
            let log = log.unwrap();
            fs::copy(log.path(), folder.join(log.file_name())).unwrap();
        }
    };
    copy(&desk.folder, &other, "desktop");
    let mut phone = Store::open(other.path(), "phone").unwrap().with_clock(now);
    CLOCK.set(date(2026, 12, 3));
    phone.commit(Author::Me, vec![put_in_stage("site", Stage::Done)]).unwrap();
    desk.save_on(date(2026, 12, 2), vec![put_to_wait("site", "their answer", date(2027, 1, 8))]);
    copy(&other, &desk.folder, "phone");
    copy(&desk.folder, &other, "desktop");
    desk.store.refresh().unwrap();
    phone.refresh().unwrap();
    let project = desk.project("site");
    assert_eq!((project.state, &project.waiting_for, project.ask_on), (Some(Stage::Done), &None, None));
    assert_eq!(Snapshot::of(&phone, TODAY, TODAY).projects.get("site"), Some(&project));
}

#[test]
fn a_dropped_list_takes_its_project_along_and_undo_brings_both_back() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[])]);
    desk.save(vec![put_to_wait("site", "their answer", date(2027, 1, 8))]);
    let changes = drop_list(&desk.store, "site");
    desk.save(changes);
    assert_eq!((desk.store.records("project").count(), desk.seen().projects.all.len()), (0, 0));
    desk.store.undo(Author::Me).unwrap();
    assert_eq!(desk.project("site").waiting_for.as_deref(), Some("their answer"));
    let undone = desk.store.undo(Author::Me).unwrap().unwrap();
    assert_eq!((undone.kind.as_str(), undone.text.as_str()), ("project", "Site"));
}

#[test]
fn a_project_made_again_does_not_remember_its_old_purpose() {
    let mut desk = Desk::new();
    desk.type_line("project Site");
    desk.save(vec![Change::set("project", "site", fields! { "purpose": "Sell more" })]);
    assert_eq!(desk.project("site").purpose.as_deref(), Some("Sell more"));
    let changes = drop_list(&desk.store, "site");
    desk.save(changes);
    desk.type_line("project Site");
    let project = desk.project("site");
    assert_eq!((project.state, project.purpose), (Some(Stage::Active), None));
}

#[test]
fn a_waiting_project_needs_you_from_its_day_on() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Bank loan", &[])]);
    let asked = |desk: &mut Desk, day: Date| {
        desk.save(vec![put_to_wait("bank-loan", "their answer", day)]);
        let needs = desk.seen().needs;
        needs.into_iter().filter(|need| need.need_type == NeedType::Ask).map(|need| need.text).next()
    };
    assert_eq!(asked(&mut desk, date(2026, 12, 30)), None);
    assert_eq!(asked(&mut desk, TODAY).as_deref(), Some("Bank loan waits for their answer, ask again today"));
    assert_eq!(
        asked(&mut desk, date(2026, 12, 26)).as_deref(),
        Some("Bank loan waits for their answer, ask again, 3 days late")
    );
}

fn field<'a>(change: &'a Change, name: &str) -> Option<&'a serde_json::Value> {
    let Change::Set { fields, .. } = change else { return None };
    fields.get(name)
}

#[test]
fn a_note_goes_to_a_list_that_exists_and_stays_as_typed_otherwise() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[]), new_list("Shop", &[])]);
    let known: Known = desk.seen().known;
    let note = parse("- One page first ~site #decision", TODAY, &known).unwrap();
    let change = &note.changes[0];
    assert_eq!(field(change, "text").unwrap(), "One page first");
    assert_eq!(
        (field(change, "list").unwrap(), field(change, "tags").unwrap()[0].as_str()),
        (&"site".into(), Some("decision"))
    );
    assert_eq!(note.summary, "One page first, in Site, #decision");
    for typed in ["About ~7 people #later", "Ask ~nobody #decision", "Just #one word"] {
        let note = parse(&format!("- {typed}"), TODAY, &known).unwrap();
        assert_eq!(field(&note.changes[0], "text").unwrap(), typed);
        assert_eq!(field(&note.changes[0], "list"), None);
    }
    let on_projects = Target { list: Some("shop".to_owned()), is_about_projects: true, ..Target::default() };
    let note = parse_into("- Olga makes the photos #fact", &on_projects, TODAY, &known).unwrap();
    assert_eq!(field(&note.changes[0], "list").unwrap(), "shop");
    assert_eq!(field(&note.changes[0], "text").unwrap(), "Olga makes the photos");
    let note = parse_into("- For the other ~site", &on_projects, TODAY, &known).unwrap();
    assert_eq!(field(&note.changes[0], "list").unwrap(), "site");
}

#[test]
fn project_garden_never_resets_a_stage() {
    let mut desk = Desk::new();
    desk.type_line("project Garden");
    assert_eq!(desk.project("garden").state, Some(Stage::Active));
    desk.save(vec![put_in_stage("garden", Stage::Done)]);
    desk.type_line("project Garden ~/Garden");
    let project = desk.project("garden");
    assert_eq!((project.state, project.attachments.len()), (Some(Stage::Done), 1));
    let known = desk.seen().known;
    let in_idea = Target { stage: Some(Stage::Idea), ..Target::default() };
    let made = parse_into("project Podcast", &in_idea, TODAY, &known).unwrap();
    desk.save(made.changes);
    assert_eq!(desk.project("podcast").state, Some(Stage::Idea));
}

#[test]
fn hours_of_a_project_are_those_of_this_week() {
    let mut desk = Desk::new();
    let focus = |day: &str, minutes: u32, entry: &str| {
        Change::create("focus", fields! { "day": day, "minutes": minutes, "entry": entry })
    };
    desk.save(vec![
        new_list("Site", &[]),
        new_list("Shop", &[]),
        task("Draft", "site", fields! {}),
        task("Shelf", "shop", fields! {}),
        focus("2026-12-27", 100, "Draft"),
        focus("2026-12-28", 25, "Draft"),
        focus("2026-12-29", 25, "Draft"),
        focus("2026-12-29", 60, "Shelf"),
    ]);
    let minutes = |desk: &Desk| {
        let project = desk.project("site");
        (project.focus_minutes_this_week, project.focus_minutes_in_all)
    };
    assert_eq!(minutes(&desk), (50, 150));
    desk.save(vec![Change::set("entry", "Shelf", fields! { "list": "site" })]);
    assert_eq!(minutes(&desk), (110, 210), "a task that moves takes its time along");
}

#[test]
fn cards_stand_by_list_by_the_day_to_ask_and_by_the_day_they_were_finished() {
    let mut desk = Desk::new();
    let lists = ["A", "B", "C", "D"].map(|title| new_list(title, &[])).to_vec();
    desk.save_on(date(2026, 12, 1), lists);
    let titles = |desk: &Desk, stage: Stage| {
        let projects = desk.seen().projects;
        projects.in_stage(Some(stage)).iter().map(|project| project.title.clone()).collect::<String>()
    };
    desk.save(vec![attach("c", "~/C"), put_in_stage("c", Stage::Active), put_in_stage("a", Stage::Active)]);
    assert_eq!(titles(&desk, Stage::Active), "AC");
    desk.save(vec![put_to_wait("a", "x", date(2027, 1, 9)), put_to_wait("c", "x", date(2027, 1, 3))]);
    assert_eq!(titles(&desk, Stage::Waiting), "CA");
    let mut desk = Desk::new();
    desk.save_on(date(2026, 12, 1), vec![new_list("B", &[]), new_list("D", &[])]);
    desk.save_on(date(2026, 12, 10), vec![put_in_stage("b", Stage::Done)]);
    desk.save_on(date(2026, 12, 12), vec![put_in_stage("d", Stage::Done)]);
    assert_eq!(titles(&desk, Stage::Done), "DB");
}
