use crate::devices::names_of_others;
use crate::output::{complain, say, say_json};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};
use life_core::backup::{Copy, Made, Origin, Unusable, Why, copies_in, make, place_in, usual_place};
use life_core::files::{from_home as told, size_told};
use life_core::location::{Location, own_folder, state_folder};
use life_core::need::counted;
use life_core::restore::{self, Outlook, Restored, Source, Stopped, Written};
use life_core::{Snapshot, Store, export};
use life_sync::ago;
use serde_json::json;
use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const TITLES_NAMED: usize = 3;
const YES: &str = "yes";
const NOT_IN_A_COPY: &str = "Not in the copy: keys, the list of your devices and the settings of this computer, and files that Life only points to.";

fn moment(made: Timestamp) -> String {
    made.to_zoned(TimeZone::system()).strftime("%A, %-d %B %Y, %H:%M").to_string()
}

fn place_for(folder: Option<&Path>) -> life_core::Result<PathBuf> {
    folder.map_or_else(|| Ok(usual_place()), place_in)
}

fn settings_here() -> Vec<PathBuf> {
    vec![state_folder(), own_folder("XDG_CONFIG_HOME", ".config")]
}

fn contents(copy: &Copy) -> String {
    format!("{}, {}", counted(copy.about.changes as i64, "change"), size_told(copy.bytes))
}

fn quoted_for_a_shell(path: &str) -> String {
    let is_plain = |letter: char| letter.is_alphanumeric() || "/~._-:".contains(letter);
    if path.chars().all(is_plain) { path.to_owned() } else { format!("'{}'", path.replace('\'', "'\\''")) }
}

fn how_to_restore(copy: &Copy) -> String {
    let is_usual = copy.folder.parent() == Some(&usual_place());
    let named = if is_usual { copy.name() } else { copy.folder.display().to_string() };
    format!("life restore {}", quoted_for_a_shell(&named))
}

