use super::*;
use life_tui::voxtype::{Orders, Phase, Voxtype, Watch};
use opentui::input::{Event, KeyCode, KeyEvent};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Instant;

const DANGEROUS: &str = "dd x u > ! 7 q y delete Дд";
const PATIENCE: Duration = Duration::from_secs(5);
const AFTER_THE_LAST_LETTER: Duration = Duration::from_millis(900);
const NOBODY: u32 = u32::MAX;

pub(crate) struct Daemon {
    runtime: TempDir,
    process: Option<Child>,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(process) = &mut self.process {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}

impl Daemon {
    fn asleep() -> Self {
        Self { runtime: TempDir::new().unwrap(), process: None }
    }

    pub(crate) fn ready() -> Self {
        let mut daemon = Self::asleep();
        daemon.wake();
        daemon
    }

    fn folder(&self) -> PathBuf {
        self.runtime.path().join("voxtype")
    }

    fn program(&self) -> PathBuf {
        self.folder().join("voxtype")
    }

    fn wake(&mut self) {
        fs::create_dir(self.folder()).unwrap();
        symlink(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/voice/stub-voxtype"), self.program())
            .unwrap();
        let named_so = self.folder().join("voxtype-daemon");
        symlink("/bin/sh", &named_so).unwrap();
        let process = Command::new(named_so).args(["-c", "read end"]).stdin(Stdio::piped()).spawn().unwrap();
        let name = format!("/proc/{}/comm", process.id());
        while fs::read_to_string(&name).unwrap().trim() != "voxtype-daemon" {
            thread::sleep(Duration::from_millis(1));
        }
        self.runs_as(process.id());
        self.process = Some(process);
        self.becomes("idle");
    }

    fn runs_as(&self, process: u32) {
        fs::write(self.folder().join("voxtype.lock"), process.to_string()).unwrap();
    }

    fn becomes(&self, state: &str) {
        let new = self.folder().join("state.tmp");
        fs::write(&new, state).unwrap();
        fs::rename(new, self.folder().join("state")).unwrap();
    }

    fn will_hear(&self, words: &str) {
        fs::write(self.folder().join("words"), words).unwrap();
    }

    fn refuses(&self) {
        fs::write(self.folder().join("refuses"), "").unwrap();
    }

    fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.folder().join("asked")).unwrap_or_default();
        asked.lines().map(|line| line.split(" --").next().unwrap().to_owned()).collect()
    }

    fn voxtype(&self) -> Voxtype {
        Voxtype::new(self.folder(), self.program())
    }

    pub(crate) fn stage(&self, page: Page) -> Stage {
        VOXTYPE.replace(Some(self.voxtype()));
        let stage = Stage::demo(page);
        VOXTYPE.replace(None);
        stage
    }
}

impl Stage {
    fn waits_for(&self, words: &str) {
        let is_shown = self.app.wait_until(PATIENCE, || self.shows(words));
        assert!(is_shown, "no {words:?} in\n{}", self.app.text());
    }

    fn hears(&self, daemon: &Daemon) {
        daemon.becomes("recording");
        self.waits_for("● Listening");
    }

    fn writes(&self, daemon: &Daemon) {
        daemon.becomes("transcribing");
        self.waits_for("Writing it down");
    }

    fn is_told_that_it_ended(&self, daemon: &Daemon) {
        daemon.becomes("idle");
        self.gives_the_news_time();
    }

    fn gives_the_news_time(&self) {
        thread::sleep(Duration::from_millis(60));
        self.app.idle(AFTER_THE_LAST_LETTER);
    }

    pub(crate) fn typed_by_voxtype(&self, daemon: &Daemon, words: &str) {
        self.hears(daemon);
        self.writes(daemon);
        self.app.type_text(words);
        self.is_told_that_it_ended(daemon);
    }

