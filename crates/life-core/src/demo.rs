use crate::big_goal::{BIG_GOAL, MILESTONE, State, Tied, first_day_of_the_next_quarter, tie};
use crate::error::{Error, Result};
use crate::event::{Author, Change, Fields};
use crate::fields;
use crate::link::LINK;
use crate::money::Book;
use crate::occurrence::occurrence_ref;
use crate::project::{DECISION, PROJECT, Stage, attach, put_to_wait};
use crate::rank;
use crate::schema::slug;
use crate::store::Store;
use jiff::ToSpan;
use jiff::civil::{Date, Time, Weekday, time};
use jiff::tz::TimeZone;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn fill(store: &mut Store, today: Date) -> Result<()> {
    let ago = |days: i64| today.saturating_sub(days.days());
    let ahead = |days: i64| today.saturating_add(days.days());
    let goals = store.commit(
        Author::Me,
        vec![
            Change::create(
                "goal",
                fields! {
                    "title": "Weigh 78 kg", "measure": "weight", "unit": "kg", "start": 84.6, "target": 78.0,
                    "begin": ago(56), "due": ahead(62), "state": "active",
                    "why": "Run without knee pain", "plan": "If it is a workday, I train right after work",
                },
            ),
            Change::create(
                "goal",
                fields! {
                    "title": "Launch the product", "measure": "milestones", "unit": "milestones", "start": 0,
                    "target": 8,
                    "begin": ago(60), "due": ahead(34), "state": "active",
                    "why": "Small harbours still take bookings by phone, in pencil",
                    "plan": "If it is 9:00, I open the editor before the mail",
                },
            ),
            Change::create(
                "goal",
                fields! {
                    "title": "Save 12 000 USD", "measure": "savings", "unit": "USD", "start": 4000, "target": 12000,
                    "begin": ago(90), "due": ahead(94), "state": "active",
                    "why": "Half a year without worrying about work",
                    "plan": "If a client pays, I move 900 USD the same day",
                },
            ),
        ],
    )?;
    let habits = store.commit(
        Author::Me,
        vec![
            habit("Train", 3, "After work", ago(70), &goals[0]),
            habit("Read 20 pages", 7, "In bed", ago(40), &goals[1]),
            habit("Asleep by 23:00", 7, "When the lamp dims", ago(70), &goals[0]),
            Change::create(
                "habit",
                fields! {
                    "title": "Water", "amount": 8, "unit": "glasses", "per_week": 7, "since": ago(30),
                    "goal": goals[0], "state": "active",
                },
            ),
        ],
    )?;
    let mut changes = lists(today);
    for back in 0..70_i64 {
        let day = ago(back);
        let train = matches!(back % 7, 1 | 3 | 6) && back % 23 != 3;
        let read = back != 0 && back < 40 && back % 6 != 4;
        let sleep = back != 0 && !matches!(back % 9, 2 | 5 | 6);
        for (habit, done) in habits.iter().zip([train, read, sleep]) {
            if done {
                changes.push(Change::create("check", fields! { "habit": habit, "day": day, "done": true }));
            }
        }
    }
    for back in 0..30_i64 {
        let glasses = if back == 0 { 3 } else { [8, 8, 5, 8, 9, 0, 8][(back % 7) as usize] };
        changes.extend((0..glasses).map(|_| {
            let day = ago(back);
            Change::create("portion", fields! { "habit": habits[3], "day": day, "amount": 1, "of": 8 })
        }));
    }
    changes.extend(countdowns(today));
    let wobble = [0.0, 0.5, -0.3, 0.2, 0.6, -0.1, -0.4, 0.3];
    for (index, back) in (0..=56_i64).step_by(4).enumerate() {
        let trend = 81.1 + back as f64 * 0.062;
        let value = ((trend + wobble[index % wobble.len()]) * 10.0).round() / 10.0;
        changes.push(measure("weight", "kg", ago(back), value));
    }
    for (index, back) in [58, 44, 37, 21, 9].into_iter().enumerate() {
        changes.push(measure("milestones", "milestones", ago(back), index as f64 + 1.0));
    }
    changes.push(measure("height", "cm", ago(56), 181.0));
    for (back, waist, neck, chest) in
        [(56, 96.5, 39.5, 104.0), (43, 94.0, 39.0, 103.5), (29, 92.5, 39.0, 103.0), (15, 90.5, 38.5, 102.5)]
    {
        for (name, value) in [("waist", waist), ("neck", neck), ("chest", chest)] {
            changes.push(measure(name, "cm", ago(back), value));
        }
    }
    changes.extend(health(today));
    changes.push(Change::create("setting", fields! { "name": "sex", "value": "male" }));
    let born = Date::constant(today.year() - 36, 5, 31);
    changes.push(Change::create("setting", fields! { "name": "born", "value": born.to_string() }));
    changes.extend(focus(today, &habits[1], &goals[1]));
    changes.push(Change::create("target", fields! { "name": "waist", "value": 86, "unit": "cm" }));
    changes.push(Change::create("target", fields! { "name": "body-fat", "value": 16, "unit": "%" }));
    changes.extend(money(today));
    changes.extend(library(today));
    changes.extend(big_goals(today, &goals));
    changes.extend([
        entry("task", "Cancel the old phone plan", ago(1), Fields::new()),
        entry("task", "Back up the photos", ago(3), Fields::new()),
        entry("event", "Call with Marta", today, fields! { "time": "10:30", "minutes": 45 }),
        entry("event", "Dinner with parents", today, fields! { "time": "18:00", "minutes": 120 }),
        Change::set(
            "entry",
            PRICING_PAGE,
            fields! {
                "type": "task", "text": "Finish the pricing page", "day": today, "state": "open",
                "top": true, "goal": goals[1], "list": "work", "section": "Website", "minutes": 90,
                "details": "Three plans, one price each.\nAsk Olga for the photo.",
            },
        ),
        subtask("Write the headline", "done"),
        subtask("Compare the three plans", "open"),
        subtask("Look at it on a phone", "open"),
        entry(
            "task",
            "Send the invoice to Acme",
            today,
            fields! { "goal": goals[2], "list": "work", "section": "Clients", "priority": "high" },
        ),
        entry(
            "task",
            "Book the dentist",
            today,
            fields! { "list": "home", "tags": ["calls"], "minutes": 10 },
        ),
        Change::set("entry", occurrence_ref(PLANTS, today), plants(today, fields! { "state": "done" })),
        Change::set("entry", occurrence_ref(PLANTS, ago(4)), plants(ago(3), fields! { "state": "done" })),
        Change::set("entry", occurrence_ref(PLANTS, ago(8)), plants(ago(7), fields! { "state": "done" })),
        Change::set("entry", PLANTS, plants(ahead(4), fields! { "repeat": "every 4 days" })),
        entry("note", "The onboarding text is too long, cut it in half", today, Fields::new()),
        entry(
            "note",
            "First harbour master wrote back: \"Finally. Our pencil broke.\"",
            today,
            fields! { "list": "work" },
        ),
        entry("task", "Explain to dad what a landing page is", ago(1), fields! { "state": "done" }),
        entry("note", "Slept well, wrote well. Suspicious, but I will take it", ago(1), Fields::new()),
        entry("note", "One price for a team, whatever its size", today - 2.days(), fields! { "list": "work", "tags": [DECISION] }),
        entry("task", "Send the draft to Olga", ago(5), fields! { "state": "done", "goal": goals[1] }),
        Change::set(
            "entry",
            OUTLINE,
            fields! {
                "type": "task", "text": "Write the pricing outline", "day": ago(4), "state": "done",
                "goal": goals[1], "list": "work", "section": "Website", "tags": ["writing"],
            },
        ),
        Change::set(
            "entry",
            SIGNUP_FORM,
            fields! {
                "type": "task", "text": "Fix the signup form", "day": ago(4), "state": "done",
                "goal": goals[1], "list": "work", "section": "Website", "time": "10:00", "minutes": 90,
            },
        ),
        entry("task", "Buy running shoes", ago(2), fields! { "state": "done", "goal": goals[0] }),
        entry("task", "Reply to the landlord", ago(1), fields! { "state": "done" }),
        entry(
            "event",
            "Planning with Olga",
            ahead(1),
            fields! { "time": "11:00", "repeat": "every week", "remind": ["10m"] },
        ),
        entry(
            "task",
            "Order the test prints",
            ahead(1),
            fields! {
                "goal": goals[1], "list": "work", "section": "Website", "time": "14:00", "minutes": 90,
            },
        ),
        entry("event", "Call with the bank", ahead(1), fields! { "time": "14:30", "minutes": 30 }),
        entry("event", "Lunch with Marta", ahead(2), fields! { "time": "13:00", "minutes": 75 }),
        entry("event", "Trip to the sea", ahead(5), fields! { "last_day": ahead(6) }),
        entry("event", "Dentist", ahead(4), fields! { "time": "09:30" }),
        entry("task", "Renew the domain", ahead(9), Fields::new()),
        entry(
            "task",
            "Write the launch letter",
            ahead(3),
            fields! {
                "last_day": ahead(5), "goal": goals[1], "list": "work", "section": "Website",
                "priority": "medium", "tags": ["writing"],
            },
        ),
        entry(
            "task",
            "Prepare the client workshop",
            ahead(8),
            fields! { "last_day": ahead(10), "list": "work", "section": "Clients", "priority": "high" },
        ),
        entry(
            "task",
            "Paint the hallway",
            ahead(12),
            fields! { "last_day": ahead(14), "list": "home", "priority": "low" },
        ),
        entry(
            "task",
            "Film the harbour before the ferry comes",
            ahead(2),
            fields! { "list": "videos", "minutes": 60 },
        ),
        entry(
            "task",
            "Cut the hour of footage to four minutes",
            ago(3),
            fields! { "list": "videos", "state": "done" },
        ),
        entry(
            "task",
            "Choose between nine blues",
            ago(26),
            fields! { "list": "name-and-logo", "state": "done" },
        ),
        waiting("Ask two clients for a quote", fields! {
            "list": "work", "section": "Clients", "priority": "medium", "tags": ["calls"],
        }),
        waiting("Fix the kitchen tap", fields! { "list": "home", "priority": "low" }),
        waiting("Oat milk", fields! { "list": "groceries" }),
        waiting("Coffee beans", fields! { "list": "groceries" }),
        waiting("Find a present for Marta", fields! {}),
        waiting("Give back the borrowed drill", fields! { "state": "done" }),
        Change::create(
            "entry",
            fields! { "type": "task", "text": "Renew the passport", "state": "open", "month": month(ahead(70)) },
        ),
        Change::create(
            "review",
            fields! {
                "week": monday(ago(14)), "went_well": "Trained three times, finished the signup page",
                "change": "Too many calls before noon", "focus": "Pricing page and sleep",
            },
        ),
    ]);
    store.commit(Author::Me, changes)?;
    store.commit(Author::Me, counted_lately(store, today))?;
    store.keep_everything_so_far();
    Ok(())
}

