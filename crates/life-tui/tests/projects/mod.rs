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
    assert!(at("Competitors v2.csv") < at("Competitors v1.csv"));
    stage.press(&["j"]);
    assert_eq!(stage.selected(), RowId::Project("home".to_owned()));
    stage.wait_for_files();
    stage.must_show(&["~/Home/Kitchen", "Plan.svg", "2 files"]);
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
    stage.app.feed(b"\x1b[O");
    stage.app.feed(b"\x1b[I");
    stage.settle();
    stage.wait_for_files();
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