    fn place_of_words(&self, words: &str) -> (u16, u16) {
        let frame = self.app.text();
        let found = frame.lines().zip(0..).find_map(|(row, y)| Some((row.split_once(words)?.0, y)));
        let (before, y) = found.unwrap_or_else(|| panic!("no {words:?} in\n{frame}"));
        (before.chars().count() as u16 + 1, y)
    }

    fn presses_without_a_pause(&self, keys: &[&str]) {
        for key in keys {
            self.app.press(key);
        }
    }

    fn looks_away(&self, is_away: bool) {
        self.app.event(Event::Focus(!is_away));
    }
}

#[test]
fn spoken_letters_land_in_a_line_that_opens_by_itself_and_never_act_on_the_page() {
    for page in Page::ALL {
        let daemon = Daemon::ready();
        let stage = daemon.stage(page);
        let (events, before) = (stage.saved_events(), stage.page());
        stage.typed_by_voxtype(&daemon, DANGEROUS);
        assert_eq!(stage.ui.capture_text(), DANGEROUS, "{page:?}");
        assert_eq!((stage.saved_events(), stage.page()), (events, before), "{page:?}");
        assert!(stage.ui.is_typing());
    }
}

#[test]
fn a_letter_that_comes_together_with_the_signal_lands_in_the_line() {
    for _ in 0..50 {
        let daemon = Daemon::ready();
        let stage = daemon.stage(Page::Tasks);
        let events = stage.saved_events();
        daemon.becomes("recording");
        stage.app.type_text("dd");
        assert_eq!((stage.ui.capture_text().as_str(), stage.saved_events()), ("dd", events));
    }
}

#[test]
fn letters_that_come_before_life_has_drawn_anything_land_in_the_line_too() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    for state in ["recording", "transcribing", "idle"] {
        daemon.becomes(state);
        thread::sleep(Duration::from_millis(60));
    }
    stage.app.type_text(DANGEROUS);
    assert_eq!((stage.ui.capture_text().as_str(), stage.saved_events()), (DANGEROUS, events));
}

#[test]
fn life_that_starts_while_voxtype_already_listens_opens_the_line() {
    let daemon = Daemon::ready();
    daemon.becomes("recording");
    let stage = daemon.stage(Page::Tasks);
    stage.waits_for("● Listening");
    stage.app.type_text(DANGEROUS);
    assert_eq!(stage.ui.capture_text(), DANGEROUS);
}

#[test]
fn voxtype_that_starts_after_life_is_noticed() {
    let mut daemon = Daemon::asleep();
    let stage = daemon.stage(Page::Tasks);
    thread::sleep(Duration::from_millis(60));
    daemon.wake();
    stage.typed_by_voxtype(&daemon, DANGEROUS);
    assert_eq!(stage.ui.capture_text(), DANGEROUS);
}

#[test]
fn live_typing_while_voxtype_still_listens_lands_in_the_line() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    daemon.becomes("streaming");
    stage.waits_for("● Listening");
    stage.app.type_text("dd one ");
    stage.app.idle(Duration::from_secs(2));
    stage.app.type_text("dd two");
    assert_eq!(stage.ui.capture_text(), "dd one dd two");
}

#[test]
fn a_very_long_text_arrives_whole() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let long = "купить dd молоко u 4.50 ".repeat(400);
    let began = Instant::now();
    stage.typed_by_voxtype(&daemon, &long);
    assert_eq!(stage.ui.capture_text(), long);
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
}

#[test]
fn new_lines_tabs_and_a_typed_enter_become_spaces_until_the_whole_text_is_there() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    stage.hears(&daemon);
    stage.app.type_text("Call Olga\ndd\tu");
    daemon.becomes("idle");
    thread::sleep(Duration::from_millis(60));
    stage.app.type_text(" x\n");
    assert_eq!((stage.ui.capture_text().as_str(), stage.saved_events()), ("Call Olga dd u x ", events));
    stage.app.idle(AFTER_THE_LAST_LETTER);
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing() && stage.saved_events() > events);
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Call Olga dd u x"));
}

