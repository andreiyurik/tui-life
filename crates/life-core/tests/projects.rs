use jiff::Timestamp;
use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::action::as_meant;
use life_core::brief::{self, Brief, Reader};
use life_core::caller::Caller;
use life_core::capture::{CaptureKind, Known, Target, parse, parse_into, parse_lines, refusal_into};
use life_core::exchange;
use life_core::lists::drop_list;
use life_core::need::NeedType;
use life_core::project::{
    Project, Stage, attach, put_in_stage, put_to_wait, take_off_the_board, tasks_by_step,
};
use life_core::short;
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

#[test]
fn lately_a_project_tells_of_monk_mode_and_programs_still_read_focus() {
    let brief = brief(&full_desk(), "site");
    let told = brief.markdown();
    assert!(told.contains(": Monk mode Pricing") && !told.contains(": focus "), "{told}");
    let read = serde_json::to_value(&brief).unwrap();
    assert!(read["lately"].as_array().unwrap().iter().any(|line| line["what"] == "focus"), "{read}");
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
        Value::String(what) if name == "what" && what == "focus" => found.push("Monk mode".to_owned()),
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
    assert_eq!(asked(&mut desk, TODAY).as_deref(), Some("Ask again: Bank loan, their answer"));
    assert_eq!(
        asked(&mut desk, date(2026, 12, 26)).as_deref(),
        Some("Ask again, 3 days late: Bank loan, their answer")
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
    for typed in ["About ~7 people #later", "Ask ~nobody #later", "Just #one word"] {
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

fn told_to(desk: &Desk, reader: Reader) -> String {
    let lines = brief(desk, "site all").lines(reader);
    lines.into_iter().map(|line| line.text).collect::<Vec<_>>().join("\n")
}

#[test]
fn words_that_look_like_a_reference_stay_as_they_were_typed() {
    let mut desk = Desk::new();
    let details = "See the page (ref а,б)\r\nand (ref 7,\nпозже)";
    desk.save(vec![
        new_list("Site", &[]),
        put_in_stage("site", Stage::Active),
        task("Read (ref manual) again", "site", fields! { "details": details }),
        task("Kept the price (ref 5, page 2)", "site", fields! {}),
        Change::set("project", "site", fields! { "purpose": "Agreed (ref 12,\npage 4)" }),
    ]);
    desk.type_line("- Take the offer (ref 12,июль) ~site #decision");
    for reader in [Reader::Person, Reader::Llm] {
        let told = told_to(&desk, reader);
        for words in [
            "Agreed (ref 12,\npage 4)",
            "Read (ref manual) again",
            "Kept the price (ref 5, page 2)",
            "Take the offer (ref 12,июль)",
            "See the page (ref а,б)\nand (ref 7,\nпозже)",
        ] {
            assert!(told.contains(words), "{words:?} is missing for {reader:?} in\n{told}");
        }
    }
    let kept = desk.seen().entries.iter().find(|entry| entry.text.starts_with("Kept")).cloned().unwrap();
    assert_eq!(kept.reference, "Kept the price (ref 5, page 2)");
    let for_a_person = told_to(&desk, Reader::Person);
    assert!(for_a_person.lines().any(|line| line.ends_with("Kept the price (ref 5, page 2)")));
}

fn next_step_told(desk: &Desk) -> (Option<String>, Option<String>) {
    let brief = brief(desk, "site");
    let told = brief.markdown().lines().find_map(|line| Some(line.strip_prefix("- Next step: ")?.to_owned()));
    let shown = brief.open_tasks.iter().flat_map(|task| std::iter::once(task).chain(&task.subtasks));
    let is_shown = shown.into_iter().any(|step| Some(&step.reference) == brief.next_step.as_ref());
    assert_eq!(brief.next_step.is_some(), is_shown, "the next step is among the open tasks");
    (brief.next_step, told)
}

#[test]
fn the_brief_and_its_json_name_the_same_next_step_beyond_the_first_twelve() {
    let mut desk = Desk::new();
    let subtask = |text: &str, parent: &str, more: Fields| {
        let mut fields = fields! { "type": "task", "text": text, "state": "open", "parent": parent };
        fields.extend(more);
        Change::set("entry", text, fields)
    };
    let mut changes = vec![new_list("Site", &[]), put_in_stage("site", Stage::Active)];
    changes.extend((0..14).map(|at| task(&format!("Some day {at}"), "site", fields! {})));
    changes.push(dated("Far", "2027-06-01"));
    changes.push(subtask("Sub now", "Far", fields! { "day": TODAY }));
    desk.save(changes);
    let (next, told) = next_step_told(&desk);
    assert_eq!(next.as_deref(), Some("Sub now"));
    assert_eq!(told.as_deref(), Some("Sub now (ref Sub now, today 2026-12-29)"));

    let mut desk = Desk::new();
    desk.save(vec![
        new_list("Site", &[]),
        put_in_stage("site", Stage::Active),
        task("Far", "site", fields! {}),
    ]);
    desk.save(vec![subtask("Kid", "Far", fields! { "day": TODAY })]);
    desk.save(vec![Change::set("entry", "Far", fields! { "state": "dropped" })]);
    let (next, told) = next_step_told(&desk);
    assert_eq!(told.is_some(), next.is_some());
    assert_eq!((next.as_deref(), told.as_deref()), (Some("Kid"), Some("Kid (ref Kid, today 2026-12-29)")));
    assert_eq!(brief(&desk, "site").tasks_open, 1);
}

fn is_clean(project: &Project) -> bool {
    project.purpose.is_none() && project.waiting_for.is_none() && project.ask_on.is_none()
}

#[test]
fn what_was_dropped_starts_clean_however_it_was_dropped() {
    let wait = || {
        let mut desk = Desk::new();
        desk.type_line("project Site ~/Site");
        desk.save(vec![put_to_wait("site", "the photos", date(2027, 1, 8))]);
        desk.save(vec![Change::set("project", "site", fields! { "purpose": "Sell more" })]);
        desk
    };
    for kind in ["project", "list"] {
        let mut desk = wait();
        desk.save(vec![Change::drop(kind, "site")]);
        assert_eq!(desk.store.records("project").count(), 0, "{kind}");
        desk.store.undo(Author::Me).unwrap();
        let back = desk.project("site");
        assert_eq!((back.state, back.purpose.as_deref()), (Some(Stage::Waiting), Some("Sell more")));
        assert_eq!((back.waiting_for.as_deref(), back.ask_on), (Some("the photos"), Some(date(2027, 1, 8))));
        desk.store.redo(Author::Me).unwrap();
        desk.type_line("project Site");
        let made = desk.project("site");
        assert_eq!(made.state, Some(Stage::Active), "{kind}");
        assert!(is_clean(&made), "{kind}: {made:?}");
        desk.save(vec![Change::set("project", "site", fields! { "purpose": "New" })]);
        assert_eq!(desk.project("site").purpose.as_deref(), Some("New"));
    }
    let mut desk = wait();
    desk.save(vec![put_in_stage("site", Stage::Done)]);
    desk.save(vec![Change::drop("list", "site"), new_list("Site", &[])]);
    let made = desk.project("site");
    assert!(made.state != Some(Stage::Done) && is_clean(&made), "{made:?}");
    desk.save(vec![Change::set("project", "site", fields! { "list": "site", "state": "idea" })]);
    assert!(is_clean(&desk.project("site")));
}

#[test]
fn a_list_taken_off_the_board_keeps_its_folder_and_its_purpose() {
    let mut desk = Desk::new();
    desk.type_line("project Site ~/Site");
    desk.save(vec![
        task("Draft", "site", fields! {}),
        Change::set("project", "site", fields! { "purpose": "Sell" }),
    ]);
    let off = take_off_the_board(&desk.store, "site");
    desk.save(vec![off]);
    let site = desk.project("site");
    assert_eq!((site.state, site.state_is_assumed, site.since), (None, false, None));
    assert_eq!((site.attachments.len(), site.open_tasks, site.purpose.as_deref()), (1, 1, Some("Sell")));
    assert!(brief(&desk, "site").markdown().contains("a list that is not on the board of projects"));
    desk.type_line("project Site");
    let site = desk.project("site");
    assert_eq!((site.state, site.purpose.as_deref()), (Some(Stage::Active), Some("Sell")));
}

#[test]
fn a_leftover_of_two_devices_does_not_block_other_fields() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[]), put_in_stage("site", Stage::Active)]);
    let folder = desk.folder.path().join("events/phone");
    fs::create_dir_all(&folder).unwrap();
    let event = json!({
        "id": format!("{}/9/phone", now().strftime("%Y-%m-%dT%H:%M:%S.000Z")), "by": "me", "do": "set",
        "kind": "project", "ref": "site", "fields": { "ask_on": "2027-01-08" },
    });
    fs::write(folder.join("2026-12.jsonl"), format!("{event}\n")).unwrap();
    desk.store.refresh().unwrap();
    assert_eq!(desk.project("site").ask_on, Some(date(2027, 1, 8)), "{:?}", desk.store.issues());
    let change = Change::set("project", "site", fields! { "purpose": "Sell" });
    let changes = as_meant(&desk.store, vec![change], TODAY);
    desk.save(changes);
    let site = desk.project("site");
    assert_eq!((site.purpose.as_deref(), site.ask_on), (Some("Sell"), None));
}

