use super::*;
use life_core::files::FileType;
use std::fs;
use std::path::Path;

const PATIENCE: Duration = Duration::from_secs(20);

impl Stage {
    fn on_projects(width: u16, height: u16) -> Self {
        let stage = Self::new(width, height, Page::Projects, true);
        stage.wait_for_files();
        stage
    }

    pub fn wait_for_files(&self) {
        assert!(self.app.wait_until(PATIENCE, || !self.ui.is_looking_at_files()), "{}", self.app.text());
        self.settle();
    }

    fn come_back(&self) {
        self.app.feed(b"\x1b[O");
        self.app.feed(b"\x1b[I");
        self.settle();
        self.wait_for_files();
    }

    fn home(&self) -> PathBuf {
        demo::home(self.folder.path())
    }

    fn write(&self, name: &str) -> PathBuf {
        let path = self.home().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "text").unwrap();
        path
    }

    fn file(&self, name: &str) -> RowId {
        RowId::File(self.home().join(name))
    }

    fn attached(&self, list: &str) -> Vec<String> {
        let projects = self.saved().projects;
        projects.get(list).unwrap().attachments.iter().map(|held| held.path.clone()).collect()
    }

    fn offers(&self) -> Vec<String> {
        self.wait_for_files();
        self.ui.offered()
    }
}

#[test]
fn a_project_shows_its_tasks_and_its_files_by_type_with_the_newest_first() {
    let stage = Stage::on_projects(130, 44);
    assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
    stage.must_show(&[
        "0 Projects",
        "Lists without files",
        "To do  ",
        "Folders  1",
        "~/Work/Website",
        "8 files",
    ]);
    stage.must_show(&[
        "Tables  4",
        "Photos  3",
        "Documents  2",
        "Changed last",
        "9 files",
        "+ Attach",
        "y tfm",
    ]);
    assert_eq!(stage.line_with("Send the invoice").matches("Work").count(), 0);
    let frame = stage.app.text();
    let at = |text: &str| frame.find(text).unwrap_or_else(|| panic!("no {text} in\n{frame}"));
    assert!(at("Visitors.csv") < at("Prices 2027.csv"));
    assert!(at("Prices 2027.csv") < at("Competitors v2.csv"));
    stage.press(&["j"]);
    assert_eq!(stage.selected(), RowId::Project("home".to_owned()));
    stage.wait_for_files();
    stage.must_show(&["~/Home/Kitchen", "Plan.png", "2 files"]);
}

#[test]
fn moving_up_and_down_stays_among_the_projects_or_inside_one() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["shift+g"]);
    assert_eq!(stage.selected(), RowId::Project("groceries".to_owned()));
    stage.press(&["g", "g", "l"]);
    assert_eq!(stage.selected(), RowId::Attachment("work/~/Work/Website".to_owned()), "files come first");
    stage.press(&["shift+g", "j"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/texts/Questions.md"));
    stage.press(&["g", "g", "k"]);
    assert!(matches!(stage.selected(), RowId::Entry(_)), "the first task, not another project");
    stage.press(&["h"]);
    assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
    stage.press(&["tab", "escape"]);
    assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn a_file_opens_in_its_program_and_its_folder_in_the_file_manager() {
    let stage = Stage::on_projects(130, 44);
    let table = stage.home().join("Work/Website/Visitors.csv");
    stage.select(RowId::File(table.clone()));
    stage.must_show(&["File", "table", "Size", "26 December 2026", "its folder in tfm"]);
    stage.press(&["enter"]);
    assert_eq!(*stage.opened.borrow(), [table.display().to_string()]);
    stage.press(&["y"]);
    let folder = stage.home().join("Work/Website");
    assert_eq!(*stage.shown.borrow(), [format!("tfm {}", folder.display())]);
    stage.select(RowId::Attachment("work/~/Work/Website".to_owned()));
    stage.press(&["enter"]);
    assert_eq!(stage.shown.borrow().len(), 2);
}

#[test]
fn another_file_manager_is_chosen_once_and_remembered() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["shift+s"]);
    assert_eq!(stage.ui.offered(), ["As the system does: tfm", "tfm", "Yazi", "Dolphin"]);
    stage.press(&["3"]);
    stage.must_show(&["y Yazi"]);
    let table = stage.home().join("Work/Website/Visitors.csv");
    stage.select(RowId::File(table.clone()));
    stage.press(&["y"]);
    assert_eq!(*stage.shown.borrow(), [format!("yazi {}", table.display())]);
    let views = Views::in_folder(stage.folder.path().join("state"));
    assert_eq!(views.manager(), Some("yazi"));
    stage.press(&["s"]);
    stage.must_show(&["File manager"]);
}