#[test]
fn a_spoken_sentence_shows_its_day_and_time_before_it_is_saved_with_them() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.typed_by_voxtype(&daemon, "Call Nora, tomorrow at ten.");
    assert!(stage.shows("10:00") && stage.shows("28 Dec"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(stage.shows("Added task: 10:00 Call Nora, tomorrow"), "{}", stage.app.text());
}

#[test]
fn letters_with_a_held_alt_are_still_letters() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    for key in ["alt+d", "alt+d", "alt+b"] {
        stage.app.press(key);
    }
    assert_eq!(stage.ui.capture_text(), "ddb");
}

#[test]
fn an_empty_result_says_so_and_keeps_the_line_open_for_late_letters() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    stage.typed_by_voxtype(&daemon, "");
    assert!(stage.shows("Nothing was heard"), "{}", stage.app.text());
    stage.app.idle(Duration::from_secs(30));
    stage.app.type_text("dd");
    assert_eq!((stage.ui.capture_text().as_str(), stage.saved_events()), ("dd", events));
}

#[test]
fn escape_cancels_the_recording_and_what_still_comes_is_dropped() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    daemon.refuses();
    stage.hears(&daemon);
    stage.app.press("escape");
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record cancel"]));
    daemon.becomes("transcribing");
    thread::sleep(Duration::from_millis(60));
    stage.app.type_text(DANGEROUS);
    assert!(
        !stage.ui.is_typing() && stage.shows("Keys act again when voxtype has ended"),
        "{}",
        stage.app.text()
    );
    stage.is_told_that_it_ended(&daemon);
    assert_eq!(stage.saved_events(), events);
    stage.press(&["2", "7"]);
    assert_eq!(stage.page(), Page::Money);
    stage.hears(&daemon);
}

#[test]
fn a_voxtype_that_hangs_is_asked_to_cancel_once_and_the_keys_come_back_after_two_seconds() {
    for state in ["recording", "transcribing"] {
        let daemon = Daemon::ready();
        let stage = daemon.stage(Page::Tasks);
        daemon.refuses();
        daemon.becomes(state);
        assert!(stage.app.wait_until(PATIENCE, || stage.ui.is_typing()));
        for key in ["escape", "7", "d", "d", "escape", "x"] {
            stage.app.press(key);
        }
        assert_eq!(stage.page(), Page::Tasks);
        assert!(stage.shows("after 2 seconds at most"), "{}", stage.app.text());
        stage.app.idle(Duration::from_secs(2));
        stage.press(&["7"]);
        stage.app.idle(Duration::from_millis(50));
        assert_eq!(stage.page(), Page::Money, "{state}");
        stage.press(&["a"]);
        stage.app.idle(Duration::from_millis(50));
        stage.app.type_text("Buy milk");
        stage.app.idle(Duration::from_millis(50));
        stage.press(&["enter"]);
        assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Buy milk"));
        assert!(stage.app.wait_until(PATIENCE, || !daemon.asked().is_empty()));
        assert_eq!(daemon.asked(), ["record cancel"]);
    }
}

#[test]
fn text_that_a_hung_voxtype_types_after_all_never_acts_on_the_page() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    daemon.refuses();
    stage.hears(&daemon);
    stage.press(&["escape"]);
    stage.app.idle(Duration::from_secs(60));
    stage.app.type_text(DANGEROUS);
    stage.app.type_text("\ndd\n");
    stage.app.idle(Duration::from_millis(50));
    assert_eq!((stage.saved_events(), stage.page(), stage.ui.is_typing()), (events, Page::Tasks, false));
}

#[test]
fn a_dictation_that_never_ends_gives_the_keys_back_without_escape_and_loses_no_late_word() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    stage.hears(&daemon);
    stage.writes(&daemon);
    stage.app.type_text("Buy milk");
    stage.app.idle(Duration::from_secs(121));
    assert!(stage.shows("voxtype does not answer"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing() && stage.saved_events() > events);
    let events = stage.saved_events();
    stage.app.idle(Duration::from_secs(1));
    stage.app.type_text(DANGEROUS);
    stage.is_told_that_it_ended(&daemon);
    assert_eq!((stage.ui.capture_text().as_str(), stage.saved_events()), (DANGEROUS, events));
}

