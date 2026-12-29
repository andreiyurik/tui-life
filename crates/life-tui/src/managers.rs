use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reveal {
    Folder,
    File,
    With(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manager {
    pub name: &'static str,
    pub program: &'static str,
    pub is_in_terminal: bool,
    reveal: Reveal,
}

const fn in_terminal(name: &'static str, program: &'static str, reveal: Reveal) -> Manager {
    Manager { name, program, is_in_terminal: true, reveal }
}

const fn in_a_window(name: &'static str, program: &'static str, reveal: Reveal) -> Manager {
    Manager { name, program, is_in_terminal: false, reveal }
}

pub const SYSTEM: Manager = in_a_window("System default", "xdg-open", Reveal::Folder);

pub const KNOWN: &[Manager] = &[
    in_terminal("tfm", "tfm", Reveal::Folder),
    in_terminal("Yazi", "yazi", Reveal::File),
    in_terminal("lf", "lf", Reveal::File),
    in_terminal("ranger", "ranger", Reveal::With("--selectfile=")),
    in_terminal("nnn", "nnn", Reveal::Folder),
    in_terminal("superfile", "spf", Reveal::Folder),
    in_terminal("broot", "broot", Reveal::Folder),
    in_terminal("vifm", "vifm", Reveal::With("--select")),
    in_terminal("Midnight Commander", "mc", Reveal::Folder),
    in_a_window("Dolphin", "dolphin", Reveal::With("--select")),
    in_a_window("Files", "nautilus", Reveal::With("--select")),
    in_a_window("Thunar", "thunar", Reveal::Folder),
    in_a_window("Nemo", "nemo", Reveal::Folder),
    in_a_window("PCManFM", "pcmanfm", Reveal::Folder),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub folder: PathBuf,
    pub file: Option<PathBuf>,
}

impl Shown {
    pub fn folder(path: &Path) -> Self {
        Self { folder: path.to_owned(), file: None }
    }

    pub fn file(path: &Path) -> Self {
        Self { folder: path.parent().unwrap_or(path).to_owned(), file: Some(path.to_owned()) }
    }
}

impl Manager {
    pub fn opens(&self) -> &'static str {
        match self.program {
            "tfm" => "files in tfm",
            "yazi" => "files in Yazi",
            "lf" => "files in lf",
            "ranger" => "files in ranger",
            "nnn" => "files in nnn",
            "vifm" => "files in vifm",
            "dolphin" => "files in Dolphin",
            "thunar" => "files in Thunar",
            _ => "file manager",
        }
    }

    pub fn arguments(&self, shown: &Shown) -> Vec<OsString> {
        let Some(file) = &shown.file else { return vec![shown.folder.clone().into()] };
        match self.reveal {
            Reveal::Folder => vec![shown.folder.clone().into()],
            Reveal::File => vec![file.clone().into()],
            Reveal::With(flag) if flag.ends_with('=') => {
                let mut whole = OsString::from(flag);
                whole.push(file);
                vec![whole]
            }
            Reveal::With(flag) => vec![flag.into(), file.clone().into()],
        }
    }

    pub fn command(&self, shown: &Shown) -> Command {
        let mut command = Command::new(self.program);
        command.args(self.arguments(shown)).current_dir(&shown.folder);
        command
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Managers {
    pub installed: Vec<Manager>,
    pub usual: Manager,
}

fn named_by(desktop_file: &str) -> Option<Manager> {
    let name = desktop_file.trim().trim_end_matches(".desktop").to_lowercase();
    KNOWN.iter().find(|manager| name.split('.').any(|part| part == manager.program)).copied()
}

fn is_installed(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| folder.join(program).is_file())
}

fn usual_for_folders() -> String {
    let asked = Command::new("xdg-mime")
        .args(["query", "default", "inode/directory"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    asked.map(|answer| String::from_utf8_lossy(&answer.stdout).into_owned()).unwrap_or_default()
}

impl Managers {
    pub fn of(installed: Vec<Manager>, desktop_file: &str) -> Self {
        let usual = named_by(desktop_file).filter(|manager| installed.contains(manager)).unwrap_or(SYSTEM);
        Self { installed, usual }
    }

    pub fn on_this_computer() -> Self {
        let installed = KNOWN.iter().filter(|manager| is_installed(manager.program)).copied().collect();
        Self::of(installed, &usual_for_folders())
    }

    pub fn chosen(&self, program: Option<&str>) -> Manager {
        let wanted = |manager: &&Manager| Some(manager.program) == program;
        self.installed.iter().find(wanted).copied().unwrap_or(self.usual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(program: &str) -> Manager {
        KNOWN.iter().find(|manager| manager.program == program).copied().unwrap()
    }

    #[test]
    fn the_usual_manager_is_the_one_the_system_opens_folders_with() {
        let installed = vec![known("tfm"), known("yazi"), known("dolphin")];
        let usual = |file: &str| Managers::of(installed.clone(), file).usual.program;
        assert_eq!(usual("tfm.desktop\n"), "tfm");
        assert_eq!(usual("org.kde.dolphin.desktop"), "dolphin");
        assert_eq!(usual("org.gnome.Nautilus.desktop"), "xdg-open", "it is not installed");
        assert_eq!(usual("code.desktop"), "xdg-open");
        let managers = Managers::of(installed, "tfm.desktop");
        assert_eq!(managers.chosen(Some("yazi")).name, "Yazi");
        assert_eq!(managers.chosen(Some("gone")).name, "tfm");
        assert_eq!(managers.chosen(None).name, "tfm");
    }

    #[test]
    fn a_file_is_pointed_at_where_the_manager_can_do_it() {
        let told = |program: &str, shown: &Shown| -> Vec<String> {
            let words = known(program).arguments(shown);
            words.iter().map(|word| word.to_string_lossy().into_owned()).collect()
        };
        let file = Shown::file(Path::new("/home/me/Blog/a b.xlsx"));
        assert_eq!(told("tfm", &file), ["/home/me/Blog"]);
        assert_eq!(told("yazi", &file), ["/home/me/Blog/a b.xlsx"]);
        assert_eq!(told("ranger", &file), ["--selectfile=/home/me/Blog/a b.xlsx"]);
        assert_eq!(told("dolphin", &file), ["--select", "/home/me/Blog/a b.xlsx"]);
        assert_eq!(told("dolphin", &Shown::folder(Path::new("/home/me/Blog"))), ["/home/me/Blog"]);
    }
}
