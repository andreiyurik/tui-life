use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fd::OwnedFd;
use rustix::fs::inotify::{CreateFlags, WatchFlags, add_watch, init};
use rustix::io::read;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, process, thread};

const FOLDER: &str = "voxtype";
const PROGRAM: &str = "voxtype";
const STATE: &str = "state";
const LOCK: &str = "voxtype.lock";
const CHANGES: WatchFlags = WatchFlags::ONLYDIR
    .union(WatchFlags::CREATE)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::CLOSE_WRITE)
    .union(WatchFlags::DELETE)
    .union(WatchFlags::DELETE_SELF);
const BETWEEN_LOOKS_WHILE_BUSY: Timespec = Timespec { tv_sec: 0, tv_nsec: 500_000_000 };
const BETWEEN_LOOKS_WITHOUT_NEWS: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Absent,
    Silent,
    Listening,
    Writing,
}

impl Phase {
    fn named(state: &str) -> Self {
        match state.trim() {
            "recording" | "streaming" => Self::Listening,
            "transcribing" | "outputting" => Self::Writing,
            _ => Self::Silent,
        }
    }

    pub const fn is_busy(self) -> bool {
        matches!(self, Self::Listening | Self::Writing)
    }
}

#[derive(Clone, Debug)]
pub struct Voxtype {
    folder: PathBuf,
    program: PathBuf,
}

impl Voxtype {
    pub fn of_this_computer() -> Option<Self> {
        let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
        Some(Self::new(runtime.join(FOLDER), PathBuf::from(PROGRAM)))
    }

    pub const fn new(folder: PathBuf, program: PathBuf) -> Self {
        Self { folder, program }
    }

    pub fn phase(&self) -> Phase {
        match fs::read_to_string(self.folder.join(STATE)) {
            Ok(state) if self.is_alive() => Phase::named(&state),
            _ => Phase::Absent,
        }
    }

    fn is_alive(&self) -> bool {
        let number = fs::read_to_string(self.folder.join(LOCK)).ok();
        let number = number.and_then(|number| number.trim().parse::<u32>().ok());
        number.is_some_and(|number| Path::new("/proc").join(number.to_string()).exists())
    }

    pub fn follow(self, tell: impl Fn(Phase) -> bool + Send + 'static) {
        thread::spawn(move || {
            let mut news = News::open();
            let mut told = Phase::Absent;
            while news.watch(&self.folder) {
                let phase = self.phase();
                if phase != told && !tell(phase) {
                    return;
                }
                told = phase;
                news.wait(phase.is_busy());
            }
        });
    }

    pub fn file_for_words(&self) -> PathBuf {
        self.folder.join(format!("life-{}.txt", process::id()))
    }

    pub fn start_into(&self, file: &Path, on_failure: impl FnOnce() + Send + 'static) {
        let mut into = OsString::from("--file=");
        into.push(file);
        self.tell_daemon(vec!["start".into(), into], on_failure);
    }

    pub fn stop(&self) {
        self.tell_daemon(vec!["stop".into()], || {});
    }

    pub fn cancel(&self) {
        self.tell_daemon(vec!["cancel".into()], || {});
    }

    fn tell_daemon(&self, words: Vec<OsString>, on_failure: impl FnOnce() + Send + 'static) {
        let mut command = Command::new(&self.program);
        command.arg("record").args(words);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        thread::spawn(move || {
            if !command.status().is_ok_and(|status| status.success()) {
                on_failure();
            }
        });
    }
}

pub fn take_words(file: &Path) -> io::Result<String> {
    let words = fs::read_to_string(file);
    let mut result = file.as_os_str().to_owned();
    result.push(".done");
    let _ = fs::remove_file(file);
    let _ = fs::remove_file(result);
    words
}

struct News(Option<OwnedFd>);

impl News {
    fn open() -> Self {
        Self(init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok())
    }

    fn watch(&mut self, folder: &Path) -> bool {
        let is_watched = |folder: &Path| {
            let news = self.0.as_ref()?;
            add_watch(news, folder, CHANGES).ok()
        };
        let around = folder.parent().filter(|_| !folder.is_dir());
        let is_missed = around.is_some_and(|around| is_watched(around).is_none());
        if is_missed || (folder.is_dir() && is_watched(folder).is_none()) {
            self.0 = None;
        }
        folder.is_dir() || around.is_some_and(Path::is_dir)
    }

    fn wait(&self, is_busy: bool) {
        let Some(news) = &self.0 else {
            thread::sleep(BETWEEN_LOOKS_WITHOUT_NEWS);
            return;
        };
        let longest = is_busy.then_some(&BETWEEN_LOOKS_WHILE_BUSY);
        let _ = poll(&mut [PollFd::new(news, PollFlags::IN)], longest);
        let mut told = [0; 4096];
        while read(news, &mut told).is_ok_and(|length| length > 0) {}
    }
}