#[test]
fn ctrl_c_leaves_life_also_while_voxtype_hangs() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    daemon.refuses();
    stage.hears(&daemon);
    stage.app.press("ctrl+c");
    assert!(!stage.ui.is_typing() && !stage.app.is_quitting());
    stage.app.press("ctrl+c");
    assert!(stage.app.is_quitting());
}

#[test]
fn escape_before_voxtype_has_begun_cancels_the_recording_when_it_begins() {
    let daemon = Daemon::ready();
    fs::write(daemon.folder().join("starts-slowly"), "").unwrap();
    let stage = daemon.stage(Page::Tasks);
    stage.app.wait_until(Duration::from_millis(60), || false);
    stage.press(&["a", "space"]);
    stage.app.idle(Duration::from_millis(50));
    stage.press(&["escape"]);
    assert!(daemon.asked().is_empty());
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record start", "record cancel"]));
    stage.gives_the_news_time();
    assert!(!stage.ui.is_typing() && daemon.voxtype().phase() == Phase::Silent);
    stage.press(&["7"]);
    assert_eq!(stage.page(), Page::Money);
    assert_eq!(daemon.asked().len(), 2);
}

#[test]
fn a_recording_cancelled_in_voxtype_frees_the_keys() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    stage.is_told_that_it_ended(&daemon);
    assert!(stage.shows("Nothing was heard"));
    stage.press(&["escape", "7"]);
    assert_eq!(stage.page(), Page::Money);
    assert!(daemon.asked().is_empty());
}

#[test]
fn a_crash_of_voxtype_is_said_and_frees_the_keys() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    daemon.runs_as(NOBODY);
    stage.app.wait_until(Duration::from_secs(1), || false);
    stage.app.idle(AFTER_THE_LAST_LETTER);
    assert!(stage.shows("voxtype has stopped"), "{}", stage.app.text());
    stage.press(&["escape", "7"]);
    assert_eq!(stage.page(), Page::Money);
}

#[test]
fn another_program_with_the_number_of_a_dead_voxtype_is_not_voxtype() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    daemon.runs_as(std::process::id());
    daemon.becomes("recording");
    assert_eq!(daemon.voxtype().phase(), Phase::Absent);
    stage.gives_the_news_time();
    stage.press(&["7"]);
    assert_eq!(stage.page(), Page::Money);
}

#[test]
fn a_dictation_that_ends_before_the_follower_looks_still_frees_the_keys() {
    let (tell, told) = channel();
    let daemon = Daemon::ready();
    let watch = Watch::over(daemon.voxtype(), move |phase| tell.send(phase).is_ok());
    for _ in 0..200 {
        daemon.becomes("recording");
        watch.look();
        daemon.becomes("idle");
        let last = || told.try_iter().last();
        let began = Instant::now();
        let mut heard = last();
        while heard != Some(Phase::Silent) && began.elapsed() < PATIENCE {
            thread::sleep(Duration::from_millis(1));
            heard = last().or(heard);
        }
        assert_eq!(heard, Some(Phase::Silent));
    }
}

#[test]
fn a_cancel_never_overtakes_a_start_that_takes_long() {
    let daemon = Daemon::ready();
    fs::write(daemon.folder().join("starts-slowly"), "").unwrap();
    let orders = Orders::to(daemon.voxtype());
    orders.start_into(&daemon.voxtype().file_for_words(), || {});
    orders.cancel();
    let began = Instant::now();
    while daemon.asked().len() < 2 && began.elapsed() < PATIENCE {
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(60));
    assert_eq!(daemon.asked(), ["record start", "record cancel"]);
    assert_eq!(daemon.voxtype().phase(), Phase::Silent);
}

