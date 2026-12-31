use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ToSpan, Zoned};
use life_agent::garmin::{Garmin, Outcome, PLACE, Trouble};
use life_agent::keys::{Keys, Secret};
use life_core::watch::Kind;
use life_core::{Author, Change, Store, fields};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

const TODAY: Date = date(2026, 12, 29);
const KEY: &str = "garmin-key-that-must-stay-secret";
const TOKEN: &str = "/personalapitoken-service/personal-api/personal-api-key/token";
const SLEEP: &str = "/sleep-service/sleep/dailySleepSummariesByDate";
const ENDURANCE: &str = "/metrics-service/metrics/maxmet/daily";
const DAYS: &str = "/usersummary-service/v2/dailysummaries";
const HRV: &str = "/hrv-service/hrv/daily";
const ACTIVITIES: &str = "/activitylist-service/activities/search/activities";

#[derive(Clone)]
struct Asked {
    path: String,
    key: String,
    agent: String,
}

impl Asked {
    fn is(&self, path: &str) -> bool {
        self.path.starts_with(path)
    }

    fn part(&self, name: &str) -> Option<&str> {
        let parts = self.path.split_once('?')?.1.split('&');
        parts
            .filter_map(|part| part.split_once('='))
            .find(|(known, _)| *known == name)
            .map(|(_, value)| value)
    }

    fn span(&self) -> (Date, Date) {
        let [first, last] = match (self.part("startDate"), self.part("endDate")) {
            (Some(first), Some(last)) => [first, last],
            _ => {
                let mut ends = self.path.rsplit('/');
                let last = ends.next().unwrap();
                [ends.next().unwrap(), last]
            }
        };
        (first.parse().unwrap(), last.parse().unwrap())
    }
}

struct Answer {
    status: u16,
    head: String,
    body: String,
    is_cut: bool,
}

impl Answer {
    fn of(status: u16) -> Self {
        Self { status, head: String::new(), body: String::new(), is_cut: false }
    }

    fn json(body: &Value) -> Self {
        Self { body: body.to_string(), ..Self::of(200) }
    }

    fn text(body: &str) -> Self {
        Self { body: body.to_owned(), ..Self::of(200) }
    }

    fn with(self, head: &str) -> Self {
        Self { head: format!("{head}\r\n"), ..self }
    }
}

struct Server {
    address: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

fn heard(stream: &TcpStream) -> Asked {
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
    let mut asked = Asked { path, key: String::new(), agent: String::new() };
    for line in lines.take_while(|line| !line.is_empty()) {
        let Some((name, value)) = line.split_once(": ") else { continue };
        match name.to_lowercase().as_str() {
            "authorization" => value.clone_into(&mut asked.key),
            "user-agent" => value.clone_into(&mut asked.agent),
            _ => {}
        }
    }
    asked
}

impl Server {
    fn start(answer: impl Fn(&Asked) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let kept = Arc::new(Mutex::new(Vec::new()));
        let asked = kept.clone();
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let one = heard(&stream);
                let told = answer(&one);
                kept.lock().unwrap().push(one);
                let length = told.body.len() + usize::from(told.is_cut) * 50;
                let head = format!(
                    "HTTP/1.1 {} X\r\ncontent-length: {length}\r\nconnection: close\r\n{}\r\n",
                    told.status, told.head
                );
                let _ = (&stream).write_all(format!("{head}{}", told.body).as_bytes());
            }
        });
        Self { address, asked }
    }

    fn count(&self, path: &str) -> usize {
        self.asked.lock().unwrap().iter().filter(|asked| asked.is(path)).count()
    }

    fn forget(&self) {
        self.asked.lock().unwrap().clear();
    }
}

fn days(asked: &Asked) -> impl Iterator<Item = Date> {
    let (first, last) = asked.span();
    first.series(1.day()).take_while(move |day| *day <= last)
}

fn nights(asked: &Asked) -> Value {
    let night = |day: Date| {
        let before = day.yesterday().unwrap();
        json!({
            "calendarDate": day, "sleepTimeSeconds": 25200, "sleepWindowConfirmationType": "device_confirmed",
            "sleepStartTimestampLocal": format!("{before}T23:30:00.0"),
            "sleepEndTimestampLocal": format!("{day}T06:50:00.0"),
            "sleepStartTimestampGMT": format!("{before}T21:30:00.0"),
            "sleepEndTimestampGMT": format!("{day}T04:50:00.0"),
        })
    };
    days(asked).map(night).collect()
}