const BIG_GOALS: [&str; 5] = ["own-product", "house", "youtube", "japan", "half-marathon"];
const PRICING_PAGE: &str = "pricing-page";
const OUTLINE: &str = "pricing-outline";
const SIGNUP_FORM: &str = "signup-form";
const DAYS_OF_FOCUS: i64 = 300;
const EARLIER_WORK_ENDED: i64 = 10;
const EARLIER_WORK: [(&str, &str, bool); 3] = [
    ("signup-page", "Design the signup page", true),
    ("client-letters", "Letters to clients", false),
    ("product-plan", "Product plan", true),
];
const EARLIER_TASKS: [(&str, &str, &str); 14] = [
    ("Send the offer to Acme", "work", "high"),
    ("Clean the oven", "home", ""),
    ("Answer the support mails", "work", ""),
    ("Bread and eggs", "groceries", ""),
    ("Choose the fonts", "work", "medium"),
    ("Return the library books", "home", "low"),
    ("Update the contract", "work", "high"),
    ("Call the plumber", "home", ""),
    ("Tidy the desk", "home", ""),
    ("Sketch the first page", "work", "medium"),
    ("Pay the parking fine", "home", "high"),
    ("Order the business cards", "work", ""),
    ("Wash the car", "home", "low"),
    ("Collect the parcel", "home", ""),
];
const LAST_COUNTED: i64 = 9;
const PLANTS: &str = "water-plants";