#[test]
fn a_folder_is_found_by_a_part_of_its_name_and_attached() {
    let stage = Stage::on_projects(130, 44);
    stage.write("Documents/Blog photos/sea.jpg");
    stage.write("Documents/blog.xlsx");
    stage.select(RowId::Project("groceries".to_owned()));
    stage.press(&["+"]);
    stage.wait_for_files();
    stage.must_show(&["Attach to Groceries", "Type a part of its name"]);
    stage.app.type_text("blog");
    assert_eq!(stage.offers(), ["Blog photos", "blog.xlsx"]);
    stage.press(&["enter"]);
    stage.must_show(&["Attached: ~/Documents/Blog photos"]);
    assert_eq!(stage.offers(), ["Blog photos"], "the window stays for more");
    stage.app.type_text("xlsx");
    stage.press(&["enter", "escape"]);
    stage.wait_for_files();
    assert_eq!(stage.attached("groceries"), ["~/Documents/Blog photos", "~/Documents/blog.xlsx"]);
    stage.must_show(&["sea.jpg", "blog.xlsx", "Tables  1", "Folders  1"]);
    stage.press(&["+"]);
    stage.app.type_text("blog.xl");
    stage.press(&["enter", "escape"]);
    assert_eq!(stage.attached("groceries"), ["~/Documents/Blog photos"], "a second Enter takes it off");
}

#[test]
fn a_typed_path_is_completed_step_by_step() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["+"]);
    stage.app.type_text("~/Wo");
    assert_eq!(stage.offers(), ["Work"]);
    stage.press(&["tab"]);
    assert_eq!(stage.offers(), ["Work", "Clients", "Website", "Prices 2027.csv"]);
    stage.press(&["down", "enter", "escape"]);
    assert!(stage.attached("work").contains(&"~/Work/Clients".to_owned()));
}

#[test]
fn taking_off_an_attachment_leaves_the_files_and_undo_brings_it_back() {
    let stage = Stage::on_projects(130, 44);
    stage.select(RowId::Attachment("work/~/Work/Website".to_owned()));
    stage.press(&["d", "d"]);
    stage.wait_for_files();
    stage.must_show(&["No longer attached", "1 file"]);
    assert_eq!(stage.attached("work"), ["~/Work/Prices 2027.csv"]);
    assert!(stage.home().join("Work/Website/Visitors.csv").exists());
    stage.press(&["u"]);
    assert_eq!(stage.attached("work").len(), 2);
    stage.wait_for_files();
    stage.select(stage.file("Work/Website/Visitors.csv"));
    stage.press(&["d", "d"]);
    stage.must_show(&["Life never deletes files"]);
    stage.select(stage.file("Work/Prices 2027.csv"));
    stage.press(&["d", "d"]);
    assert_eq!(stage.attached("work"), ["~/Work/Website"]);
}