fn usual(asked: &Asked) -> Answer {
    if asked.is(TOKEN) {
        return Answer::text("head.body.sign");
    }
    if asked.is(SLEEP) {
        return Answer::json(&nights(asked));
    }
    if asked.is(ENDURANCE) {
        let of = |day: Date| json!({ "generic": { "calendarDate": day, "vo2MaxPreciseValue": 42.84, "vo2MaxValue": 43 } });
        return Answer::json(&days(asked).map(of).collect());
    }
    if asked.is(DAYS) {
        let of = |day: Date| {
            json!({
                "calendarDate": day, "source": "garmin", "heartRate": { "restingValue": 52, "minValue": 47 },
                "movement": { "steps": { "value": 8400 } }, "intensityMinutes": { "moderate": 20, "vigorous": 5 },
            })
        };
        return Answer::json(&json!({ "data": days(asked).map(of).collect::<Vec<_>>() }));
    }
    if asked.is(HRV) {
        return Answer::of(204);
    }
    let of = |day: Date| {
        json!({
            "activityId": day.to_string().replace('-', "").parse::<u64>().unwrap(), "activityName": "Secret gym",
            "locationName": "Home street", "startTimeLocal": format!("{day} 17:01:18"), "duration": 1800.0,
            "activityType": { "typeKey": "strength_training" },
        })
    };
    let start = asked.part("start").unwrap().parse::<usize>().unwrap();
    Answer::json(&days(asked).map(of).skip(start).take(99).collect())
}

struct Stage {
    folder: tempfile::TempDir,
    keys: Arc<Keys>,
    minutes: Arc<AtomicI64>,
    garmin: Garmin,
}

impl Stage {
    fn new(server: &Server) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let keys = Arc::new(Keys::in_memory());
        let minutes = Arc::new(AtomicI64::new(0));
        let garmin = Self::garmin(folder.path(), &keys, &minutes, &server.address);
        Self { folder, keys, minutes, garmin }
    }

    fn garmin(folder: &Path, keys: &Arc<Keys>, minutes: &Arc<AtomicI64>, address: &str) -> Garmin {
        let passed = minutes.clone();
        let clock = move || {
            let start: Zoned = TODAY.at(8, 40, 0, 0).to_zoned(TimeZone::UTC).unwrap();
            start.checked_add(SignedDuration::from_mins(passed.load(Ordering::Relaxed))).unwrap()
        };
        Garmin::new(folder.join("state"), folder.join("life"), "desktop".to_owned(), keys.clone())
            .at(address, clock)
    }

    fn connected(server: &Server) -> Self {
        let stage = Self::new(server);
        stage.garmin.connect(Secret::new(KEY).unwrap(), 365).unwrap();
        server.forget();
        stage
    }

    fn fetch(&self) -> (usize, Vec<Trouble>) {
        match self.garmin.fetch(|| {}) {
            Outcome::Done(fetched) => (fetched.values, fetched.troubles),
            other => panic!("{other:?}"),
        }
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path().join("life"), "desktop").unwrap()
    }

    fn value(&self, name: &str) -> Option<f64> {
        self.store().record("measure", name)?.fields.get("value")?.as_f64()
    }

    fn told(&self) -> String {
        self.garmin.state().problem.unwrap_or_default()
    }
}

fn every_text_in(folder: &Path) -> String {
    let mut all = String::new();
    for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
        all.push_str(&entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            all.push_str(&every_text_in(&entry.path()));
        } else {
            all.push_str(&String::from_utf8_lossy(&fs::read(entry.path()).unwrap()));
        }
    }
    all
}

#[test]
fn the_first_fetch_fills_a_year_and_the_second_writes_nothing_new() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    let (values, troubles) = stage.fetch();
    assert_eq!((values, troubles), (366 * 3 + 366 + 366 + 365 * 3 + 366, vec![]));
    assert!(server.count("/") < 80, "{}", server.count("/"));
    assert_eq!(stage.value("watch-sleep/2025-12-29"), Some(420.0));
    assert_eq!(stage.value("watch-sleep-start/2026-12-29"), Some(-30.0));
    assert_eq!(stage.value("watch-strength/2026-12-29"), Some(30.0));
    assert!(!stage.garmin.state().is_filling_history());
    server.forget();
    let logs = every_text_in(&stage.folder.path().join("life"));
    assert_eq!(stage.fetch(), (0, vec![]));
    assert_eq!(server.count("/"), 6);
    assert_eq!(every_text_in(&stage.folder.path().join("life")), logs);
}