fn countdowns(today: Date) -> Vec<Change> {
    let countdown = |title: &str, countdown_type: &str, day: Date, more: Fields| {
        let mut fields = fields! { "title": title, "type": countdown_type, "day": day, "state": "active" };
        fields.extend(more);
        Change::create("countdown", fields)
    };
    let born = today.saturating_add(6.days()).saturating_sub(30.years());
    vec![
        countdown("Marta", "birthday", born, fields! { "remind": ["1d 18:00"] }),
        countdown(
            "Trip to Lisbon",
            "day",
            today.saturating_add(40.days()),
            fields! { "show": "7 days before" },
        ),
        countdown(
            "Without sugar",
            "since",
            today.saturating_sub(45.days()),
            fields! { "show": "on the day" },
        ),
    ]
}

fn focus(today: Date, reading: &str, launch: &str) -> Vec<Change> {
    let round_today = fields! { "day": today, "minutes": 25, "entry": PRICING_PAGE, "round": true };
    let mut changes = vec![Change::create("focus", round_today); 2];
    changes.extend(EARLIER_WORK.map(|(reference, text, is_for_the_launch)| {
        let day = today.saturating_sub(EARLIER_WORK_ENDED.days());
        let mut done = fields! { "type": "task", "text": text, "day": day, "state": "done", "list": "work" };
        if is_for_the_launch {
            done.extend(fields! { "goal": launch });
        }
        Change::set("entry", reference, done)
    }));
    changes.extend(EARLIER_TASKS.iter().enumerate().map(|(at, (text, list, priority))| {
        let mut done = fields! {
            "type": "task", "text": text, "day": today.saturating_sub((at as i64 * 3 + 6).days()),
            "state": "done", "list": list,
        };
        if !priority.is_empty() {
            done.extend(fields! { "priority": priority });
        }
        Change::create("entry", done)
    }));
    let mut focused = |back: i64, time: Time, minutes: i64, more: Fields| {
        let day = today.saturating_sub(back.days());
        let mut fields = fields! {
            "day": day, "time": time.strftime("%H:%M").to_string(), "minutes": minutes,
        };
        fields.extend(more);
        changes.push(Change::create("focus", fields));
    };
    for back in 1..DAYS_OF_FOCUS {
        let day = today.saturating_sub(back.days());
        let is_weekend = matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday);
        let wave = (back * 7919 + 13) % 11;
        let rounds = if is_weekend { (wave - 7).max(0) / 2 } else { (wave - back / 60).clamp(0, 7) };
        let start = time(9, (wave * 3 % 25) as i8, 0, 0);
        for round in 0..rounds {
            let pause = if round >= 3 { 150 } else { 0 };
            let at = start.saturating_add((round * 32 + pause).minutes());
            let about = match (back, (back + round) % 9) {
                (4, _) => fields! { "entry": SIGNUP_FORM },
                (5..=9, 0..=6) => fields! { "entry": OUTLINE },
                (EARLIER_WORK_ENDED.., 0..=2) => fields! { "entry": EARLIER_WORK[0].0 },
                (EARLIER_WORK_ENDED.., 3 | 4) => fields! { "entry": EARLIER_WORK[1].0 },
                (EARLIER_WORK_ENDED.., 7 | 8) => fields! { "entry": EARLIER_WORK[2].0 },
                (_, 5) => fields! { "note": "Bookkeeping" },
                (_, 6) => fields! {},
                _ => fields! { "note": "Reading for the launch" },
            };
            let is_round = wave != 4 || round != 1;
            let mut fields = about;
            if is_round {
                fields.extend(fields! { "round": true });
            }
            focused(back, at, if is_round { 25 + round % 3 } else { 14 }, fields);
        }
        if back < 40 && back % 6 != 4 && back % 5 != 0 {
            focused(back, time(21, 40, 0, 0), 20 + wave, fields! { "habit": reading });
        }
    }
    changes
}