pub fn back_up(
    folder: Option<&Path>,
    location: &Location,
    wants_json: bool,
) -> Result<ExitCode, Box<dyn Error>> {
    let settings = settings_here();
    let origin = Origin { root: &location.root, device: &location.device, settings: &settings };
    let made = place_for(folder).and_then(|place| make(origin, &place, Why::Asked, &Zoned::now()));
    let made = made.map_err(|problem| {
        format!("No copy was made: {problem}\nYour data and the older copies are as they were.")
    })?;
    if wants_json {
        let mut told = as_json(&made.copy, None);
        told["lost_changes"] = made.lost.as_ref().map_or(0, |lost| lost.changes).into();
        told["still_in"] = made.lost.as_ref().map(|lost| lost.still_in.name()).into();
        told["not_copied"] = made.not_copied.clone().into();
        say_json(&told);
    } else {
        say_made(&made, folder.is_some());
    }
    Ok(if made.is_sound() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn say_made(made: &Made, is_elsewhere: bool) {
    let copy = &made.copy;
    say(format!("Copied and read back: {}, in {}", contents(copy), told(&copy.folder)));
    if copy.about.damaged > 0 {
        let lines = counted(copy.about.damaged as i64, "damaged line");
        say(format!(
            "But your data has {lines}, and so has this copy. No old copy was removed. To see them: life check"
        ));
    }
    if let Some(lost) = &made.lost {
        say(format!(
            "But {} from the copy of {} can no longer be found in your data. Life never deletes a change, so something else did. The older copies that still have what was lost stay until you delete them yourself. You are told this only once. To go back to the last of them: {}",
            counted(lost.changes as i64, "change"),
            moment(lost.still_in.about.made),
            how_to_restore(&lost.still_in)
        ));
    }
    if made.removed > 0 {
        let removed = if made.removed == 1 {
            "1 older copy".to_owned()
        } else {
            format!("{} older copies", made.removed)
        };
        say(format!("Removed {removed}: 7 days, 4 weeks and 12 months stay."));
    }
    say_not_copied(made);
    say(NOT_IN_A_COPY);
    if is_elsewhere {
        say("The copy is not encrypted: whoever has that disk can read it.");
    }
    say(format!("To go back to it: {}", how_to_restore(copy)));
}

fn say_not_copied(made: &Made) {
    for left_out in &made.not_copied {
        say(format!("Left out: {left_out}"));
    }
}

fn as_json(copy: &Copy, problem: Option<&str>) -> serde_json::Value {
    json!({
        "name": copy.name(),
        "folder": copy.folder.display().to_string(),
        "made": copy.about.made,
        "why": copy.about.why,
        "from": copy.about.from,
        "device": copy.about.device,
        "changes": copy.about.changes,
        "damaged_lines": copy.about.damaged,
        "bytes": copy.bytes,
        "problem": problem,
    })
}

pub fn list(
    folder: Option<&Path>,
    location: &Location,
    wants_json: bool,
) -> Result<ExitCode, Box<dyn Error>> {
    let origin = Origin { root: &location.root, device: &location.device, settings: &[] };
    let place = place_for(folder)?;
    let (copies, unreadable) = copies_in(&place)?;
    let looked_at = copies.into_iter().map(|copy| {
        let problem = Copy::checked(&copy.folder).err().map(|unusable| unusable.problem);
        (copy, problem)
    });
    let looked_at: Vec<(Copy, Option<String>)> = looked_at.collect();
    let is_every_one_whole = unreadable.is_empty() && looked_at.iter().all(|(_, problem)| problem.is_none());
    if wants_json {
        let known = looked_at.iter().map(|(copy, problem)| as_json(copy, problem.as_deref()));
        let others = unreadable
            .iter()
            .map(|one| json!({ "folder": one.folder.display().to_string(), "problem": one.problem }));
        say_json(&known.chain(others).collect());
    } else if looked_at.is_empty() && unreadable.is_empty() {
        say(format!("There is no copy in {} yet. life backup makes one", told(&place)));
    } else {
        say(format!("In {}, the newest first:", told(&place)));
        looked_at.iter().for_each(|(copy, problem)| say(line_of(copy, origin, problem.as_deref())));
        unreadable.iter().for_each(|one| say(format!("  {}", not_whole(one))));
    }
    Ok(if is_every_one_whole { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn whose(copy: &Copy) -> String {
    format!("{} on \"{}\"", told(Path::new(&copy.about.from)), copy.about.device)
}

fn line_of(copy: &Copy, origin: Origin<'_>, problem: Option<&str>) -> String {
    let state = match problem {
        Some(problem) => format!("NOT WHOLE: {problem}"),
        None if copy.about.damaged > 0 => {
            format!("whole, with {} of then", counted(copy.about.damaged as i64, "damaged line"))
        }
        None => "whole".to_owned(),
    };
    let other = if copy.is_of(origin) { String::new() } else { format!(", of other data: {}", whose(copy)) };
    format!("  {}  {}, {}{other}", copy.name(), contents(copy), state)
}

fn not_whole(one: &Unusable) -> String {
    let name = one.folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    format!("{name}  NOT WHOLE: {}", one.problem)
}

pub fn last_backup(root: &Path, device: &str) -> String {
    let origin = Origin { root, device, settings: &[] };
    let copies = copies_in(&usual_place()).map(|(copies, _)| copies).unwrap_or_default();
    let is_of_this = |copy: &&Copy| copy.about.why == Why::Asked && copy.is_of(origin);
    match copies.iter().find(is_of_this) {
        Some(copy) => format!("last backup on this computer: {}", ago(copy.about.made, Timestamp::now())),
        None => "no backup on this computer yet: life backup makes one".to_owned(),
    }
}

pub fn restore(named: Option<&Path>, location: &Location) -> Result<ExitCode, Box<dyn Error>> {
    let settings = settings_here();
    let origin = Origin { root: &location.root, device: &location.device, settings: &settings };
    let place = usual_place();
    let found = restore::find(&place, named, origin)?;
    for one in &found.passed_over {
        complain(format!("passed over this copy: {}", not_whole(one)));
    }
    let outlook = restore::outlook(origin, &found.source)?;
    say(told_source(&found.source));
    if let Source::Checked(copy) = &found.source
        && found.source.is_of_other_data_than(origin)
    {
        let own = format!(" Yours is {} on \"{}\".", told(&location.root), location.device);
        let own = if outlook.had_data { own } else { String::new() };
        say(format!("Mind: this is a copy of other data, of {}.{own}", whose(copy)));
    }
    if outlook.is_nothing_to_do() {
        say_newer(&outlook);
        say("Your data is already as in this copy. Nothing was changed.");
        return Ok(ExitCode::SUCCESS);
    }
    let others = names_of_others(&location.root);
    say_outlook(&outlook, location, &others);
    if !is_yes()? {
        say("Nothing was changed.");
        return Ok(ExitCode::SUCCESS);
    }
    let restored = restore::perform(origin, &found.source, &place, &Zoned::now())
        .map_err(|problem| stopped(&location.root, problem))?;
    say_restored(&restored, &others);
    Ok(ExitCode::SUCCESS)
}

fn told_source(source: &Source) -> String {
    match source {
        Source::Checked(copy) => format!(
            "The copy of {} ({}), {}. Checked: every byte is as it was written.",
            moment(copy.about.made),
            copy.name(),
            contents(copy)
        ),
        Source::ByHand(folder) => format!(
            "The folder {}. Life did not make this copy, so it can only read it, not check that nothing is missing.",
            told(folder)
        ),
    }
}

fn some_of(what: &str, titles: &[String]) -> Option<String> {
    let named = titles[..titles.len().min(TITLES_NAMED)].join(", ");
    let more = titles.len().saturating_sub(TITLES_NAMED);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    (!titles.is_empty())
        .then(|| format!("  {what}: {}, {named}{more}", counted(titles.len() as i64, "thing")))
}

fn say_outlook(outlook: &Outlook, location: &Location, others: &[String]) {
    let differences = &outlook.differences;
    if outlook.had_data {
        say("Your data would be again as it was in this copy:");
        let lines = [
            some_of("come back", &differences.come_back),
            some_of("go away", &differences.go_away),
            some_of("change back", &differences.change_back),
            some_of("files put back", &outlook.files),
            differences.is_nothing().then(|| {
                "  nothing on your pages changes, only older changes missing here are added".to_owned()
            }),
        ];
        lines.into_iter().flatten().for_each(say);
    } else {
        say(format!(
            "There is no data in {} now, so all of the copy is put there. If your folder was only moved or its disk is away, answer no and put it back.",
            told(&location.root)
        ));
    }
    if outlook.damaged_in_the_copy > 0 {
        let lines = counted(outlook.damaged_in_the_copy as i64, "line");
        say(format!("{lines} of the copy cannot be read and will be missing."));
    }
    say_newer(outlook);
    if outlook.had_data {
        say("What you have now is copied first and stays until you delete it. Life may stay open.");
    }
    if let Some(told) = told_to_the_others(outlook.had_data, others) {
        say(told);
    }
}

fn say_newer(outlook: &Outlook) {
    let (stays, goes) = (outlook.of_a_newer_life_and_stays, outlook.of_a_newer_life_and_goes);
    if stays > 0 {
        let changes = counted(stays as i64, "change");
        say(format!(
            "Since then a newer Life made {changes} that this one cannot read. What it made stays as it is now."
        ));
    }
    if goes > 0 {
        let changes = counted(goes as i64, "change");
        say(format!(
            "Since then a newer Life made {changes} that this one can read only in part. What it made there is taken back with the rest."
        ));
    }
    if stays + goes > 0 {
        say("It is better to update Life first and restore then.");
    }
}

fn told_to_the_others(had_data: bool, others: &[String]) -> Option<String> {
    let names = others.join(", ");
    let told = match had_data {
        true => format!(
            "Your other devices ({names}) go back too, at their next sync. Only what was written there and has not come here yet stays."
        ),
        false => format!(
            "Your other devices ({names}) may have newer changes. They come back here at the next sync, so afterwards you have the newest again, not the state of the copy."
        ),
    };
    (!others.is_empty()).then_some(told)
}

fn is_yes() -> io::Result<bool> {
    print!("Type {YES} to do it, anything else to stop: ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case(YES))
}

fn stopped(root: &Path, Stopped { why, aside, written }: Stopped) -> String {
    let Some(written) = written else { return format!("Nothing was changed: {why}") };
    let way_back = match aside {
        Some(aside) => format!(
            "Nothing is lost: what you had is in {}. When the reason is gone, run the same command again, or go back with: {}",
            told(&aside.folder),
            how_to_restore(&aside)
        ),
        None => format!(
            "There was no data in {} before, so nothing of yours is lost, and the copy is as it was. When the reason is gone, run the same command again.",
            told(root)
        ),
    };
    format!("The restore stopped half way: {why}.\n{}\n{way_back}", told_written(&written))
}

fn told_written(written: &Written) -> String {
    let changes = counted(written.changes_added as i64, "missing change");
    let files = counted(written.files_put_back.len() as i64, "file");
    let rest = match written.has_gone_back {
        true => "Newer changes were taken back too, but the check at the end failed.",
        false => "Not done: the rest of the copy, and no newer change was taken back.",
    };
    format!("Done so far: {changes} added, {files} put back. {rest}")
}

fn say_restored(restored: &Restored, others: &[String]) {
    say("Restored. It was read again: your data is as in the copy.");
    for file in &restored.files_left_alone {
        say(format!("Not put back, something else is in its place: {file}"));
    }
    if restored.changes_left_alone > 0 {
        let changes = counted(restored.changes_left_alone as i64, "change");
        say(format!("{changes} differ between the copy and your data. Yours stayed."));
    }
    if let Some(aside) = &restored.aside {
        say_not_copied(aside);
        say(format!("What you had before is in {}", told(&aside.copy.folder)));
        say(format!("To go back to that: {}", how_to_restore(&aside.copy)));
    }
    if !others.is_empty() {
        say("To tell your other devices now: life sync --once");
    }
}

pub fn export(store: &Store, folder: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let folder = folder.or_else(export::usual_folder).ok_or("name a folder: life export <folder>")?;
    let now = Zoned::now();
    let snapshot = Snapshot::of(store, now.date(), now.date());
    let exported = export::write(store, &snapshot, &folder, &now)?;
    say(format!(
        "Wrote {} in {} files to {}",
        counted(exported.records as i64, "record"),
        exported.files,
        told(&exported.folder)
    ));
    say("Begin with README.md. It is a copy to read: changes there do not come back into Life.");
    say(
        "Money, health and the journal are in it and nothing is encrypted, so think before you give it to anyone.",
    );
    Ok(())
}
