use super::*;

const HEAD: &str = "/mo";

fn asked_to_plan(stage: &Stage) -> usize {
    let prompts = stage.sent("session/prompt");
    prompts.iter().filter(|prompt| prompt.to_string().contains("Help me plan today")).count()
}

#[test]
fn enter_runs_the_highlighted_command_in_one_step_and_says_which() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c"]);
    stage.app.type_text(HEAD);
    stage.must_show(&[" Enter  run /morning"]);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(asked_to_plan(&stage), 1);
    stage.press(&["/", "down", "down"]);
    stage.must_show(&[" Enter  run /new"]);
    stage.press(&["enter"]);
    assert!(!stage.shows("Hello from the agent") && stage.ui.asked_text().is_empty());
}

#[test]
fn a_click_on_a_row_of_the_commands_does_what_enter_does() {
    for (row, wanted) in [("plan today in three steps", 1), ("the note about you that it gets", 0)] {
        let stage = Stage::new(130, 40, echo);
        stage.press(&["c", "/"]);
        stage.click_on(row);
        stage.wait_for_the_end();
        assert_eq!(asked_to_plan(&stage), wanted, "{row}");
        assert_eq!(stage.shows("What should your assistant know about you?"), wanted == 0);
    }
}

#[test]
fn a_click_on_the_command_for_agents_offers_them_and_the_next_click_chooses() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c", "/"]);
    stage.click_on("choose who answers");
    assert_eq!(stage.ui.asked_text(), "/agent ");
    stage.must_show(&["Claude Code, now", " Enter  run /agent claude"]);
    stage.click_on("opencode");
    stage.must_show(&["OpenCode, goes to"]);
    assert!(stage.ui.asked_text().is_empty());
}

#[test]
fn enter_pressed_twice_on_the_command_for_agents_changes_nothing() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c"]);
    stage.ask("Hi");
    stage.wait_for_the_end();
    stage.app.type_text("/ag");
    stage.press(&["enter", "enter"]);
    assert!(stage.ui.asked_text().is_empty());
    stage.ask("Hi again");
    stage.wait_for_the_end();
    assert_eq!(*stage.started.borrow(), [Agent::Claude]);
}

#[test]
fn a_name_typed_in_full_is_chosen_although_a_longer_one_begins_like_it() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c"]);
    stage.ask("/agent opencode");
    stage.app.type_text("/agent claude");
    stage.must_show(&["claude-api", " Enter  run /agent claude"]);
    stage.press(&["enter"]);
    stage.must_show(&["Claude Code, goes to Anthropic"]);
}

#[test]
fn a_click_on_a_mention_puts_it_into_the_line() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c"]);
    stage.app.type_text("What blocks @laun");
    stage.settle();
    stage.press(&["down", "up"]);
    stage.must_show(&[" Enter  mention it"]);
    stage.click_on("@Write the launch letter");
    assert_eq!(stage.ui.asked_text(), "What blocks @Write the launch letter ");
    assert!(stage.sent("session/prompt").is_empty());
}
