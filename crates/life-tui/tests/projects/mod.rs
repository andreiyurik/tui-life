use super::*;
use life_core::files::FileType;
use life_tui::desk::OnDesk;
use std::fs;
use std::path::Path;

mod kanban;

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
fn a_project_lies_on_the_desk_with_its_tasks_and_its_files_the_newest_first() {
    let stage = Stage::on_projects(130, 44);
    assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
    stage.must_show(&["0 Projects", "To do in Work", "Website", "8 files", "Tables", "Photos"]);
    stage.must_show(&[
        "4 tables, 3 photos, 2 documents",
        "9 files, newest first",
        "+ Attach",
        "y files in tfm",
    ]);
    assert_eq!(stage.line_with("Send the invoice").matches("Work").count(), 0);
    let frame = stage.app.text();
    let at = |text: &str| frame.find(text).unwrap_or_else(|| panic!("no {text} in\n{frame}"));
    assert!(at("Launch page.md") < at("Visitors.csv") && at("Visitors.csv") < at("Prices…027.csv"));
    assert!(at("Prices…027.csv") < at("Compet… v2.csv"));
    stage.press(&["l"]);
    assert_eq!(stage.selected(), RowId::Project("home".to_owned()));
    stage.wait_for_files();
    stage.must_show(&["Kitchen", "Plan.png", "2 files"]);
}

#[test]
fn a_project_names_the_goals_of_its_tasks_and_a_click_goes_there() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::on_projects(size.0, size.1);
        let goal = stage.ui.screen().with(|screen| screen.goals_of_project()[0].reference.clone());
        stage.select(RowId::Goal(goal));
        stage.click_text("→ Launch the product");
        assert_eq!(stage.page(), Page::Goals);
        assert_eq!(stage.selected_title(), "Launch the product");
        stage.press(&["0"]);
        stage.select(RowId::Project("work".to_owned()));
        stage.press(&["tab", "tab", "shift+g"]);
        assert!(matches!(stage.selected(), RowId::Goal(_)));
        stage.press(&["enter"]);
        assert_eq!(stage.page(), Page::Goals);
    }
}

#[test]
fn hjkl_go_by_position_over_folders_files_and_the_note() {
    for size in [(130, 44), (80, 24)] {
        let stage = Stage::on_projects(size.0, size.1);
        let website = RowId::Attachment("work/~/Work/Website".to_owned());
        stage.press(&["h", "k", "j"]);
        assert_eq!(stage.selected(), website, "{size:?}");
        stage.press(&["l"]);
        assert_eq!(stage.selected(), stage.file("Work/Website/texts/Launch page.md"));
        stage.press(&["j"]);
        let below = if size.0 == 130 { "Competitors v2.csv" } else { "texts/Questions.md" };
        assert_eq!(stage.selected(), stage.file(&format!("Work/Website/{below}")));
        stage.press(&["k", "k"]);
        assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
        stage.press(&["j", "l", "l", "l", "l", "l"]);
        assert!(matches!(stage.selected(), RowId::Entry(_)), "right of the files is the note");
        stage.press(&["j", "j"]);
        assert!(matches!(stage.selected(), RowId::Entry(_)));
        stage.press(&["h"]);
        assert!(matches!(stage.selected(), RowId::File(_)));
        stage.press(&["shift+g"]);
        assert_eq!(stage.selected(), stage.file("Work/Website/photos/Logo.png"));
        stage.press(&["j", "g", "g"]);
        assert_eq!(stage.selected(), website);
        stage.press(&["escape", "shift+g"]);
        assert_eq!(stage.selected(), RowId::Collection(FileType::Document));
        stage.press(&["g", "g", "tab"]);
        assert_eq!(stage.selected(), website);
        stage.press(&["tab"]);
        assert!(matches!(stage.selected(), RowId::Entry(_)));
        stage.press(&["tab", "shift+tab"]);
        assert!(matches!(stage.selected(), RowId::Entry(_)));
        stage.press(&["escape"]);
        assert_eq!(stage.selected(), RowId::Project("work".to_owned()));
        stage.press(&["escape"]);
        assert_eq!(stage.page(), Page::Cockpit);
    }
}