#[test]
fn obsidian_opens_the_note_of_the_project_or_the_whole_vault() {
    let stage = Stage::on_projects(130, 44);
    let last = || stage.opened.borrow().last().cloned().unwrap();
    stage.press(&["o"]);
    assert_eq!(last(), "obsidian://open?vault=main");
    stage.must_show(&["Opened Notes in Obsidian"]);
    stage.write("Notes/Shop.md");
    stage.select(RowId::Project("groceries".to_owned()));
    stage.press(&["+"]);
    stage.app.type_text("~/Notes/Sh");
    stage.offers();
    stage.press(&["enter", "escape"]);
    stage.wait_for_files();
    stage.press(&["o"]);
    assert!(
        last().starts_with("obsidian://open?path=%2F") && last().ends_with("Notes%2FShop.md"),
        "{}",
        last()
    );
    stage.select(stage.file("Notes/Shop.md"));
    stage.press(&["enter"]);
    stage.must_show(&["Opened Shop.md in Obsidian"]);
    stage.press(&["1", "/"]);
    stage.app.type_text("obsidian");
    stage.press(&["enter"]);
    assert_eq!(last(), "obsidian://open?vault=main", "from another page it is the vault");
}

#[test]
fn buttons_and_rows_work_with_the_mouse() {
    let stage = Stage::on_projects(130, 44);
    stage.click(&Hit::Act(Act::AddList));
    assert_eq!(stage.opened.borrow().len(), 1);
    stage.click(&Hit::Act(Act::OpenFolder));
    assert_eq!(stage.shown.borrow().len(), 1);
    stage.click(&Hit::Row(RowId::Project("home".to_owned())));
    stage.wait_for_files();
    let table = stage.file("Home/Kitchen/Budget.csv");
    stage.click(&Hit::Row(table.clone()));
    assert_eq!(stage.selected(), table);
    stage.click(&Hit::Row(table));
    assert_eq!(stage.opened.borrow().len(), 2);
    stage.click(&Hit::Act(Act::Longer));
    stage.must_show(&["Attach to Home"]);
}

#[test]
fn a_new_project_is_typed_with_its_folder() {
    let stage = Stage::empty(Page::Projects);
    stage.must_show(&["Press a and type project Blog"]);
    stage.write("Blog/first post.md");
    stage.press(&["a"]);
    assert_eq!(stage.ui.capture_text(), "project ");
    stage.enter("Blog ~/Blog");
    stage.wait_for_files();
    assert_eq!(stage.selected(), RowId::Project("blog".to_owned()));
    stage.must_show(&["first post.md", "~/Blog", "Added project: Blog, files in ~/Blog"]);
    stage.press(&["l", "a"]);
    assert_eq!(stage.ui.capture_text(), "");
    stage.must_show(&["Goes to Blog"]);
    stage.enter("Write the second post tomorrow");
    stage.must_show(&["To do  1", "Write the second post"]);
    let task = stage.saved().tasks.open.first().cloned().unwrap();
    assert_eq!((task.list.as_deref(), task.day), (Some("blog"), TODAY.tomorrow().ok()));
}

#[test]
fn long_groups_are_folded_and_open_with_enter() {
    let stage = Stage::on_projects(100, 60);
    for number in 0..12 {
        stage.write(&format!("Home/Kitchen/photo {number:02}.jpg"));
    }
    stage.write("Home/Kitchen/drawing.step");
    stage.come_back();
    stage.select(RowId::Project("home".to_owned()));
    stage.wait_for_files();
    stage.must_show(&["Photos  13", "5 more", "Other files  1", "Show them"]);
    assert!(!stage.shows("drawing.step") && !stage.shows("photo 02.jpg"));
    stage.select(RowId::MoreFiles(FileType::Photo));
    stage.press(&["enter"]);
    stage.must_show(&["photo 02.jpg", "Show fewer"]);
    stage.select(RowId::MoreFiles(FileType::Other));
    stage.press(&["enter"]);
    stage.must_show(&["drawing.step"]);
    stage.app.resize(160, 60);
    stage.must_show(&["In all", "1 other file"]);
}

#[test]
fn a_folder_from_another_computer_is_told_and_new_files_come_with_the_focus() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["h"]);
    stage.press(&["a", "ctrl+u"]);
    stage.enter("project Work ~/Elsewhere");
    stage.wait_for_files();
    stage.must_show(&["not on this computer"]);
    stage.select(RowId::Attachment("work/~/Elsewhere".to_owned()));
    stage.press(&["y"]);
    stage.must_show(&["~/Elsewhere is not on this computer"]);
    stage.write("Elsewhere/map.pdf");
    stage.come_back();
    stage.must_show(&["map.pdf"]);
}