#[test]
fn without_voxtype_nothing_is_different() {
    let daemon = Daemon::asleep();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["7"]);
    assert_eq!(stage.page(), Page::Money);
    stage.press(&["a", "space"]);
    assert_eq!(stage.ui.capture_text(), " ");
}

#[test]
fn only_the_window_with_the_focus_opens_a_line() {
    let daemon = Daemon::ready();
    let (here, there) = (daemon.stage(Page::Tasks), daemon.stage(Page::Tasks));
    there.looks_away(true);
    here.typed_by_voxtype(&daemon, "dd");
    there.gives_the_news_time();
    assert_eq!(here.ui.capture_text(), "dd");
    assert!(!there.ui.is_typing());
}

#[test]
fn a_window_that_gets_the_focus_before_the_text_opens_its_line_then() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.looks_away(true);
    daemon.becomes("transcribing");
    stage.gives_the_news_time();
    assert!(!stage.ui.is_typing());
    stage.looks_away(false);
    stage.app.type_text(DANGEROUS);
    assert_eq!(stage.ui.capture_text(), DANGEROUS);
}

#[test]
fn words_said_over_a_window_without_a_line_are_kept() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    stage.ui.perform(Act::Settings);
    assert!(stage.ui.is_typing());
    daemon.becomes("recording");
    thread::sleep(Duration::from_millis(60));
    stage.app.type_text(DANGEROUS);
    stage.is_told_that_it_ended(&daemon);
    assert_eq!(stage.saved_events(), events);
    stage.press(&["escape"]);
    assert!(stage.shows("Close any open window. Press a, then Up"), "{}", stage.app.text());
    stage.press(&["a", "up"]);
    assert_eq!(stage.ui.capture_text(), DANGEROUS);
}

#[test]
fn no_kept_word_is_lost_to_another_dictation_or_to_a_line_that_was_left() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("Old draft");
    stage.press(&["escape"]);
    stage.ui.perform(Act::Settings);
    for words in ["first words", "second words"] {
        daemon.becomes("recording");
        thread::sleep(Duration::from_millis(60));
        stage.app.type_text(words);
        stage.is_told_that_it_ended(&daemon);
    }
    stage.press(&["escape", "a"]);
    stage.app.type_text("Newer draft");
    stage.press(&["escape", "a", "up"]);
    assert_eq!(stage.ui.capture_text(), "Old draft first words second words Newer draft");
    stage.press(&["escape", "a"]);
    stage.app.type_text("Typed");
    stage.press(&["escape", "a", "up"]);
    assert_eq!(stage.ui.capture_text(), "Typed");
}

#[test]
fn a_text_that_voxtype_pastes_over_a_window_without_a_line_is_kept() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    let events = stage.saved_events();
    stage.ui.perform(Act::Settings);
    daemon.becomes("recording");
    thread::sleep(Duration::from_millis(60));
    daemon.becomes("transcribing");
    stage.app.paste("Call Olga\non Friday");
    stage.is_told_that_it_ended(&daemon);
    assert_eq!(stage.saved_events(), events);
    stage.press(&["escape", "a", "up"]);
    assert_eq!(stage.ui.capture_text(), "Call Olga on Friday");
}

#[test]
fn a_line_that_is_already_open_takes_the_words() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("Buy ");
    stage.typed_by_voxtype(&daemon, "dd bread");
    assert_eq!(stage.ui.capture_text(), "Buy dd bread");
}

#[test]
fn words_land_where_the_cursor_stood_whatever_key_dictation_has() {
    for key in ["home", "end", "left", "up", "ctrl+a", "f9"] {
        for is_before_the_signal in [true, false] {
            let daemon = Daemon::ready();
            let stage = daemon.stage(Page::Tasks);
            stage.press(&["a"]);
            stage.app.type_text("Buy  for Anna");
            stage.app.idle(Duration::from_secs(1));
            stage.press(&["left"; 9]);
            stage.app.idle(Duration::from_secs(1));
            if is_before_the_signal {
                stage.presses_without_a_pause(&[key, key]);
            }
            stage.hears(&daemon);
            stage.press(&[key, key]);
            stage.writes(&daemon);
            stage.press(&[key]);
            stage.app.type_text("bread");
            stage.is_told_that_it_ended(&daemon);
            assert_eq!(stage.ui.capture_text(), "Buy bread for Anna", "{key} {is_before_the_signal}");
        }
    }
}