#[test]
fn many_projects_are_counted_beside_the_folders_and_reached_by_keys_and_clicks() {
    for (size, more) in [((130, 40), "6 more ›"), ((80, 24), "7 more ›")] {
        let stage = Stage::on_projects(size.0, size.1);
        for name in ["Aaa", "Bbb", "Ccc", "Ddd", "Eee", "Fff"] {
            stage.commit(vec![Change::create("list", fields! { "title": name, "state": "active" })]);
        }
        let all = stage.ui.screen().with(|screen| screen.project_rows());
        stage.press(&["g", "g"]);
        stage.must_show(&[more, "+ New project"]);
        stage.click_text(more);
        stage.must_show(&["‹ "]);
        stage.press(&["g", "g"]);
        for row in all {
            assert_eq!(stage.selected(), row);
            stage.settle();
            assert!(stage.hits().iter().any(|(_, hit)| *hit == Hit::Row(row.clone())), "{row:?}");
            stage.press(&["l"]);
        }
        stage.click_text("New project");
        assert_eq!(stage.ui.capture_text(), "project ");
    }
}

#[test]
fn nothing_of_the_desk_is_clickable_outside_the_page_at_odd_sizes() {
    let stage = Stage::on_projects(130, 40);
    for number in 0..300 {
        stage.write(&format!("Work/Website/photos/shot {number:03}.png"));
    }
    stage.come_back();
    stage.press(&["j"]);
    for (width, height) in
        [(300, 80), (200, 55), (200, 28), (118, 30), (100, 21), (80, 24), (62, 20), (40, 12)]
    {
        stage.app.resize(width, height);
        stage.settle();
        for keys in [&["g", "g"][..], &["shift+g"], &["escape", "j"]] {
            stage.press(keys);
            let is_of_the_desk = |hit: &Hit| {
                matches!(
                    hit,
                    Hit::OnDesk(_) | Hit::Row(RowId::File(_) | RowId::Attachment(_) | RowId::Entry(_))
                )
            };
            let is_outside = |(_, y): (u16, u16)| y < 3 || y >= height - 1;
            let wrong = stage.hits().into_iter().find(|(at, hit)| is_of_the_desk(hit) && is_outside(*at));
            assert!(wrong.is_none(), "{width}x{height} {wrong:?}\n{}", stage.app.text());
            let selected = stage.selected();
            let is_seen = stage.hits().iter().any(|(_, hit)| *hit == Hit::Row(selected.clone()));
            assert!(is_seen, "{width}x{height} {selected:?}\n{}", stage.app.text());
        }
    }
}

#[test]
fn the_wheel_scrolls_the_sheets_and_the_choice_stays() {
    let stage = Stage::on_projects(80, 24);
    let chosen = stage.selected();
    assert!(!stage.shows("Logo.png"));
    for _ in 0..4 {
        stage.app.scroll(10, 14, true);
        stage.settle();
    }
    stage.must_show(&["Logo.png"]);
    assert_eq!(stage.selected(), chosen);
}