fn plants(day: Date, more: Fields) -> Fields {
    let mut fields = fields! { "type": "task", "text": "Water the plants", "state": "open", "day": day };
    fields.extend(more);
    fields
}

fn lists(today: Date) -> Vec<Change> {
    let list = |reference: &str, title: &str, color: &str, sections: &[&str]| {
        let mut fields = fields! { "title": title, "state": "active", "color": color, "sections": sections };
        if ["home", "groceries"].contains(&reference) {
            fields.extend(fields! { "folder": "House" });
        }
        Change::set("list", reference, fields)
    };
    let project = |list: &str, state: Stage, purpose: &str| {
        Change::set(PROJECT, list, fields! { "list": list, "state": state, "purpose": purpose })
    };
    vec![
        list("work", "Work", "blue", &["Website", "Clients"]),
        list("home", "Home", "green", &[]),
        list("groceries", "Groceries", "orange", &[]),
        list("shop-sign", "Shop sign", "purple", &[]),
        put_to_wait("shop-sign", "the permit from the city", today + 4.days()),
        list("videos", "Videos", "red", &[]),
        list("berth-map", "Berth map", "teal", &[]),
        list("name-and-logo", "Name and logo", "yellow", &[]),
        project(
            "work",
            Stage::Active,
            "A booking page for small harbours, built beside client work. Finished when 100 harbours pay.",
        ),
        project("videos", Stage::Active, "One short film a month about building the product"),
        project("berth-map", Stage::Idea, "Skippers see the free berths before they arrive"),
        project("name-and-logo", Stage::Done, "A name that works on a mug and on a mast"),
        filter(
            "Work this week",
            fields! { "lists": ["work"], "dates": ["late", "next 7 days"], "color": "purple" },
        ),
        filter("House, no date", fields! { "folders": ["House"], "dates": ["no date"] }),
        attach("work", "~/Work/Website"),
        attach("work", "~/Work/Prices 2027.csv"),
        attach("home", "~/Home/Kitchen"),
    ]
}

