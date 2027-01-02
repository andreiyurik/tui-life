use life_core::Change;
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::person::{Answer, OpenCall, Person, View};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs::Permissions;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

const LONGEST_WAIT_TO_BE_HEARD: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Note {
    Looked(String),
    Saved { said: String, shown: Vec<BeforeAndAfter> },
    TookBack { said: String, told: String },
    Opens { said: String, view: View },
    Asks { said: String, changes: Vec<Change>, shown: Vec<BeforeAndAfter> },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Call {
    Begins,
    Wanted,
    Tells(Note),
}

pub struct Reply(UnixStream);

impl Reply {
    pub fn send(mut self, answer: &Answer) -> io::Result<()> {
        write_line(&mut self.0, answer)
    }
}

#[derive(Default)]
struct AtWork {
    request: Option<String>,
    open_calls: usize,
    once_quiet: Option<Box<dyn FnOnce() + Send>>,
    is_closed: bool,
}

pub struct Desk {
    folder: TempDir,
    at_work: Arc<Mutex<AtWork>>,
}

impl Desk {
    pub fn open(on_note: impl Fn(Note, Reply) + Send + Clone + 'static) -> io::Result<Self> {
        let (folder, listener) = listen_where_only_this_person_may()?;
        let at_work = Arc::new(Mutex::new(AtWork::default()));
        let known = at_work.clone();
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if known.lock().unwrap_or_else(PoisonError::into_inner).is_closed {
                    return;
                }
                let (on_note, known) = (on_note.clone(), known.clone());
                thread::spawn(move || {
                    let at_work = || known.lock().unwrap_or_else(PoisonError::into_inner);
                    let Ok(call) = read_line(&stream) else { return };
                    match call {
                        Call::Begins => {
                            let wanted = {
                                let mut at_work = at_work();
                                at_work.open_calls += 1;
                                at_work.request.clone()
                            };
                            let _ = write_line(&mut &stream, &wanted);
                            let _ = (&stream).read(&mut [0]);
                            let once_quiet = {
                                let mut at_work = at_work();
                                at_work.open_calls -= 1;
                                if at_work.open_calls == 0 { at_work.once_quiet.take() } else { None }
                            };
                            if let Some(tell) = once_quiet {
                                tell();
                            }
                        }
                        Call::Wanted => {
                            let wanted = at_work().request.clone();
                            let _ = write_line(&mut &stream, &wanted);
                        }
                        Call::Tells(note @ (Note::Asks { .. } | Note::Opens { .. })) => {
                            on_note(note, Reply(stream))
                        }
                        Call::Tells(note) => {
                            let Ok(heard) = stream.try_clone() else { return };
                            on_note(note, Reply(stream));
                            let _ = write_line(&mut &heard, &());
                        }
                    }
                });
            }
        });
        Ok(Self { folder, at_work })
    }

    pub fn socket(&self) -> PathBuf {
        socket_in(self.folder.path())
    }

    fn at_work(&self) -> MutexGuard<'_, AtWork> {
        self.at_work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn work_for(&self, request: Option<&str>) {
        self.at_work().request = request.map(str::to_owned);
    }

    pub fn begin_or_tell_once_quiet(&self, request: &str, tell: impl FnOnce() + Send + 'static) -> bool {
        let mut at_work = self.at_work();
        let is_quiet = at_work.open_calls == 0;
        if is_quiet {
            at_work.request = Some(request.to_owned());
        } else {
            at_work.once_quiet = Some(Box::new(tell));
        }
        is_quiet
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        {
            let mut at_work = self.at_work();
            at_work.request = None;
            at_work.once_quiet = None;
            at_work.is_closed = true;
        }
        let _ = UnixStream::connect(self.socket());
    }
}

fn listen_where_only_this_person_may() -> io::Result<(TempDir, UnixListener)> {
    let cleared_at_logout = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|it| it.is_absolute());
    let listen_in = |place: PathBuf| {
        let private = Permissions::from_mode(0o700);
        let folder = tempfile::Builder::new().prefix("life-").permissions(private).tempdir_in(place)?;
        let listener = UnixListener::bind(socket_in(folder.path()))?;
        Ok((folder, listener))
    };
    match cleared_at_logout.map(listen_in) {
        Some(Ok(listening)) => Ok(listening),
        Some(Err(_)) | None => listen_in(env::temp_dir()),
    }
}

fn socket_in(folder: &Path) -> PathBuf {
    folder.join("desk")
}

fn tell(socket: &Path, call: &Call) -> io::Result<UnixStream> {
    let mut stream = UnixStream::connect(socket)?;
    write_line(&mut stream, call)?;
    Ok(stream)
}

fn tell_and_wait_until_heard(socket: &Path, note: Note) {
    let Ok(stream) = tell(socket, &Call::Tells(note)) else { return };
    if stream.set_read_timeout(Some(LONGEST_WAIT_TO_BE_HEARD)).is_ok() {
        let _ = (&stream).read(&mut [0]);
    }
}

fn ask(socket: &Path, note: Note) -> io::Result<Answer> {
    match read_line(&tell(socket, &Call::Tells(note))?) {
        Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(Answer::Refused(String::new())),
        answer => answer,
    }
}

pub(crate) struct PersonAtTheDesk {
    pub(crate) socket: PathBuf,
}

impl Person for PersonAtTheDesk {
    fn call_begins(&self) -> Result<OpenCall, String> {
        let begun = tell(&self.socket, &Call::Begins).and_then(|stream| Ok((read_line(&stream)?, stream)));
        let (said, stream) = begun.map_err(|error: io::Error| error.to_string())?;
        Ok(OpenCall { said, until_it_ends: Box::new(stream) })
    }

    fn request_wanted(&self) -> Result<Option<String>, String> {
        let wanted = tell(&self.socket, &Call::Wanted).and_then(|stream| read_line(&stream));
        wanted.map_err(|error: io::Error| error.to_string())
    }

    fn looked(&self, what: &str) {
        tell_and_wait_until_heard(&self.socket, Note::Looked(what.to_owned()));
    }

    fn saved(&self, said: &str, shown: &[BeforeAndAfter]) {
        let note = Note::Saved { said: said.to_owned(), shown: shown.to_vec() };
        tell_and_wait_until_heard(&self.socket, note);
    }

    fn took_back(&self, said: &str, told: &str) {
        let note = Note::TookBack { said: said.to_owned(), told: told.to_owned() };
        tell_and_wait_until_heard(&self.socket, note);
    }

    fn opens(&self, said: &str, view: View) -> Result<Answer, String> {
        let note = Note::Opens { said: said.to_owned(), view };
        ask(&self.socket, note).map_err(|error| error.to_string())
    }

    fn ask(&self, said: &str, changes: Vec<Change>, shown: Vec<BeforeAndAfter>) -> Result<Answer, String> {
        let note = Note::Asks { said: said.to_owned(), changes, shown };
        ask(&self.socket, note).map_err(|error| error.to_string())
    }
}

fn read_line<T: DeserializeOwned>(stream: &UnixStream) -> io::Result<T> {
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    if line.is_empty() {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    serde_json::from_str(&line).map_err(io::Error::from)
}

fn write_line(stream: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}
