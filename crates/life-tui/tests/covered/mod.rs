use super::*;

fn with_nothing_saved_yet() -> Stage {
    Stage::open(130, 40, echo, TempDir::new().unwrap(), false)
}

fn with_the_page_under(keys: &[&str]) -> Stage {
    let stage = Stage::new(130, 40, echo);
    let page = stage.app.text();
    stage.press(keys);
    assert_ne!(stage.app.text(), page, "{keys:?} open nothing");
    stage
}

fn keys_must_stay_in_the_window(stage: &Stage, what: &str) {
    let under = stage.app.text();
    stage.press(&["ctrl+l"]);
    let must_hold = |wanted: &str, key: &str| {
        assert_eq!(stage.ui.asked_text(), wanted, "{key:?} over {what}\n{}", stage.app.text());
    };
    for letter in (' '..='~').chain(['я', 'ё', 'Ж']) {
        stage.app.type_text(&letter.to_string());
        must_hold(&letter.to_string(), &letter.to_string());
        stage.app.press("backspace");
        must_hold("", "backspace");
    }
    stage.app.type_text("xy");
    for key in ["left", "right", "up", "down", "tab", "shift+tab", "home", "end", "delete"] {
        stage.app.press(key);
        must_hold("xy", key);
    }
    stage.press(&["enter"]);
    must_hold("", "enter");
    stage.wait_for_the_end();
    stage.must_show(&["Hello from the agent"]);
    stage.press(&["ctrl+l"]);
    assert_eq!(stage.app.text(), under, "{what} is another one after the keys of the window");
}

#[test]
fn no_key_of_the_window_reaches_the_setup_of_the_first_start() {
    let stage = with_nothing_saved_yet();
    stage.must_show(&["Let's set up your control panel"]);
    keys_must_stay_in_the_window(&stage, "the setup");
    stage.press(&["enter"]);
    stage.must_show(&["2 of 11"]);
}

#[test]
fn no_key_of_the_window_reaches_what_is_open_under_it() {
    keys_must_stay_in_the_window(&with_the_page_under(&["s"]), "Settings");
    keys_must_stay_in_the_window(&with_the_page_under(&["?"]), "help");
    keys_must_stay_in_the_window(&with_the_page_under(&["/"]), "search");
    keys_must_stay_in_the_window(&with_the_page_under(&["a"]), "the add line");
    let stage = with_the_page_under(&["a"]);
    stage.app.type_text("goal");
    stage.press(&["enter"]);
    keys_must_stay_in_the_window(&stage, "a form");
}

#[test]
fn a_page_that_takes_the_keys_for_itself_gives_them_back_to_the_window() {
    let stage = with_the_page_under(&["/"]);
    stage.press(&["ctrl+l"]);
    stage.app.blur();
    stage
        .store()
        .commit(
            Author::Me,
            vec![life_core::Change::create(
                "entry",
                life_core::fields! {
                    "type": "task", "text": "From elsewhere", "state": "open"
                },
            )],
        )
        .unwrap();
    stage.app.idle(Duration::from_secs(3));
    stage.app.type_text("still here");
    assert_eq!(stage.ui.asked_text(), "still here");
}