const PRICES: &[u8] =
    b"Plan,Price,Users,Projects,Support\nStart,9,1,3,Email\nTeam,29,10,25,Chat\nCompany,99,50,Any,Phone\n";
const OLD_PRICES: &[u8] = b"Plan,Price,Users\nStart,7,1\nTeam,25,10\nCompany,89,50\n";
const VISITORS: &[u8] = b"Month,Visitors,From search,Signed up\nJuly,610,180,9\nAugust,840,310,14\nSeptember,990,420,21\nOctober,1240,560,33\nNovember,1810,900,52\nDecember,2650,1420,88\n";
const LAUNCH_PAGE: &[u8] = b"# Launch page\n\nWho it is for, what it does, and one button.\n\n## Above the fold\n\n- One sentence about the result\n- A picture of the product\n- The button: Try it for free\n\n## Below\n\n1. Three reasons to switch\n2. Prices, the same as in the table\n3. Questions people ask\n";
const QUESTIONS: &[u8] =
    b"# Questions\n\n- Can I leave at any time?\n- Where is my data kept?\n- Is there a price for schools?\n";
const OFFER: &[u8] = b"# Offer\n\nThe same page in a second language, ready in two weeks.\n";
const HARBOUR: &[u8] = include_bytes!("demo/harbour.jpg");
const MOUNTAINS: &[u8] = include_bytes!("demo/mountains.jpg");
const LOGO: &[u8] = include_bytes!("demo/logo.png");
const PLAN: &[u8] = include_bytes!("demo/plan.png");
const FILES: &[(&str, i64, &[u8])] = &[
    ("Work/Prices 2027.csv", 2, PRICES),
    ("Work/Website/Visitors.csv", 1, VISITORS),
    ("Work/Website/Competitors v2.csv", 6, PRICES),
    ("Work/Website/Competitors v1.csv", 19, OLD_PRICES),
    ("Work/Website/texts/Launch page.md", 0, LAUNCH_PAGE),
    ("Work/Website/texts/Questions.md", 4, QUESTIONS),
    ("Work/Website/photos/Harbour.jpg", 3, HARBOUR),
    ("Work/Website/photos/Mountains.jpg", 12, MOUNTAINS),
    ("Work/Website/photos/Logo.png", 40, LOGO),
    ("Work/Clients/Offer.md", 9, OFFER),
    ("Home/Kitchen/Budget.csv", 5, b"Thing,Price\nTap,60\nLamp,35\nShelf,48\n"),
    ("Home/Kitchen/Plan.png", 21, PLAN),
];

pub fn home(folder: &Path) -> PathBuf {
    folder.join("home")
}

pub fn fill_home(home: &Path, today: Date) -> Result<()> {
    for (name, days, bytes) in FILES {
        let path = home.join(name);
        let changed = today.saturating_sub(days.days()).at(9, 20, 0, 0).to_zoned(TimeZone::system());
        let write = || {
            path.parent().map_or(Ok(()), fs::create_dir_all)?;
            fs::write(&path, bytes)?;
            let changed = changed.map(SystemTime::from).unwrap_or_else(|_| SystemTime::now());
            fs::File::options().write(true).open(&path)?.set_modified(changed)
        };
        write().map_err(Error::io(&path))?;
    }
    Ok(())
}

fn filter(title: &str, more: Fields) -> Change {
    let mut fields = fields! { "title": title };
    fields.extend(more);
    Change::set("filter", slug(title), fields)
}

fn waiting(text: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": text, "state": "open" };
    fields.extend(more);
    Change::create("entry", fields)
}

fn subtask(text: &str, state: &str) -> Change {
    waiting(text, fields! { "parent": PRICING_PAGE, "state": state })
}

fn month(day: Date) -> String {
    day.strftime("%Y-%m").to_string()
}

fn monday(day: Date) -> Date {
    day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
}