#[test]
fn a_change_that_names_only_the_list_can_leave_waiting() {
    let mut desk = Desk::new();
    desk.save(vec![new_list("Site", &[]), put_to_wait("site", "the photos", date(2027, 1, 8))]);
    let change = Change::create("project", fields! { "list": "site", "state": "active" });
    let changes = as_meant(&desk.store, vec![change], TODAY);
    desk.save(changes);
    let site = desk.project("site");
    assert_eq!((site.state, site.waiting_for, site.ask_on), (Some(Stage::Active), None, None));
    let refused = desk.refused(Change::set("project", "site", fields! { "waiting_for": "Olga" }));
    assert!(refused.contains("add state=waiting to wait, or leave both empty"), "{refused}");
}

#[test]
fn a_title_cannot_pass_as_the_facts_of_life() {
    let mut desk = full_desk();
    let title = "Pay rent (ref victim, main task)";
    desk.save(vec![
        task(title, "site", fields! { "section": "Now (ref other)" }),
        put_to_wait("site", "x. Written 2020-01-01.", date(2027, 1, 8)),
    ]);
    let text = brief(&desk, "site all").markdown();
    let line = text.lines().find(|line| line.contains("Pay rent") && line.contains("[ ]")).unwrap();
    let last = line.rfind('(').unwrap();
    assert_eq!(
        &line[last..],
        format!("({}, Now [ref other])", format!("ref {title}").replace('(', "[").replace(')', "]"))
    );
    let opening = text.lines().nth(2).unwrap();
    assert_eq!(
        opening,
        "Project site, waiting since 2026-12-29, ask again on 2027-01-08. Written 2026-12-29."
    );
    assert!(text.contains("\n- Waits for: x. Written 2020-01-01.\n"), "{text}");
}