#[test]
fn a_corrected_day_is_corrected_once_and_a_typed_value_is_left_alone() {
    let seconds = Arc::new(AtomicUsize::new(25200));
    let now = seconds.clone();
    let server = Server::start(move |asked| {
        let mut nights = if asked.is(SLEEP) { nights(asked) } else { return usual(asked) };
        for night in nights.as_array_mut().unwrap() {
            if night["calendarDate"] == "2026-12-28" {
                night["sleepTimeSeconds"] = json!(now.load(Ordering::Relaxed));
            }
        }
        Answer::json(&nights)
    });
    let stage = Stage::connected(&server);
    let typed = fields! { "name": "sleep", "day": "2026-12-28", "value": 400, "unit": "min" };
    stage.store().commit(Author::Me, vec![Change::create("measure", typed)]).unwrap();
    stage.fetch();
    seconds.store(27000, Ordering::Relaxed);
    assert_eq!(stage.fetch(), (1, vec![]));
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(450.0));
    assert_eq!(stage.value("sleep/2026-12-28"), Some(400.0));
    let undone = stage.store().undo(Author::Me).unwrap().unwrap();
    assert_eq!(undone.reference, "sleep/2026-12-28");
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(450.0));
}

#[test]
fn the_first_fetch_goes_on_where_it_stopped() {
    let left = Arc::new(AtomicI64::new(23));
    let counter = left.clone();
    let server = Server::start(move |asked| {
        let is_out = counter.fetch_sub(1, Ordering::Relaxed) <= 0;
        if is_out { Answer { is_cut: true, ..Answer::of(0) } } else { usual(asked) }
    });
    let stage = Stage::connected(&server);
    let (first, troubles) = stage.fetch();
    assert_eq!(troubles, [Trouble::Silent]);
    assert!(first > 0 && stage.garmin.state().is_filling_history());
    assert!(stage.told().contains("Your numbers are from 29 Dec"), "{}", stage.told());
    left.store(1000, Ordering::Relaxed);
    let (second, troubles) = stage.fetch();
    assert_eq!((first + second, troubles), (366 * 6 + 365 * 3, vec![]));
    assert_eq!(stage.told(), "");
}

#[test]
fn without_a_connection_nothing_is_lost_and_the_page_says_from_when_the_numbers_are() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    stage.fetch();
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let away = Stage::garmin(stage.folder.path(), &stage.keys, &stage.minutes, &format!("http://{closed}"));
    let Outcome::Done(fetched) = away.fetch(|| {}) else { panic!() };
    assert_eq!(fetched.troubles, [Trouble::Silent]);
    assert_eq!(stage.told(), "Garmin did not answer. Your numbers are from 29 Dec");
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(420.0));
}

#[test]
fn a_refused_key_is_not_tried_again_until_a_new_one_comes() {
    let is_open = Arc::new(AtomicUsize::new(1));
    let now = is_open.clone();
    let server = Server::start(move |asked| {
        if asked.is(TOKEN) && now.load(Ordering::Relaxed) == 0 { Answer::of(401) } else { usual(asked) }
    });
    let stage = Stage::connected(&server);
    is_open.store(0, Ordering::Relaxed);
    assert_eq!(stage.fetch().1, [Trouble::Refused]);
    assert!(stage.told().starts_with("Garmin does not accept this key"));
    assert!(!stage.garmin.state().is_due(
        TODAY.tomorrow().unwrap().at(9, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp(),
        SignedDuration::ZERO
    ));
    server.forget();
    assert_eq!(stage.fetch().1, [Trouble::Refused]);
    assert_eq!(server.count("/"), 0);
    let refused = stage.garmin.connect(Secret::new("wrong").unwrap(), 30).unwrap_err();
    assert!(refused.contains("does not accept this key"));
    assert_eq!(stage.keys.saved(PLACE).unwrap().reveal(), KEY);
    is_open.store(1, Ordering::Relaxed);
    stage.garmin.connect(Secret::new("the-new-one").unwrap(), 30).unwrap();
    assert_eq!(stage.fetch().1, []);
}

#[test]
fn one_new_token_is_taken_after_a_401_and_then_the_kind_is_left_out() {
    let tokens = Arc::new(AtomicUsize::new(0));
    let given = tokens.clone();
    let server = Server::start(move |asked| {
        if asked.is(TOKEN) {
            return Answer::text(&format!("token-{}", given.fetch_add(1, Ordering::Relaxed)));
        }
        if asked.key == "Bearer token-1" || asked.is(HRV) { Answer::of(401) } else { usual(asked) }
    });
    let stage = Stage::connected(&server);
    assert_eq!(stage.fetch().1, [Trouble::NotGiven(Kind::Hrv)]);
    assert_eq!(server.count(TOKEN), 2);
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(420.0));
}