fn money(today: Date) -> Vec<Change> {
    let ago = |days: i64| today.saturating_sub(days.days());
    let mut changes = Vec::new();
    for (name, title, kind, currency) in [
        ("bank", "Main bank", "bank", "USD"),
        ("cash", "Cash", "cash", "USD"),
        ("euro", "Euro card", "card", "EUR"),
        ("savings", "Savings", "savings", "USD"),
        ("index-fund", "Index fund", "investment", "USD"),
        ("car-loan", "Car loan", "debt", "USD"),
    ] {
        changes.push(Change::create(
            "account",
            fields! { "name": name, "title": title, "type": kind, "currency": currency, "state": "open" },
        ));
    }
    let mut count = |account: &str, back: i64, amount: i64| {
        changes.push(Change::create(
            "balance",
            fields! { "account": account, "day": ago(back), "amount": amount.to_string() },
        ));
    };
    count("bank", 180, 5750);
    count("cash", 180, 220);
    count("euro", 180, 640);
    count("savings", 180, 1000);
    for (step, value) in [5200, 5350, 5180, 5520, 5790, 6010, 6260].into_iter().enumerate() {
        count("index-fund", 180 - step as i64 * 29, value);
    }
    count("car-loan", 180, 7200);
    count("cash", 12, 90);
    let mut spend = |kind: &str, text: &str, amount: String, category: &str, account: &str, day: Date| {
        let currency = if account == "euro" { "EUR" } else { "USD" };
        changes.push(Change::create(
            "transaction",
            fields! {
                "type": kind, "text": text, "amount": amount, "currency": currency, "category": category,
                "account": account, "day": day,
            },
        ));
    };
    let wave = |back: i64, size: i64| (back * 7919 % size).abs();
    for back in 0..180_i64 {
        let day = ago(back);
        match day.day() {
            1 => {
                spend("income", "Client work", "3400".to_owned(), "clients", "bank", day);
                spend("expense", "Rent", "850".to_owned(), "home", "bank", day);
            }
            3 => spend("expense", "Electricity", format!("{}", 60 + wave(back, 40)), "home", "bank", day),
            12 => spend("expense", "Phone plan", "18".to_owned(), "home", "bank", day),
            20 if back % 2 == 0 => {
                spend("income", "Acme invoice", format!("{}", 300 + wave(back, 500)), "clients", "bank", day);
            }
            _ => {}
        }
        if back % 4 == 1 {
            spend("expense", "Groceries", format!("{}.40", 38 + wave(back, 35)), "food", "bank", day);
        }
        if back % 6 == 2 {
            spend("expense", "Dinner out", format!("{}", 22 + wave(back, 30)), "eating-out", "euro", day);
        }
        if back % 9 == 4 {
            spend("expense", "Fuel", format!("{}", 35 + wave(back, 20)), "car", "bank", day);
        }
    }
    let this_month = today.first_of_month();
    for (months, paid) in [(0, "116"), (1, "87"), (2, "29")] {
        let day = this_month.saturating_sub(months.months());
        spend("income", "My product", paid.to_owned(), "product", "bank", day);
    }
    let bought = ago(2).max(this_month);
    spend("expense", "Microphone for the videos", "149".to_owned(), "gear", "bank", bought);
    spend("expense", "Coffee", "4.50".to_owned(), "eating-out", "cash", today);
    for back in (0..180_i64).filter(|back| ago(*back).day() == 6) {
        for (to, amount) in [("savings", "900"), ("car-loan", "300"), ("euro", "160")] {
            let mut fields = fields! {
                "type": "transfer", "text": "Monthly transfer", "amount": amount, "currency": "USD",
                "account": "bank", "to": to, "day": ago(back),
            };
            if to == "euro" {
                fields.extend(fields! { "received": "148" });
            }
            changes.push(Change::create("transaction", fields));
        }
    }
    for (back, value) in [(180, "1.08"), (120, "1.10"), (60, "1.07"), (10, "1.09")] {
        changes.push(Change::create(
            "rate",
            fields! { "currency": "EUR", "to": "USD", "day": ago(back), "value": value },
        ));
    }
    for (category, amount) in
        [("food", "420"), ("eating-out", "180"), ("home", "980"), ("car", "150"), ("gear", "100")]
    {
        changes.push(Change::create(
            "budget",
            fields! { "category": category, "amount": amount, "currency": "USD" },
        ));
    }
    for (title, amount, every, ahead, category) in [
        ("Hosting", "24", "month", 2, "work"),
        ("Rent", "850", "month", 5, "home"),
        ("Phone plan", "18", "month", 16, "home"),
        ("Car insurance", "640", "year", 48, "car"),
    ] {
        changes.push(Change::create(
            "bill",
            fields! {
                "title": title, "amount": amount, "currency": "USD", "every": every, "category": category,
                "next": today.saturating_add(i64::from(ahead).days()), "state": "active", "account": "bank",
            },
        ));
    }
    changes
}