#[test]
fn a_cursor_that_was_moved_long_before_the_dictation_stays_there() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("milk");
    stage.press(&["home"]);
    stage.app.idle(Duration::from_secs(1));
    stage.typed_by_voxtype(&daemon, "Buy ");
    assert_eq!(stage.ui.capture_text(), "Buy milk");
}

#[test]
fn words_for_an_answer_of_the_review_land_where_the_cursor_stood_too() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Review);
    stage.press(&["enter"]);
    assert!(stage.ui.is_typing());
    stage.app.type_text("Buy ");
    stage.app.idle(Duration::from_secs(1));
    stage.presses_without_a_pause(&["home"]);
    daemon.becomes("recording");
    thread::sleep(Duration::from_millis(60));
    stage.presses_without_a_pause(&["home"]);
    stage.app.type_text("bread");
    stage.is_told_that_it_ended(&daemon);
    assert!(stage.shows("Buy bread"), "{}", stage.app.text());
}

#[test]
fn space_on_an_empty_line_starts_and_ends_speaking_and_the_file_writes_once() {
    let daemon = Daemon::ready();
    daemon.will_hear("Call Olga\non Friday\n");
    let stage = daemon.stage(Page::Tasks);
    stage.app.wait_until(Duration::from_millis(60), || false);
    stage.press(&["a", "space"]);
    stage.waits_for("● Listening");
    stage.press(&["space"]);
    assert!(stage.app.wait_until(PATIENCE, || !stage.ui.capture_text().is_empty()));
    stage.app.idle(AFTER_THE_LAST_LETTER);
    assert_eq!(stage.ui.capture_text(), "Call Olga on Friday");
    assert_eq!(daemon.asked(), ["record start", "record stop"]);
    assert_eq!(daemon.voxtype().phase(), Phase::Silent);
    let file = daemon.voxtype().file_for_words();
    assert!(!file.exists() && !file.with_extension("txt.done").exists());
}

#[test]
fn speaking_is_told_in_the_border_and_in_the_list_of_keys_only_beside_voxtype() {
    let daemon = Daemon::ready();
    daemon.will_hear("Call Olga");
    let stage = daemon.stage(Page::Tasks);
    stage.gives_the_news_time();
    stage.press(&["?"]);
    assert!(stage.shows("a Space speak instead of typing"), "{}", stage.app.text());
    stage.press(&["escape", "a"]);
    let (x, y) = stage.place_of_words("Space speak");
    stage.app.click(x, y);
    stage.waits_for("● Listening. Space ends it");
    let (x, y) = stage.place_of_words("Space stop");
    stage.app.click(x, y);
    assert!(stage.app.wait_until(PATIENCE, || stage.ui.capture_text() == "Call Olga"));
    stage.app.idle(AFTER_THE_LAST_LETTER);
    assert!(!stage.shows("Space speak") && !stage.shows("Space stop"));
    stage.press(&["escape"]);
    stage.hears(&daemon);
    assert!(stage.shows("End it with your dictation key") && !stage.shows("Space stop"));
    let without = Stage::demo(Page::Tasks);
    without.press(&["?"]);
    assert!(without.shows("add anything") && !without.shows("speak instead"));
    without.press(&["escape", "a"]);
    assert!(!without.shows("Space speak"));
}

#[test]
fn a_click_on_close_throws_the_dictation_away_like_escape() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    let (x, y) = stage.place_of_words("Esc close");
    stage.app.click(x, y);
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record cancel"]));
    stage.gives_the_news_time();
    assert!(!stage.ui.is_typing());
}

