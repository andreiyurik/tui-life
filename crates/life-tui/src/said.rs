const DONE: &str = ", u to undo";
const TAKEN_BACK: &str = ". u takes it back";
const AFTER_DONE: [&str; 3] = [". Next on ", ". That was the last one", ". Less than "];
const PRESS: &str = "Press ";
const KEYS: [&str; 31] = [
    "u to bring it back",
    "u to undo",
    "u to undo, P shows it",
    "u to undo, n skips just one",
    "u to undo the last answer",
    "u to get it back",
    "a to add anything",
    "a to add anything, ? to see all keys, u to take the setup back",
    "a to add a task, A to add a section",
    "a to type it",
    "a, then Up",
    "Ctrl+L to look",
    "f to open it",
    "o to make one",
    "r to rate it",
    "w to carry it to one",
    "S to order by hand",
    "# on a task to add one",
    "+ to attach a folder",
    "Space",
    "Space to open it again",
    "Space to type it, then T sets a target",
    "Space to type the first one",
    "Enter in the list to put it at the chosen time",
    "Enter in the list to put it on the chosen day",
    "Enter to put it at the chosen time",
    "Enter to put it on the chosen day",
    "Enter to open it there",
    "2 or 3",
    "2, then v goes to the next view",
    "i to set a new one",
];
const PAGE_KEYS: [&str; 5] = ["0", "2", "3", "6", "7"];

fn is_about_keys(told: &str) -> bool {
    let opens_a_page = told.strip_suffix(" to open it").is_some_and(|key| PAGE_KEYS.contains(&key));
    opens_a_page || KEYS.contains(&told)
}

pub fn before_keys(message: &str) -> usize {
    if let Some(at) = message.rfind(PRESS).filter(|at| is_about_keys(&message[at + PRESS.len()..])) {
        return if message[..at].ends_with(". ") { at - ". ".len() } else { at };
    }
    if message.ends_with(TAKEN_BACK) {
        return message.len() - TAKEN_BACK.len();
    }
    let is_program = |rest: &str| {
        rest.is_empty()
            || rest.ends_with(" of Monk mode saved")
            || AFTER_DONE.iter().any(|after| rest.starts_with(after))
    };
    let done = message.rfind(DONE).filter(|at| is_program(&message[at + DONE.len()..]));
    done.unwrap_or(message.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn sources(folder: &Path) -> Vec<PathBuf> {
        let inside = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        inside.flat_map(|path| if path.is_dir() { sources(&path) } else { vec![path] }).collect()
    }

    #[test]
    fn every_message_of_the_program_that_names_a_key_is_known_here() {
        let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut seen = 0;
        for path in sources(&own.join("ui")).into_iter().chain([own.join("ui.rs")]) {
            let source = std::fs::read_to_string(&path).unwrap();
            for line in source.lines() {
                let starts = line.match_indices(PRESS).map(|(at, _)| at);
                for at in starts.filter(|at| line[..*at].ends_with([' ', '"'])) {
                    let Some((told, _)) = line[at + PRESS.len()..].split_once('"') else { continue };
                    let told = told.replace("{where_to}", "");
                    assert!(is_about_keys(&told), "{}: {told}", path.display());
                    seen += 1;
                }
            }
        }
        assert!(seen > 40);
    }

    #[test]
    fn typed_words_that_sound_like_keys_stay_words() {
        let keys =
            |message: &'static str| message[before_keys(message)..].trim_start_matches(['.', ',', ' ']);
        assert_eq!(keys("Added task: Press dd, u to undo. Press u to undo"), "Press u to undo");
        assert_eq!(
            keys("Done: Press dd, u to undo. Next on Friday, 1 January"),
            "u to undo. Next on Friday, 1 January"
        );
        assert_eq!(keys("Saved 25 min on Press dd. u takes it back"), "u takes it back");
        for typed in ["Open again: Press dd to drop", "Focus on Ask, u to undo it", "Started Press u twice"] {
            assert_eq!(keys(typed), "", "{typed}");
        }
    }
}