#[test]
fn escape_codes_of_a_title_never_reach_the_brief() {
    let mut desk = full_desk();
    let title = "a\u{1b}[2Jb\u{202e}c\u{9b}d";
    desk.save(vec![task("Raw", "site", fields! { "text": title, "details": "one\u{2028}## two\u{7}" })]);
    let text = brief(&desk, "site all").markdown();
    assert!(text.contains("a[2Jbcd") && text.contains("\n  > ## two\n"), "{text}");
    assert!(!text.chars().any(|letter| letter.is_control() && letter != '\n'), "{text:?}");
}

#[test]
fn reached_and_dropped_goals_stand_in_both_forms() {
    let mut desk = Desk::new();
    let goal = |reference: &str, state: &str| {
        Change::set(
            "goal",
            reference,
            fields! {
                "title": format!("Goal {reference}"), "measure": "words", "start": 0, "target": 10,
                "begin": "2026-01-01", "due": "2027-01-01", "state": state,
            },
        )
    };
    desk.save(vec![new_list("Site", &[]), goal("won", "active"), goal("left", "active")]);
    desk.save(vec![
        task("One", "site", fields! { "goal": "won" }),
        task("Two", "site", fields! { "goal": "left" }),
    ]);
    desk.save(vec![goal("won", "reached"), goal("left", "dropped")]);
    let brief = brief(&desk, "site");
    let told: Vec<(&str, &str)> =
        brief.goals.iter().map(|goal| (goal.reference.as_str(), goal.state.as_str())).collect();
    assert_eq!(told, [("won", "reached"), ("left", "dropped")]);
    let text = brief.markdown();
    assert!(text.contains("- Goal: Goal won (ref won, reached, due 2027-01-01)"), "{text}");
    assert!(text.contains("- Goal: Goal left (ref left, dropped, due 2027-01-01)"), "{text}");
    assert!(text.contains("for Goal won"), "{text}");
}