#[test]
fn a_dictation_begun_with_its_own_key_is_never_asked_for_a_file() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    stage.app.type_text(" hello");
    stage.is_told_that_it_ended(&daemon);
    assert_eq!(stage.ui.capture_text(), " hello");
    assert!(daemon.asked().is_empty());
}

#[test]
fn a_space_in_the_middle_of_fast_letters_does_not_turn_on_the_microphone() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.app.wait_until(Duration::from_millis(60), || false);
    stage.press(&["a"]);
    stage.app.type_text(" hello");
    stage.gives_the_news_time();
    assert!(daemon.asked().is_empty());
    assert_eq!(stage.ui.capture_text(), " hello");
}

#[test]
fn leaving_life_during_a_recording_begun_with_space_ends_it_and_leaves_no_file() {
    for is_slow in [false, true] {
        let daemon = Daemon::ready();
        if is_slow {
            fs::write(daemon.folder().join("starts-slowly"), "").unwrap();
        }
        let stage = daemon.stage(Page::Tasks);
        stage.app.wait_until(Duration::from_millis(60), || false);
        stage.press(&["a", "space"]);
        stage.app.idle(Duration::from_millis(50));
        if !is_slow {
            stage.waits_for("● Listening");
        }
        let file = daemon.voxtype().file_for_words();
        fs::write(&file, "half a sentence").unwrap();
        stage.ui.keep_what_is_typed();
        assert_eq!(daemon.asked(), ["record start", "record cancel"]);
        assert_eq!((daemon.voxtype().phase(), file.exists()), (Phase::Silent, false));
    }
}

#[test]
fn leaving_life_does_not_end_a_recording_that_life_did_not_begin() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    stage.ui.keep_what_is_typed();
    thread::sleep(Duration::from_millis(60));
    assert!(daemon.asked().is_empty());
}

#[test]
fn a_voxtype_that_does_not_start_is_said() {
    let daemon = Daemon::ready();
    daemon.refuses();
    let stage = daemon.stage(Page::Tasks);
    stage.app.wait_until(Duration::from_millis(60), || false);
    stage.press(&["a", "space"]);
    stage.waits_for("voxtype did not start");
    stage.app.key(KeyEvent::from(KeyCode::Char('d')));
    assert_eq!(stage.ui.capture_text(), "d");
}

#[test]
fn a_silent_voxtype_wakes_the_interface_no_more_than_none() {
    let daemon = Daemon::ready();
    let (with, without) = (daemon.stage(Page::Cockpit), Stage::demo(Page::Cockpit));
    let minute = Duration::from_secs(60);
    let (with, without) = (with.app.idle(minute), without.app.idle(minute));
    assert_eq!((with.frames, with.wakeups), (without.frames, without.wakeups));
}

#[test]
fn a_recording_begun_with_space_that_never_ends_leaves_the_space_key_to_the_line() {
    for (state, silence, asked) in
        [("transcribing", 121, vec!["record start", "record stop"]), ("recording", 601, vec!["record start"])]
    {
        let daemon = Daemon::ready();
        let stage = daemon.stage(Page::Tasks);
        stage.app.wait_until(Duration::from_millis(60), || false);
        stage.press(&["a", "space"]);
        stage.waits_for("● Listening");
        if state == "transcribing" {
            fs::write(daemon.folder().join("refuses"), "").unwrap();
            stage.press(&["space"]);
            assert!(stage.app.wait_until(PATIENCE, || daemon.asked().len() == 2));
            stage.writes(&daemon);
        }
        stage.app.idle(Duration::from_secs(silence));
        assert!(stage.shows("voxtype does not answer"), "{}", stage.app.text());
        for letter in "Buy milk now".chars() {
            stage.app.idle(Duration::from_millis(120));
            stage.app.type_text(&letter.to_string());
        }
        thread::sleep(Duration::from_millis(100));
        assert_eq!(stage.ui.capture_text(), "Buy milk now", "{state}");
        assert_eq!(daemon.asked(), asked, "{state}");
    }
}