#[test]
fn too_many_requests_wait_as_long_as_garmin_says() {
    let server =
        Server::start(
            |asked| {
                if asked.is(DAYS) { Answer::of(429).with("Retry-After: 3600") } else { usual(asked) }
            },
        );
    let stage = Stage::connected(&server);
    assert!(matches!(stage.fetch().1[..], [Trouble::Wait(_)]));
    assert_eq!(stage.told(), "Garmin asks to wait. Life tries again after 09:40");
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(420.0));
    server.forget();
    stage.minutes.store(59, Ordering::Relaxed);
    assert!(matches!(stage.fetch().1[..], [Trouble::Wait(_)]));
    assert_eq!(server.count("/"), 0);
    stage.minutes.store(61, Ordering::Relaxed);
    stage.fetch();
    assert!(server.count("/") > 0);
}

#[test]
fn one_failing_kind_does_not_stop_the_others_and_is_asked_again() {
    for (status, body, trouble) in [
        (403, "", Trouble::NotGiven(Kind::Sleep)),
        (400, "", Trouble::NotUnderstood(Kind::Sleep)),
        (500, "", Trouble::Broken),
        (302, "", Trouble::Broken),
        (200, "[{\"calendarDate\": \"2026-", Trouble::Half(Kind::Sleep)),
        (200, "", Trouble::Half(Kind::Sleep)),
        (200, "{\"nights\": []}", Trouble::Changed(Kind::Sleep)),
    ] {
        let is_well = Arc::new(AtomicUsize::new(0));
        let now = is_well.clone();
        let server = Server::start(move |asked| {
            if asked.is(SLEEP) && now.load(Ordering::Relaxed) == 0 {
                Answer { body: body.to_owned(), ..Answer::of(status) }
            } else {
                usual(asked)
            }
        });
        let stage = Stage::connected(&server);
        assert_eq!(stage.fetch().1, [trouble], "{status} {body}");
        assert!(!stage.told().is_empty());
        assert_eq!(stage.value("watch-steps/2026-01-05"), Some(8400.0), "{status} {body}");
        assert_eq!(stage.value("watch-sleep/2026-12-28"), None);
        is_well.store(1, Ordering::Relaxed);
        assert_eq!(stage.fetch(), (366 * 3, vec![]));
    }
}

#[test]
fn an_answer_that_breaks_off_saves_nothing_of_itself() {
    let server = Server::start(|asked| {
        let answer = usual(asked);
        if asked.is(ACTIVITIES) { Answer { is_cut: true, ..answer } } else { answer }
    });
    let stage = Stage::connected(&server);
    assert_eq!(stage.fetch().1, [Trouble::Half(Kind::Activities)]);
    assert_eq!(stage.value("watch-strength/2026-12-28"), None);
}

#[test]
fn long_lists_of_activities_are_read_to_the_end() {
    let server = Server::start(|asked| {
        if !asked.is(ACTIVITIES) {
            return usual(asked);
        }
        let all: Vec<Value> = (0..230)
            .map(|id| {
                let kind = if id == 229 { "strength_training" } else { "walking" };
                json!({ "activityId": id, "startTimeLocal": "2026-12-28 10:00:00", "duration": 600, "activityType": { "typeKey": kind } })
            })
            .collect();
        let start = asked.part("start").unwrap().parse::<usize>().unwrap();
        Answer::json(&all.into_iter().skip(start).take(99).collect())
    });
    let stage = Stage::connected(&server);
    stage.fetch();
    assert_eq!(stage.value("watch-strength/2026-12-28"), Some(10.0));
}

#[test]
fn the_key_and_the_names_of_activities_are_in_no_file_and_the_key_goes_only_for_a_token() {
    let server = Server::start(usual);
    let stage = Stage::new(&server);
    stage.garmin.connect(Secret::new(KEY).unwrap(), 90).unwrap();
    stage.fetch();
    let files = every_text_in(stage.folder.path());
    for secret in [KEY, "head.body.sign", "Secret gym", "Home street"] {
        assert!(!files.contains(secret), "{secret}");
    }
    for asked in server.asked.lock().unwrap().iter() {
        let wanted =
            if asked.is(TOKEN) { format!("ApiKey {KEY}") } else { "Bearer head.body.sign".to_owned() };
        assert_eq!((&asked.key, asked.agent.as_str()), (&wanted, "life"));
        assert!(!asked.path.contains(KEY));
    }
}