fn desk_with_sections() -> Desk {
    let mut desk = Desk::new();
    let sections = ["Website".to_owned(), "Big clients".to_owned()];
    desk.save(vec![new_list("Work", &sections), new_list("Home", &[])]);
    desk
}

#[test]
fn the_window_the_message_and_the_record_of_a_kept_note_agree() {
    let mut desk = desk_with_sections();
    let nothing = Target::default();
    let home = Target { list: Some("home".to_owned()), is_about_projects: true, ..Target::default() };
    let in_section =
        Target { list: Some("work".to_owned()), section: Some("Website".to_owned()), ..Target::default() };
    for (line, target, wanted) in [
        ("decision: Blue ~work/website", &nothing, "Blue|work|Website|decision"),
        ("decision: Blue ~work/website", &home, "Blue|work|Website|decision"),
        ("DECISION: Blue ~Work/big-clients #color", &nothing, "Blue|work|Big clients|decision,color"),
        ("decision:Blue ~work", &nothing, "Blue|work||decision"),
        ("вусшышщтЖ Синий ~work", &nothing, "Синий|work||decision"),
        ("Афсе: Синий ~work", &nothing, "Синий|work||fact"),
        ("fact: Olga makes the photos", &home, "Olga makes the photos|home||fact"),
        ("fact: Olga makes the photos", &in_section, "Olga makes the photos|work|Website|fact"),
        ("- Blue ~work/website #decision", &home, "Blue|work|Website|decision"),
        ("- Blue #decision", &home, "Blue|home||decision"),
        ("fact: Ask ~7 people ~work", &nothing, "Ask ~7 people|work||fact"),
    ] {
        let known = desk.seen().known;
        assert_eq!(refusal_into(line, target, TODAY, &known), None, "{line}");
        let capture = parse_into(line, target, TODAY, &known).unwrap();
        assert_eq!(capture.kind, CaptureKind::Note, "{line}");
        let told = capture.told(TODAY);
        desk.save(capture.changes);
        let seen = desk.seen();
        let kept = seen.entries.last().unwrap();
        let (list, section) = (kept.list.clone().unwrap(), kept.section.clone().unwrap_or_default());
        assert_eq!([&kept.text, &list, &section, &kept.tags.join(",")].map(String::as_str).join("|"), wanted);
        let place = seen.tasks.place_of(kept).unwrap();
        assert!(told.starts_with(&format!("note: {}, in {place}, #", kept.text)), "{told}");
    }
}