#[test]
fn tasks_and_the_list_of_a_project_are_at_hand() {
    let stage = Stage::on_projects(130, 44);
    let before = stage.saved().projects.get("work").unwrap().open_tasks;
    stage.press(&["l", "g", "g", "space"]);
    assert_eq!(stage.saved().projects.get("work").unwrap().open_tasks, before - 1);
    stage.press(&["h", "g", "l"]);
    assert_eq!(stage.page(), Page::Tasks);
    stage.must_show(&["Work"]);
    stage.press(&["0", "i"]);
    assert_eq!(stage.ui.capture_text(), "Work");
    stage.press(&["ctrl+u"]);
    stage.enter("Studio");
    assert_eq!(stage.saved().projects.get("work").unwrap().title, "Studio");
    stage.press(&["d", "d"]);
    assert_eq!(stage.ui.offered(), ["Archive it", "Delete it"]);
}

#[test]
fn the_page_fits_windows_of_every_size() {
    for (width, height) in [(40, 14), (59, 20), (80, 24), (104, 30), (120, 36), (180, 50)] {
        let stage = Stage::on_projects(width, height);
        stage.must_show(&["Work"]);
        stage.press(&["l"]);
        let frame = stage.app.text();
        assert!(frame.contains("Website"), "{width}x{height}\n{frame}");
    }
}

#[test]
fn a_file_that_is_gone_is_told() {
    let stage = Stage::on_projects(130, 44);
    let table = stage.home().join("Work/Website/Visitors.csv");
    stage.select(RowId::File(table.clone()));
    fs::remove_file(Path::new(&table)).unwrap();
    stage.press(&["enter"]);
    stage.must_show(&["Visitors.csv is not there any more"]);
    stage.wait_for_files();
    assert!(!stage.saved().projects.all.is_empty() && stage.opened.borrow().is_empty());
}