#[test]
fn redirects_are_not_followed() {
    let stranger = Server::start(usual);
    let address = stranger.address.clone();
    let server =
        Server::start(move |asked| Answer::of(302).with(&format!("Location: {address}{}", asked.path)));
    let stage = Stage::new(&server);
    assert!(stage.garmin.connect(Secret::new(KEY).unwrap(), 90).is_err());
    assert_eq!((stranger.count("/"), server.count("/")), (0, 1));
    assert!(stage.keys.saved(PLACE).is_none() && !stage.garmin.state().is_connected);
}

#[test]
fn without_a_state_file_the_password_storage_is_not_asked() {
    let server = Server::start(usual);
    let stage = Stage::new(&server);
    stage.keys.save(PLACE, Secret::new(KEY).unwrap()).unwrap();
    assert_eq!(stage.garmin.fetch(|| {}), Outcome::NotConnected);
    assert!(stage.garmin.check().is_err());
    assert_eq!(server.count("/"), 0);
}

#[test]
fn a_locked_password_storage_is_told() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    stage.keys.forget(PLACE).unwrap();
    assert_eq!(stage.fetch().1, [Trouble::Locked]);
    assert!(stage.told().contains("Unlock it and press r"));
    assert_eq!(server.count("/"), 0);
}

#[test]
fn disconnecting_keeps_the_numbers_and_forgets_the_key_also_during_a_fetch() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    let mut steps = 0;
    let outcome = stage.garmin.fetch(|| {
        steps += 1;
        if steps == 2 {
            stage.garmin.disconnect().unwrap();
        }
    });
    assert_eq!((outcome, steps), (Outcome::NotConnected, 2));
    assert!(stage.keys.saved(PLACE).is_none() && !stage.garmin.state().is_connected);
    assert_eq!(stage.value("watch-sleep/2026-12-28"), Some(420.0));
}

#[test]
fn a_new_key_saved_while_the_old_one_is_refused_is_not_marked_refused() {
    let is_closed = Arc::new(AtomicI64::new(0));
    let closed = is_closed.clone();
    let server = Server::start(move |asked| match closed.load(Ordering::Relaxed) {
        0 => usual(asked),
        _ => Answer::of(401),
    });
    let stage = Stage::connected(&server);
    let mut is_renewed = false;
    let outcome = stage.garmin.fetch(|| {
        if !is_renewed {
            is_renewed = true;
            let renew = || stage.garmin.connect(Secret::new("new-key").unwrap(), 365);
            thread::scope(|scope| scope.spawn(renew).join().unwrap()).unwrap();
            is_closed.store(1, Ordering::Relaxed);
        }
    });
    assert!(matches!(outcome, Outcome::Done(fetched) if fetched.troubles == [Trouble::Refused]));
    let state = stage.garmin.state();
    assert!(state.is_connected && !state.is_refused && state.problem.is_none(), "{state:?}");
}

#[test]
fn two_programs_do_not_fetch_at_once() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    let other = Stage::garmin(stage.folder.path(), &stage.keys, &stage.minutes, &server.address);
    let mut seen = Vec::new();
    stage.garmin.fetch(|| seen.push(other.fetch(|| {})));
    assert!(seen.len() > 5 && seen.iter().all(|outcome| *outcome == Outcome::Busy));
}

#[test]
fn a_key_that_ends_in_a_week_is_told_and_a_short_token_brings_the_end_near() {
    let server = Server::start(usual);
    let stage = Stage::new(&server);
    stage.garmin.connect(Secret::new(KEY).unwrap(), 30).unwrap();
    let state = stage.garmin.state();
    assert_eq!(state.key_ends, Some(date(2027, 1, 28)));
    assert_eq!(state.key_ends_soon(date(2027, 1, 20)), None);
    assert_eq!(state.key_ends_soon(date(2027, 1, 21)), Some(date(2027, 1, 28)));
    let short = Server::start(|asked| {
        if asked.is(TOKEN) {
            Answer::text("eyJhbGciOiJub25lIn0.eyJleHAiOjE3OTg1NDkyMDB9.x")
        } else {
            usual(asked)
        }
    });
    let stage = Stage::new(&short);
    stage.garmin.connect(Secret::new(KEY).unwrap(), 365).unwrap();
    assert_eq!(stage.garmin.state().key_ends, Some(TODAY));
}

#[test]
fn a_check_tells_the_form_of_every_answer_and_no_value() {
    let server = Server::start(usual);
    let stage = Stage::connected(&server);
    let told = format!("{:?}", stage.garmin.check().unwrap());
    assert!(told.contains("[].sleepTimeSeconds: whole number") && told.contains("Life can read it"));
    for value in ["25200", "42.84", "8400", "gym", "2026"] {
        assert!(!told.contains(value), "{value} in {told}");
    }
    assert_eq!(stage.store().event_count(), 0);
}