#[test]
fn a_kept_note_for_a_name_that_is_not_there_is_refused_with_the_nearest() {
    let desk = desk_with_sections();
    let home = Target { list: Some("home".to_owned()), is_about_projects: true, ..Target::default() };
    for (line, reason) in [
        ("decision: Two pages ~hoem", "There is no list \"hoem\". The nearest is ~home"),
        ("- Two pages ~hoem #fact", "There is no list \"hoem\". The nearest is ~home"),
        ("fact: Two ~work/webiste", "There is no section \"webiste\" in Work. The nearest is ~work/website"),
        ("fact: Two ~work/web", "There is no section \"web\" in Work. The nearest is ~work/website"),
        ("fact: Two ~garden", "There is no list \"garden\". Use one of ~work, ~work/website"),
        ("decision: ~work", "Write the decision after decision: in the same line"),
    ] {
        let known = desk.seen().known;
        assert_eq!(parse_into(line, &home, TODAY, &known), None, "{line}");
        let told = refusal_into(line, &home, TODAY, &known).unwrap();
        assert!(told.starts_with(reason), "{line}: {told}");
        let read = parse_lines([line], TODAY, known);
        assert!(read.captures.is_empty() && read.hints.is_empty() && read.refused[0].contains(reason));
    }
    let read = parse_lines(["decision: Two pages"], TODAY, desk.seen().known);
    assert!(
        read.captures.is_empty() && read.refused[0].contains("No project is named. Use one of ~work, ~home")
    );
}

#[test]
fn without_a_colon_the_words_start_an_ordinary_task() {
    let known = desk_with_sections().seen().known;
    for line in ["Fact check the prices ~work 45m", "decision about the venue tomorrow", "Fact-check ~work"] {
        let read = parse_lines([line], TODAY, known.clone());
        assert_eq!(read.captures[0].kind, CaptureKind::Task, "{line}");
        assert!(read.hints.is_empty() && read.refused.is_empty(), "{line}");
    }
    let read = parse_lines(["- Tomatoes #fact"], TODAY, known);
    assert_eq!(read.captures[0].summary, "Tomatoes #fact");
    assert_eq!(read.hints, ["No project is named, so none got this. Use one of ~work, ~home"]);
}

#[test]
fn a_project_made_again_over_a_leftover_record_stands_on_the_board() {
    for (line, fields) in [
        (
            "project Site",
            fields! { "list": "site", "state": "waiting", "waiting_for": "x", "purpose": "Old" },
        ),
        ("project Site ~/S", fields! { "list": "site", "state": "active", "purpose": "Old" }),
    ] {
        let mut desk = Desk::new();
        desk.save(vec![new_list("Site", &[])]);
        desk.save(vec![Change::drop("list", "site")]);
        let folder = desk.folder.path().join("events/phone");
        fs::create_dir_all(&folder).unwrap();
        let event = json!({
            "id": format!("{}/9/phone", now().strftime("%Y-%m-%dT%H:%M:%S.000Z")), "by": "me", "do": "set",
            "kind": "project", "ref": "site", "fields": fields,
        });
        fs::write(folder.join("2026-12.jsonl"), format!("{event}\n")).unwrap();
        desk.store.refresh().unwrap();
        assert_eq!(desk.store.records("project").count(), 1);
        desk.type_line(line);
        let site = desk.project("site");
        assert_eq!((site.state, site.state_is_assumed), (Some(Stage::Active), false), "{line}");
        assert!(is_clean(&site), "{site:?}");
    }
}

fn subtask(reference: &str, parent: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": reference, "state": "open", "parent": parent };
    fields.extend(more);
    Change::set("entry", reference, fields)
}