fn counted_lately(store: &Store, today: Date) -> Vec<Change> {
    let day = today.saturating_sub(LAST_COUNTED.days());
    let book = Book::of(store);
    let counted = book.accounts.iter().filter(|account| account.name != "cash");
    counted
        .map(|account| {
            let amount = account.balance_on(day).to_string();
            Change::create("balance", fields! { "account": account.name, "day": day, "amount": amount })
        })
        .collect()
}

fn library(today: Date) -> Vec<Change> {
    let ago = |days: i64| today.saturating_sub(days.days());
    let item = |kind: &str, title: &str, by: &str, state: &str, back: i64, more: Fields| {
        let mut fields =
            fields! { "type": kind, "title": title, "by": by, "state": state, "added": ago(back) };
        fields.extend(more);
        Change::create("item", fields)
    };
    vec![
        item(
            "book",
            "Dune",
            "Frank Herbert",
            "now",
            20,
            fields! { "why": "Olga has quoted it at me since spring" },
        ),
        item("book", "Thinking in Systems", "Donella Meadows", "want", 34, Fields::new()),
        item("book", "The Pragmatic Programmer", "Hunt and Thomas", "want", 12, Fields::new()),
        item("film", "Arrival", "Denis Villeneuve", "want", 25, Fields::new()),
        item("film", "Perfect Days", "Wim Wenders", "want", 6, Fields::new()),
        item(
            "article",
            "Implementation intentions and goal achievement",
            "Gollwitzer and Sheeran",
            "want",
            9,
            fields! {
                "link": "https://doi.org/10.1016/S0065-2601(06)38002-1",
                "why": "The science behind if-then plans",
            },
        ),
        item(
            "book",
            "Atomic Habits",
            "James Clear",
            "done",
            120,
            fields! {
                "finished": ago(41), "rating": 4, "takeaway": "Make the first two minutes easy, the rest follows",
            },
        ),
        item(
            "film",
            "The Martian",
            "Ridley Scott",
            "done",
            60,
            fields! { "finished": ago(3), "rating": 5, "takeaway": "Solve one problem, then the next one" },
        ),
        item(
            "book",
            "Show Your Work",
            "Austin Kleon",
            "done",
            116,
            fields! { "finished": ago(96), "rating": 4, "takeaway": "Show the workshop, not only the ship" },
        ),
        item(
            "book",
            "The Old Man and the Sea",
            "Ernest Hemingway",
            "done",
            35,
            fields! { "finished": ago(15), "rating": 5, "takeaway": "He went out again the next day" },
        ),
    ]
}

fn habit(title: &str, per_week: u32, cue: &str, since: Date, goal: &str) -> Change {
    Change::create(
        "habit",
        fields! {
            "title": title, "per_week": per_week, "cue": cue, "since": since, "goal": goal, "state": "active",
        },
    )
}

fn health(today: Date) -> Vec<Change> {
    let ago = |days: i64| today.saturating_sub(days.days());
    let nights = [425.0, 440.0, 390.0, 455.0, 410.0, 430.0, 445.0, 400.0, 420.0, 435.0];
    let nights = nights.into_iter().zip(1..).map(|(slept, back)| measure("sleep", "min", ago(back), slept));
    let exercise = [(2, 40.0), (6, 45.0), (9, 40.0), (13, 35.0)];
    let exercise = exercise.into_iter().map(|(back, spent)| measure("strength", "min", ago(back), spent));
    let brisk = [(1, 40.0), (3, 35.0), (5, 45.0), (8, 30.0), (10, 40.0), (12, 40.0), (15, 30.0), (17, 35.0)];
    let brisk = brisk.into_iter().map(|(back, spent)| measure("cardio", "min", ago(back), spent));
    let pressure = [(12, 124.0, 80.0), (11, 121.0, 78.0), (10, 122.0, 79.0)].into_iter().flat_map(
        |(back, upper, lower)| {
            [("pressure-upper", upper), ("pressure-lower", lower)]
                .map(|(name, value)| measure(name, "mmHg", ago(back), value))
        },
    );
    let ldl = measure("ldl", "mmol/L", ago(80), 2.9);
    nights.chain(exercise).chain(brisk).chain(pressure).chain([ldl]).collect()
}