#[test]
fn older_versions_hide_under_the_newest_until_z() {
    let stage = Stage::on_projects(130, 44);
    stage.must_show(&["Tables  4", "Competitors v2.csv", "▸ 1 older"]);
    assert!(!stage.shows("Competitors v1.csv"));
    let newest = stage.file("Work/Website/Competitors v2.csv");
    stage.select(newest.clone());
    stage.must_show(&["z older versions"]);
    stage.press(&["z", "j"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/Competitors v1.csv"));
    stage.must_show(&["└", "▾ older"]);
    stage.press(&["z"]);
    assert_eq!(stage.selected(), newest);
    assert!(!stage.shows("Competitors v1.csv"));
    stage.select(stage.file("Work/Website/Visitors.csv"));
    stage.press(&["z"]);
    stage.must_show(&["There are no older versions here"]);
}

#[test]
fn a_table_is_seen_beside_and_closer_with_space() {
    let stage = Stage::on_projects(130, 44);
    stage.select(stage.file("Work/Website/Visitors.csv"));
    stage.wait_for_files();
    stage.must_show(&["Month", "From search", "2650", "6 rows, 4 columns", "looks closer"]);
    stage.press(&["space"]);
    stage.must_show(&["Visitors.csv", "~/Work/Website", "1 of 8", "Signed up", "88", "Space close"]);
    assert!(!stage.shows("Lists without files"));
    stage.press(&["l", "l"]);
    assert!(!stage.shows("Visitors  ") && !stage.shows("Month") && stage.shows("From search"));
    stage.press(&["h", "h"]);
    stage.must_show(&["Month"]);
    stage.press(&["shift+j"]);
    assert!(!stage.shows("July"));
    stage.press(&["shift+k"]);
    stage.must_show(&["July"]);
    stage.press(&["j"]);
    stage.wait_for_files();
    stage.must_show(&["Prices 2027.csv", "2 of 8", "Support", "Phone"]);
    stage.press(&["enter"]);
    assert_eq!(stage.opened.borrow().len(), 1);
    stage.press(&["escape"]);
    stage.must_show(&["Lists without files"]);
    assert_eq!(stage.selected(), stage.file("Work/Prices 2027.csv"));
}

#[test]
fn a_note_is_read_without_opening_it_and_scrolls() {
    let stage = Stage::on_projects(80, 24);
    let text: String = (1..=60).map(|line| format!("Line {line}\n")).collect();
    fs::write(stage.home().join("Work/Website/texts/Long.md"), text).unwrap();
    stage.come_back();
    stage.select(stage.file("Work/Website/texts/Long.md"));
    stage.press(&["space"]);
    stage.wait_for_files();
    stage.must_show(&["Long.md", "Line 1"]);
    stage.press(&["shift+j", "shift+j"]);
    stage.must_show(&["Line 21"]);
    assert!(!stage.shows("Line 9"));
    stage.press(&["shift+k", "shift+k", "shift+k"]);
    stage.must_show(&["Line 9"]);
}

#[test]
fn a_picture_stands_in_its_place_and_leaves_with_the_page() {
    let stage = Stage::on_projects(130, 44);
    assert!(stage.ui.place_of_picture().is_none());
    let picture = stage.home().join("Work/Website/photos/Harbour.jpg");
    stage.select(RowId::File(picture.clone()));
    stage.wait_for_files();
    stage.must_show(&["480 × 320"]);
    let (path, beside) = stage.ui.place_of_picture().unwrap();
    assert_eq!(path, picture);
    assert!(stage.app.text().contains(['▀', '▄', '█']));
    stage.press(&["space"]);
    let (_, large) = stage.ui.place_of_picture().unwrap();
    assert!(large.width > beside.width && large.height > beside.height);
    stage.press(&["a"]);
    assert!(stage.ui.place_of_picture().is_none(), "nothing covers what is typed");
    stage.press(&["escape"]);
    assert!(stage.ui.place_of_picture().is_some());
    for covering in ["?", "/", "s", "f"] {
        stage.press(&[covering]);
        assert!(stage.ui.place_of_picture().is_none(), "{covering}\n{}", stage.app.text());
        stage.press(&["escape"]);
        assert!(stage.ui.place_of_picture().is_some(), "{covering}\n{}", stage.app.text());
    }
    stage.press(&["1"]);
    assert!(stage.ui.place_of_picture().is_none());
    stage.press(&["0"]);
    stage.wait_for_files();
    stage.must_show(&["Lists without files"]);
}

#[test]
fn tables_and_photos_of_all_projects_stand_together() {
    let stage = Stage::on_projects(130, 44);
    stage.must_show(&["From all projects", "All tables", "All photos", "All documents"]);
    stage.press(&["j", "j"]);
    assert_eq!(stage.selected(), RowId::Collection(FileType::Table));
    stage.must_show(&[
        "All tables",
        "5 tables",
        "December 2026  5",
        "By project",
        "Budget.csv",
        "Visitors.csv",
    ]);
    assert!(!stage.shows("+ Attach") && !stage.shows("To do"));
    let row = stage.line_with("Budget.csv");
    assert!(row.contains("Home"), "{row}");
    stage.press(&["l"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/Visitors.csv"));
    stage.wait_for_files();
    stage.must_show(&["Project", "From search"]);
    stage.press(&["+"]);
    stage.must_show(&["Choose a project at the left first"]);
    stage.press(&["y"]);
    assert_eq!(stage.shown.borrow().len(), 1);
    stage.press(&["h", "j", "l", "space"]);
    stage.wait_for_files();
    stage.must_show(&["Harbour.jpg", "1 of 4"]);
    stage.press(&["shift+g"]);
    stage.wait_for_files();
    stage.must_show(&["Logo.png", "4 of 4"]);
}

#[test]
fn the_assistant_hears_of_the_project_and_never_of_a_file() {
    let stage = Stage::on_projects(130, 44);
    let table = stage.file("Work/Website/Visitors.csv");
    stage.select(table.clone());
    let told = stage.ui.whereabouts();
    assert!(told.contains("project \"Work\", ref work") && !told.contains("Visitors"), "{told}");
    stage.select(RowId::Collection(FileType::Table));
    stage.select(table);
    let told = stage.ui.whereabouts();
    assert!(told.contains("project \"Work\", ref work") && !told.contains("Visitors"), "{told}");
}

#[test]
fn a_collection_without_files_gives_way_to_a_project() {
    let stage = Stage::on_projects(130, 44);
    stage.select(RowId::Collection(FileType::Photo));
    stage.press(&["k", "k", "k"]);
    for attachment in ["work/~/Work/Website", "home/~/Home/Kitchen"] {
        let list = attachment.split('/').next().unwrap();
        stage.select(RowId::Project(list.to_owned()));
        stage.select(RowId::Attachment(attachment.to_owned()));
        stage.press(&["d", "d"]);
        stage.wait_for_files();
    }
    assert!(!stage.shows("All photos"));
    stage.must_show(&["All tables"]);
}

#[test]
fn a_file_is_found_by_its_name_from_any_page_and_shown_in_its_project() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["1", "/"]);
    stage.app.type_text("plan png");
    stage.wait_for_files();
    let found = stage.ui.found();
    let at = found.iter().position(|row| row == "[Files]").unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(found[at + 1], "Plan.png");
    stage.must_show(&["~/Home/Kitchen"]);
    while !stage.shows("Enter shows it in its project") {
        stage.press(&["down"]);
    }
    stage.press(&["enter"]);
    stage.wait_for_files();
    assert_eq!((stage.page(), stage.selected()), (Page::Projects, stage.file("Home/Kitchen/Plan.png")));
    assert!(stage.ui.place_of_picture().is_some());
}

#[test]
fn a_new_file_is_found_without_a_visit_to_the_projects() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["1"]);
    stage.write("Work/Website/deep/Harvest 2027.xlsx");
    stage.press(&["/"]);
    stage.app.type_text("harvest");
    stage.wait_for_files();
    assert!(stage.ui.found().contains(&"Harvest 2027.xlsx".to_owned()), "{:?}", stage.ui.found());
    stage.press(&["enter"]);
    stage.wait_for_files();
    assert_eq!(stage.selected(), stage.file("Work/Website/deep/Harvest 2027.xlsx"));
}