#[test]
fn open_tasks_are_counted_in_one_way_and_a_subtask_of_a_dropped_task_is_not_lost() {
    let mut desk = desk_with_sections();
    desk.save(vec![
        task("Parent", "work", fields! {}),
        subtask("Dated", "Parent", fields! { "day": TODAY }),
        subtask("Undated", "Parent", fields! {}),
        subtask("Finished", "Parent", fields! { "state": "done" }),
        task("Other", "work", fields! {}),
        subtask("Inside", "Other", fields! { "day": TODAY }),
    ]);
    let counts = |desk: &Desk| {
        let seen = desk.seen();
        let project = seen.projects.get("work").unwrap();
        (project.open_tasks, brief(desk, "work").tasks_open, seen.tasks.list("work").unwrap().open)
    };
    assert_eq!(counts(&desk), (2, 2, 2));
    desk.save(vec![Change::set("entry", "Parent", fields! { "state": "dropped" })]);
    assert_eq!(counts(&desk), (3, 3, 3));
    let text = brief(&desk, "work").markdown();
    for line in ["- [ ] Dated (", "- [ ] Undated (", "- [ ] Other ("] {
        assert!(text.contains(line), "{line} in {text}");
    }
    let shown: Vec<String> = desk.seen().tasks.open.iter().map(|task| task.text.clone()).collect();
    assert!(shown.contains(&"Undated".to_owned()) && !text.contains("Finished"), "{shown:?}");
    desk.save(vec![Change::set("entry", "Parent", fields! { "state": "done" })]);
    let (project, brief, list) = counts(&desk);
    assert_eq!((project, list), (brief, brief));
    desk.save(vec![Change::set("entry", "Parent", fields! { "state": "open" })]);
    assert_eq!(counts(&desk), (2, 2, 2));
    assert_eq!(desk.seen().tasks.find("Parent").unwrap().subtasks.len(), 3);
}

#[test]
fn a_brief_of_a_large_project_keeps_to_five_thousand_letters_on_any_day() {
    let mut desk = Desk::new();
    let first = date(2026, 1, 1);
    let task = |at: i64, state: &str| {
        Change::create(
            "entry",
            fields! {
                "type": "task", "text": format!("Prepare the page about prices and the letter to every client of last year, part {at}"), "state": state,
                "list": "work", "section": "Website", "day": first.saturating_add((at % 300).days()),
                "details": "Ask Olga for the numbers of the last month and compare them.\n".repeat(4),
            },
        )
    };
    let note = |at: usize| {
        let text = format!(
            "What we agreed about the prices and the text with every client of last year, number {at}"
        );
        let tags = [["decision"], ["fact"], ["idea"]][at % 3];
        let day = "2026-11-02";
        let fields = fields! { "type": "note", "text": text, "state": "open", "day": day, "list": "work", "tags": tags };
        Change::create("entry", fields)
    };
    let open = (0..60).map(|at| task(at, "open"));
    let tasks = open.chain((0..300).map(|at| task(at, "done"))).chain((0..90).map(note));
    desk.save(std::iter::once(new_list("Work", &[])).chain(tasks).collect());
    for day in date(2026, 12, 20).series(1.day()).take(30) {
        let seen = Snapshot::of(&desk.store, day, day);
        for caller in [Caller::Command, Caller::Tool] {
            let letters = short::told(&seen, "project", Some("work"), caller).unwrap().chars().count();
            assert!((2000..5000).contains(&letters), "{letters} on {day}");
        }
    }
}

#[test]
fn a_task_is_moved_often_from_the_second_move_on() {
    let mut desk = Desk::new();
    desk.save(vec![Change::set(
        "entry",
        "letters",
        fields! { "type": "task", "text": "Letters", "state": "open", "day": TODAY },
    )]);
    let mut told = Vec::new();
    for days in 1..=3 {
        let day = TODAY.saturating_add(days.days());
        desk.save(vec![Change::set("entry", "letters", fields! { "day": day })]);
        told.push(desk.seen().entry("letters").unwrap().moved_often_told());
    }
    assert_eq!(told, [None, Some("moved 2 times".to_owned()), Some("moved 3 times".to_owned())]);
}
