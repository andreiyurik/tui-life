pub mod level;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fd::OwnedFd;
use rustix::fs::inotify::{CreateFlags, WatchFlags, add_watch, init};
use rustix::io::read;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

const FOLDER: &str = "voxtype";
const PROGRAM: &str = "voxtype";
const STATE: &str = "state";
const LOCK: &str = "voxtype.lock";
const SOUND: &str = "audio.sock";
const CHANGES: WatchFlags = WatchFlags::ONLYDIR
    .union(WatchFlags::CREATE)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::CLOSE_WRITE)
    .union(WatchFlags::DELETE)
    .union(WatchFlags::DELETE_SELF);
const BETWEEN_LOOKS_WHILE_BUSY: Timespec = Timespec { tv_sec: 0, tv_nsec: 500_000_000 };
const BETWEEN_LOOKS_WITHOUT_NEWS: Duration = Duration::from_millis(100);
const BETWEEN_LOOKS_AT_AN_ORDER: Duration = Duration::from_millis(5);
const LONGEST_ORDER: Duration = Duration::from_secs(3);
const LONGEST_GOODBYE: Duration = Duration::from_millis(500);
const FOLLOWER: &str = "follow-voxtype";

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
        let name = number.and_then(|number| fs::read_to_string(format!("/proc/{number}/comm")).ok());
        name.is_some_and(|name| name.contains(PROGRAM))
    }

    pub fn socket_of_the_sound(&self) -> PathBuf {
        self.folder.join(SOUND)
    }

    pub fn file_for_words(&self) -> PathBuf {
        self.folder.join(format!("life-{}.txt", process::id()))
    }

    fn asked_to(&self, words: impl IntoIterator<Item = OsString>) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("record").args(words);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }
}

pub struct Watch {
    voxtype: Voxtype,
    told: Mutex<Phase>,
    tell: Box<dyn Fn(Phase) -> bool + Send + Sync>,
}

impl Watch {
    pub fn over(voxtype: Voxtype, tell: impl Fn(Phase) -> bool + Send + Sync + 'static) -> Arc<Self> {
        let watch = Arc::new(Self { voxtype, told: Mutex::default(), tell: Box::new(tell) });
        let follower = watch.clone();
        let _ = thread::Builder::new().name(FOLLOWER.to_owned()).spawn(move || follower.follow());
        watch
    }

    pub fn look(&self) -> Option<Phase> {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let phase = self.voxtype.phase();
        let is_heard = *told == phase || (self.tell)(phase);
        *told = phase;
        is_heard.then_some(phase)
    }

    fn follow(&self) {
        let mut news = News::open();
        while news.watch(&self.voxtype.folder) {
            let Some(phase) = self.look() else { return };
            news.wait(phase.is_busy());
        }
    }
}

struct Order {
    command: Command,
    told: Box<dyn FnOnce(bool) + Send>,
}

pub struct Orders {
    voxtype: Voxtype,
    queue: Sender<Order>,
}

impl Orders {
    pub fn to(voxtype: Voxtype) -> Self {
        let (queue, orders) = channel();
        thread::spawn(move || carry_out(&orders));
        Self { voxtype, queue }
    }

    pub fn start_into(&self, file: &Path, on_failure: impl FnOnce() + Send + 'static) {
        let mut into = OsString::from("--file=");
        into.push(file);
        self.give(vec!["start".into(), into], |is_done| {
            if !is_done {
                on_failure();
            }
        });
    }

    pub fn stop(&self) {
        self.give(vec!["stop".into()], |_| {});
    }

    pub fn cancel(&self) {
        self.give(vec!["cancel".into()], |_| {});
    }

    pub fn cancel_for_good(&self, file: &Path) {
        let (tell, told) = channel();
        self.give(vec!["cancel".into()], move |is_done| {
            let _ = tell.send(is_done);
        });
        if told.recv_timeout(LONGEST_GOODBYE).is_err() {
            let _ = self.voxtype.asked_to(["cancel".into()]).spawn();
        }
        let began = Instant::now();
        while self.voxtype.phase().is_busy() && began.elapsed() < LONGEST_GOODBYE {
            thread::sleep(BETWEEN_LOOKS_AT_AN_ORDER);
        }
        let _ = take_words(file);
    }

    fn give(&self, words: Vec<OsString>, told: impl FnOnce(bool) + Send + 'static) {
        let _ = self.queue.send(Order { command: self.voxtype.asked_to(words), told: Box::new(told) });
    }
}

fn carry_out(orders: &Receiver<Order>) {
    for Order { mut command, told } in orders {
        told(is_done_in_time(&mut command));
    }
}

fn is_done_in_time(command: &mut Command) -> bool {
    let Ok(mut running) = command.spawn() else { return false };
    let began = Instant::now();
    while began.elapsed() < LONGEST_ORDER {
        match running.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(BETWEEN_LOOKS_AT_AN_ORDER),
            Err(_) => return false,
        }
    }
    let _ = running.kill();
    let _ = running.wait();
    false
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