fn big_goals(today: Date, small: &[String]) -> Vec<Change> {
    let ago = |days: i64| today.saturating_sub(days.days());
    let end_of = |years: i16| Date::constant(today.year() + years, 12, 31);
    let orders = rank::several(None, None, BIG_GOALS);
    let big_goal = |at: usize, title: &str, more: Fields| {
        let mut fields = fields! { "title": title, "state": State::Active, "order": orders[at] };
        fields.extend(more);
        Change::set(BIG_GOAL, BIG_GOALS[at], fields)
    };
    let mut changes = vec![
        big_goal(
            0,
            "Live from my own product",
            fields! {
                "begin": ago(200), "by": end_of(2), "done_when": "It pays the rent for a year",
                "obstacle": "Client work fills every morning", "why": "I choose what I work on",
                "sign": "flag", "shape": "twin", "hue": 3,
            },
        ),
        big_goal(
            1,
            "Buy a house",
            fields! {
                "begin": ago(180), "by": end_of(4), "done_when": "60 000 USD saved", "target": 60000, "unit": "USD",
                "accounts": ["savings", "index-fund"], "obstacle": "Months when a client pays late",
                "why": "A garden, a workshop, no landlord", "sign": "house", "shape": "shoulders", "hue": 1,
            },
        ),
        big_goal(
            2,
            "100 000 on YouTube",
            fields! {
                "begin": ago(120), "by": end_of(3), "done_when": "100 000 subscribers", "target": 100_000,
                "unit": "subscribers", "measure": "subscribers", "obstacle": "Evenings go to clients",
                "why": "People find the product by themselves", "sign": "play", "shape": "horn", "hue": 2,
            },
        ),
        big_goal(
            3,
            "Ride across all Japan",
            fields! {
                "begin": ago(150), "by": end_of(2), "done_when": "47 prefectures", "target": 47,
                "unit": "prefectures", "measure": "prefectures", "obstacle": "I never have a free summer",
                "why": "The one trip I have wanted since school", "sign": "motorcycle", "shape": "fuji", "hue": 0,
            },
        ),
        big_goal(
            4,
            "Run a half marathon",
            fields! {
                "state": State::Waiting, "ask_on": first_day_of_the_next_quarter(today), "begin": ago(60),
                "by": end_of(1), "why": "Feel strong at 45", "sign": "race", "shape": "dome", "hue": 5,
            },
        ),
        tie(Tied::List("work"), BIG_GOALS[0]),
        tie(Tied::List("videos"), BIG_GOALS[2]),
        tie(Tied::Goal(&small[1]), BIG_GOALS[0]),
        tie(Tied::Goal(&small[2]), BIG_GOALS[1]),
        tie(Tied::Goal(&small[0]), BIG_GOALS[4]),
        Change::create(
            LINK,
            fields! {
                "url": "https://studio.youtube.com", "name": "Studio", "big_goal": BIG_GOALS[2],
            },
        ),
    ];
    for (big_goal, titles, done) in [
        (
            0,
            &[
                "Name and logo",
                "First paying customer",
                "10 people pay",
                "100 people pay",
                "Rent paid from it",
            ][..],
            2,
        ),
        (2, &["1 000", "10 000", "50 000"][..], 0),
    ] {
        let orders = rank::several(None, None, titles.iter().copied());
        for (at, (title, order)) in titles.iter().zip(orders).enumerate() {
            let state = if at < done { "done" } else { "open" };
            let fields =
                fields! { "title": title, "big_goal": BIG_GOALS[big_goal], "order": order, "state": state };
            changes.push(Change::create(MILESTONE, fields));
        }
    }
    for (back, subscribers) in [(120, 410.0), (90, 620.0), (60, 890.0), (30, 1060.0), (3, 1240.0)] {
        changes.push(measure("subscribers", "subscribers", ago(back), subscribers));
    }
    changes.extend(
        [(140, 4.0), (88, 7.0), (35, 9.0)]
            .map(|(back, count)| measure("prefectures", "prefectures", ago(back), count)),
    );
    changes
}

fn measure(name: &str, unit: &str, day: Date, value: f64) -> Change {
    Change::create("measure", fields! { "name": name, "unit": unit, "day": day, "value": value })
}

fn entry(entry_type: &str, text: &str, day: Date, more: Fields) -> Change {
    let mut fields = fields! { "type": entry_type, "text": text, "day": day, "state": "open" };
    fields.extend(more);
    Change::create("entry", fields)
}