#[test]
fn a_file_far_down_in_its_group_is_shown_when_it_was_searched_for() {
    let stage = Stage::on_projects(130, 44);
    for number in 1..=30 {
        stage.write(&format!("Home/Kitchen/shot {number:02}.png"));
    }
    stage.come_back();
    stage.press(&["1", "/"]);
    stage.app.type_text("shot 17");
    stage.wait_for_files();
    stage.press(&["enter"]);
    stage.wait_for_files();
    assert_eq!(stage.selected(), stage.file("Home/Kitchen/shot 17.png"));
    stage.must_show(&["shot 17.png"]);
}

#[test]
fn a_month_with_many_photos_tells_how_many_there_are_and_not_how_many_are_shown() {
    let stage = Stage::on_projects(130, 44);
    let harbour = stage.home().join("Work/Website/photos/Harbour.jpg");
    let changed = fs::metadata(harbour).unwrap().modified().unwrap();
    for number in 1..=230 {
        let photo = stage.write(&format!("Home/Kitchen/shot {number:03}.png"));
        fs::File::options().write(true).open(photo).unwrap().set_modified(changed).unwrap();
    }
    stage.come_back();
    stage.select(RowId::Collection(FileType::Photo));
    stage.must_show(&["234 photos", "December 2026  233"]);
    stage.press(&["l", "shift+g"]);
    assert_eq!(stage.selected(), RowId::MoreFiles(FileType::Photo));
    stage.press(&["enter", "shift+g", "k"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/photos/Logo.png"));
}