#[test]
fn every_text_of_the_desk_is_readable_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| life_tui::theme::Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in [(130, 40), (80, 24)] {
            let stage = Stage::on_projects(size.0, size.1);
            for keys in [&[][..], &["j"], &["l"], &["tab"], &["tab", "h"]] {
                stage.press(keys);
                stage.wait_for_files();
                let frame = stage.app.render();
                for (x, y) in
                    (3..u32::from(size.1) - 1).flat_map(|y| (0..u32::from(size.0)).map(move |x| (x, y)))
                {
                    let cell = frame.cell(x, y).unwrap();
                    if cell.symbol.chars().any(char::is_alphanumeric) {
                        let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                        assert!(contrast >= 4.5, "{size:?} {x} {y} {contrast}\n{}", stage.app.text());
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn a_file_opens_in_its_program_and_its_folder_in_the_file_manager() {
    let stage = Stage::on_projects(130, 44);
    let table = stage.home().join("Work/Website/Visitors.csv");
    stage.select(RowId::File(table.clone()));
    stage.must_show(&["Visitors.csv", "26 December 2026", "~/Work/Website"]);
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
    stage.must_show(&["y files in Yazi"]);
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
    stage.must_show(&["sea.jpg", "blog.xlsx", "1 table, 1 photo"]);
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
    stage.must_show(&["first post.md", "Added project: Blog, files in ~/Blog"]);
    stage.press(&["enter", "a"]);
    assert_eq!(stage.ui.capture_text(), "");
    stage.must_show(&["in Blog"]);
    stage.enter("Write the second post tomorrow");
    stage.must_show(&["To do in Blog", "Write the second post"]);
    let task = stage.saved().tasks.open.first().cloned().unwrap();
    assert_eq!((task.list.as_deref(), task.day), (Some("blog"), TODAY.tomorrow().ok()));
}

#[test]
fn files_of_other_types_are_counted_and_open_with_enter() {
    for size in [(130, 60), (59, 40)] {
        let stage = Stage::on_projects(size.0, size.1);
        for number in 0..12 {
            stage.write(&format!("Home/Kitchen/photo {number:02}.jpg"));
        }
        stage.write("Home/Kitchen/drawing.step");
        stage.come_back();
        stage.select(RowId::Project("home".to_owned()));
        stage.wait_for_files();
        stage.press(&["enter"]);
        stage.must_show(&["15 files", "photo 02.jpg", "1 more"]);
        assert!(!stage.shows("drawing.step"));
        stage.select(RowId::MoreFiles(FileType::Other));
        stage.press(&["enter"]);
        stage.must_show(&["drawing.step", "Show fewer"]);
        assert_eq!(stage.selected(), stage.file("Home/Kitchen/drawing.step"));
        stage.select(RowId::MoreFiles(FileType::Other));
        stage.press(&["enter"]);
        assert!(!stage.shows("drawing.step"));
    }
}

#[test]
fn a_folder_from_another_computer_is_told_and_new_files_come_with_the_focus() {
    let stage = Stage::on_projects(130, 44);
    stage.press(&["h"]);
    stage.press(&["a", "ctrl+u"]);
    stage.enter("project Work ~/Elsewhere");
    stage.wait_for_files();
    stage.must_show(&["Elsewhere", "not here"]);
    stage.select(RowId::Attachment("work/~/Elsewhere".to_owned()));
    stage.must_show(&["It is not on this computer"]);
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
    stage.press(&["tab", "tab", "j", "j", "space"]);
    assert_eq!(stage.saved().projects.get("work").unwrap().open_tasks, before - 1);
    stage.select(RowId::Project("work".to_owned()));
    stage.press(&["g", "l"]);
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
        stage.press(&["enter"]);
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
    assert!(stage.shows("Compet… v2.csv") && !stage.shows("Compet… v1.csv"));
    let newest = stage.file("Work/Website/Competitors v2.csv");
    stage.select(newest.clone());
    stage.must_show(&["z older versions", "1 older version, z shows it"]);
    stage.press(&["z", "l"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/Competitors v1.csv"));
    stage.must_show(&["Compet… v1.csv", "old, ", "An older version, z folds it"]);
    stage.press(&["z"]);
    assert_eq!(stage.selected(), newest);
    assert!(!stage.shows("Compet… v1.csv"));
    let behind = Hit::OnDesk(OnDesk::Versions(stage.home().join("Work/Website/Competitors v2.csv")));
    stage.click(&behind);
    assert!(stage.shows("Compet… v1.csv"));
    stage.click(&behind);
    assert!(!stage.shows("Compet… v1.csv"));
    stage.select(stage.file("Work/Website/Visitors.csv"));
    stage.press(&["z"]);
    stage.must_show(&["There are no older versions here"]);
}

#[test]
fn a_table_is_seen_beside_and_closer_with_space() {
    let stage = Stage::on_projects(130, 44);
    stage.select(stage.file("Work/Website/Visitors.csv"));
    stage.wait_for_files();
    stage.must_show(&["Month", "From search", "6 rows, 4 columns", "Space look closer"]);
    stage.press(&["space"]);
    stage.must_show(&["Visitors.csv", "~/Work/Website", "2 of 8", "Signed up", "88", "Space close"]);
    assert!(!stage.shows("+ New project"));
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
    stage.must_show(&["Prices 2027.csv", "3 of 8", "Support", "Phone"]);
    stage.press(&["enter"]);
    assert_eq!(stage.opened.borrow().len(), 1);
    stage.press(&["escape"]);
    stage.must_show(&["+ New project"]);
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
    stage.must_show(&["+ New project"]);
}

#[test]
fn tables_and_photos_of_all_projects_stand_together() {
    let stage = Stage::on_projects(130, 44);
    stage.must_show(&["Tables", "Photos", "Documents"]);
    stage.press(&["l", "l", "l", "l"]);
    assert_eq!(stage.selected(), RowId::Collection(FileType::Table));
    stage.must_show(&[
        "All tables",
        "5 tables",
        "December 2026  5",
        "By project",
        "Budget.csv",
        "Visitors.csv",
    ]);
    assert!(!stage.shows("+ Attach") && !stage.shows("To do in"));
    stage.press(&["enter"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/Visitors.csv"));
    stage.wait_for_files();
    stage.must_show(&["In Work", "From search"]);
    stage.press(&["+"]);
    stage.must_show(&["Choose a project first"]);
    stage.press(&["y"]);
    assert_eq!(stage.shown.borrow().len(), 1);
    stage.select(RowId::Collection(FileType::Photo));
    stage.press(&["enter", "space"]);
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
    stage.press(&["h", "h", "h"]);
    for attachment in ["work/~/Work/Website", "home/~/Home/Kitchen"] {
        let list = attachment.split('/').next().unwrap();
        stage.select(RowId::Project(list.to_owned()));
        stage.select(RowId::Attachment(attachment.to_owned()));
        stage.press(&["d", "d"]);
        stage.wait_for_files();
    }
    assert!(!stage.shows("Photos"));
    stage.must_show(&["Tables"]);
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
    stage.press(&["enter", "shift+g"]);
    assert_eq!(stage.selected(), RowId::MoreFiles(FileType::Photo));
    stage.press(&["enter"]);
    assert!(matches!(stage.selected(), RowId::File(_)), "the first new one is chosen");
    stage.press(&["shift+g", "h"]);
    assert_eq!(stage.selected(), stage.file("Work/Website/photos/Logo.png"));
}

#[test]
fn a_adds_a_task_to_the_chosen_folder_and_the_words_on_the_note_are_a_button() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::on_projects(size.0, size.1);
        let list = fields! { "title": "Dacha", "state": "active" };
        stage.commit(vec![Change::set("list", "dacha", list)]);
        stage.select(RowId::Project("dacha".to_owned()));
        stage.click_text("adds a task");
        assert_eq!(stage.ui.capture_text(), "");
        stage.must_show(&["in Dacha"]);
        stage.enter("Buy nails");
        stage.must_show(&["To do in Dacha", "Buy nails"]);
        assert!(!stage.shows("adds a task"));
        let task = stage.saved().tasks.open.into_iter().find(|task| task.text == "Buy nails").unwrap();
        assert_eq!(task.list.as_deref(), Some("dacha"));
        stage.click(&Hit::OnDesk(OnDesk::NewProject));
        assert_eq!(stage.ui.capture_text(), "project ");
        stage.enter("Garden");
        assert!(stage.saved().projects.get("garden").is_some());
    }
}

#[test]
fn projects_come_before_the_piles_and_small_kinds_share_one() {
    for (size, folders) in [((130, 40), 4), ((80, 24), 3)] {
        let stage = Stage::on_projects(size.0, size.1);
        for name in ["Aaa", "Bbb", "Ccc", "Ddd"] {
            stage.commit(vec![Change::create("list", fields! { "title": name, "state": "active" })]);
        }
        for name in ["clip.mp4", "song.mp3", "words.md", "more.md", "last.md", "strange.xyz"] {
            stage.write(&format!("Work/Website/{name}"));
        }
        stage.come_back();
        let mut shown: Vec<RowId> = stage
            .hits()
            .into_iter()
            .filter_map(|(_, hit)| match hit {
                Hit::Row(id @ (RowId::Project(_) | RowId::Collection(_))) => Some(id),
                _ => None,
            })
            .collect();
        shown.sort_by_key(|id| format!("{id:?}"));
        shown.dedup();
        let count = shown.iter().filter(|id| matches!(id, RowId::Project(_))).count();
        assert!(count >= folders, "{size:?} {shown:?}\n{}", stage.app.text());
        let piles = stage.ui.screen().with(|screen| screen.collections());
        assert_eq!(piles, [FileType::Table, FileType::Document, FileType::Other]);
        assert!(piles.into_iter().all(|pile| shown.contains(&RowId::Collection(pile))));
        stage.select(RowId::Collection(FileType::Other));
        stage.must_show(&["Other files  6 files", "clip.mp4", "song.mp3"]);
        assert!(!stage.shows("strange.xyz") && !stage.shows("words.md"));
        stage.press(&["enter"]);
        assert!(matches!(stage.selected(), RowId::File(_)));
        assert_eq!(stage.ui.screen().with(|screen| screen.collection()), Some(FileType::Other));
    }
}

#[test]
fn a_goal_on_the_note_stands_under_the_tasks_and_is_never_dropped_here() {
    let stage = Stage::on_projects(130, 44);
    let frame = stage.app.text();
    let at = |text: &str| frame.find(text).unwrap_or_else(|| panic!("no {text} in\n{frame}"));
    assert!(at("Ask two clients") < at("→ Launch the product"));
    assert!(stage.line_with("Write the launch").contains('→'));
    let goal = stage.ui.screen().with(|screen| screen.goals_of_project()[0].reference.clone());
    stage.select(RowId::Goal(goal.clone()));
    stage.press(&["d", "d"]);
    stage.must_show(&["A goal is dropped on Goals"]);
    let is_there = |stage: &Stage| {
        stage.ui.screen().with(|screen| screen.goals_of_project().iter().any(|one| one.reference == goal))
    };
    assert!(is_there(&stage));
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Goals);
    let wide = Stage::on_projects(200, 55);
    assert!(wide.line_with("Send the invoice").contains("→ Save 12 000 USD"), "{}", wide.app.text());
}

#[test]
fn what_undo_brings_back_on_the_desk_is_chosen_again() {
    let stage = Stage::on_projects(130, 44);
    let folder = RowId::Attachment("home/~/Home/Kitchen".to_owned());
    stage.select(RowId::Project("home".to_owned()));
    stage.wait_for_files();
    stage.select(folder.clone());
    stage.press(&["d", "d"]);
    stage.wait_for_files();
    assert_eq!(stage.selected(), RowId::Project("home".to_owned()));
    stage.press(&["u"]);
    stage.wait_for_files();
    assert_eq!(stage.selected(), folder);
    stage.must_show(&["Undone: ~/Home/Kitchen"]);
    let task = stage.ui.screen().with(|screen| screen.note_rows()[0].clone());
    stage.select(task.clone());
    stage.press(&["space"]);
    assert_ne!(stage.selected(), task);
    stage.press(&["u"]);
    assert_eq!(stage.selected(), task);
}

#[test]
fn a_project_with_a_missing_folder_says_so_and_the_footer_tells_where_tab_goes() {
    let stage = Stage::on_projects(130, 44);
    stage.must_show(&["Tab files"]);
    stage.add("project Far ~/Nowhere");
    stage.wait_for_files();
    stage.must_show(&["Far  not on this computer", "Its folder is not on this"]);
    assert!(!stage.shows("0 files") && !stage.shows("folders are empty"));
    stage.commit(vec![Change::set("list", "bare", fields! { "title": "Bare", "state": "active" })]);
    stage.select(RowId::Project("bare".to_owned()));
    assert!(!stage.shows("Tab files") && !stage.shows("Tab tasks"));
    stage.add("Think");
    stage.press(&["escape"]);
    stage.select(RowId::Project("bare".to_owned()));
    stage.must_show(&["Tab tasks"]);
    stage.press(&["tab"]);
    assert!(matches!(stage.selected(), RowId::Entry(_)));
}

#[test]
fn a_long_line_leaves_no_scroll_for_the_next_one() {
    let stage = Stage::on_projects(130, 40);
    for name in
        ["Kitchen works of the old house by the river that nobody sees", &"a very long name ".repeat(9)]
    {
        stage.click(&Hit::OnDesk(OnDesk::NewProject));
        stage.enter(name);
        stage.click(&Hit::OnDesk(OnDesk::NewProject));
        assert!(stage.line_with("› ").contains("› project"), "{}", stage.app.text());
        stage.app.type_text("Garden");
        assert!(stage.line_with("› ").contains("› project Garden"), "{}", stage.app.text());
        stage.press(&["escape"]);
    }
}

#[test]
fn small_sheets_keep_the_end_of_a_name() {
    let stage = Stage::on_projects(80, 24);
    for name in ["scan-45.pdf", "scan-35.pdf"] {
        stage.write(&format!("Work/Website/{name}"));
    }
    stage.come_back();
    stage.must_show(&["-45.pdf", "-35.pdf"]);
}