#[test]
fn a_dictation_undoes_only_the_last_press_just_before_it() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("Buy for Anna");
    for _ in 0..9 {
        stage.app.idle(Duration::from_millis(60));
        stage.presses_without_a_pause(&["left"]);
    }
    stage.app.idle(Duration::from_millis(200));
    stage.typed_by_voxtype(&daemon, "-");
    assert_eq!(stage.ui.capture_text(), "Buy- for Anna");
    for _ in 0..3 {
        stage.app.idle(Duration::from_millis(60));
        stage.presses_without_a_pause(&["left"]);
    }
    stage.typed_by_voxtype(&daemon, "+");
    assert_eq!(stage.ui.capture_text(), "Bu+y- for Anna");
}

#[test]
fn words_land_where_the_cursor_stood_in_a_field_of_a_form_too() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.press(&["e", "tab", "end"]);
    stage.app.idle(Duration::from_secs(1));
    stage.presses_without_a_pause(&["home"]);
    daemon.becomes("recording");
    thread::sleep(Duration::from_millis(60));
    stage.app.type_text(" today");
    stage.is_told_that_it_ended(&daemon);
    assert!(stage.shows("Back up the photos today"), "{}", stage.app.text());
}

#[test]
fn every_field_for_typing_is_known_to_the_dictation() {
    const KNOWN: [&str; 14] = [
        "ask.rs input: Textarea",
        "form.rs input: Input",
        "ui.rs input: Input",
        "ui/answers.rs text: Textarea",
        "ui/birth.rs line: Input",
        "ui/choose.rs input: Input",
        "ui/find.rs input: Input",
        "ui/health.rs line: Input",
        "ui/sheet.rs input: Input",
        "ui/sheet.rs pad: Textarea",
        "ui/sheet.rs secret: Input",
        "ui/voice/cursor.rs Line(Input)",
        "ui/writing.rs line: Input",
        "ui/writing.rs text: Textarea",
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut folders, mut found) = (vec![root.clone()], Vec::new());
    while let Some(folder) = folders.pop() {
        for path in folder.read_dir().unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(&root).unwrap().display().to_string();
            for line in fs::read_to_string(&path).unwrap_or_default().lines() {
                let field = line.trim().trim_start_matches("pub(super) ").trim_start_matches("pub ");
                let field = field.trim_end_matches(',');
                let is_field = [": Input", ": Textarea", "(Input)"].iter().any(|kind| field.ends_with(kind));
                if is_field {
                    found.push(format!("{name} {field}"));
                }
            }
        }
    }
    found.sort();
    assert_eq!(found, KNOWN, "give a new field to field_in_use in ui/voice/cursor.rs, then name it here");
}

#[test]
fn kept_words_that_opened_a_line_come_back_after_escape() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.looks_away(true);
    daemon.becomes("recording");
    thread::sleep(Duration::from_millis(60));
    stage.app.type_text("Buy milk");
    stage.is_told_that_it_ended(&daemon);
    assert_eq!(stage.ui.capture_text(), "Buy milk");
    stage.press(&["escape"]);
    assert!(!stage.ui.is_typing());
    stage.press(&["a", "up"]);
    assert_eq!(stage.ui.capture_text(), "Buy milk");
}

#[test]
fn a_held_key_acts_on_the_page_while_voxtype_hangs() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Tasks);
    stage.hears(&daemon);
    stage.writes(&daemon);
    stage.app.idle(Duration::from_secs(121));
    stage.press(&["escape"]);
    assert!(!stage.ui.is_typing());
    let mut held = KeyEvent::from(KeyCode::Char('j'));
    held.kind = opentui::input::KeyEventKind::Repeat;
    for _ in 0..5 {
        stage.app.event(Event::Key(held));
    }
    stage.is_told_that_it_ended(&daemon);
    assert!(!stage.ui.is_typing(), "{}", stage.app.text());
}
