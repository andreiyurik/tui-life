use life_core::Change;
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::person::{Answer, Person};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use tempfile::TempDir;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Note {
    Looked(String),
    Saved { said: String, shown: Vec<BeforeAndAfter> },
    TookBack { said: String, told: String },
    Asks { said: String, changes: Vec<Change>, shown: Vec<BeforeAndAfter> },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Call {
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
    is_closed: bool,
}

pub struct Desk {
    folder: TempDir,
    at_work: Arc<Mutex<AtWork>>,
}

impl Desk {
    pub fn open(on_note: impl Fn(Note, Reply) + Send + Clone + 'static) -> io::Result<Self> {
        let folder = tempfile::Builder::new().prefix("life-").tempdir()?;
        let listener = UnixListener::bind(socket_in(folder.path()))?;
        let at_work = Arc::new(Mutex::new(AtWork::default()));
        let known = at_work.clone();
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if known.lock().unwrap_or_else(PoisonError::into_inner).is_closed {
                    return;
                }
                let (on_note, known) = (on_note.clone(), known.clone());
                thread::spawn(move || {
                    let Ok(call) = read_line(&stream) else { return };
                    match call {
                        Call::Wanted => {
                            let wanted = known.lock().unwrap_or_else(PoisonError::into_inner).request.clone();
                            let _ = write_line(&mut &stream, &wanted);
                        }
                        Call::Tells(note) => on_note(note, Reply(stream)),
                    }
                });
            }
        });
        Ok(Self { folder, at_work })
    }

    pub fn socket(&self) -> PathBuf {
        socket_in(self.folder.path())
    }

    pub fn work_for(&self, request: Option<&str>) {
        self.at_work.lock().unwrap_or_else(PoisonError::into_inner).request = request.map(str::to_owned);
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let closed = AtWork { request: None, is_closed: true };
        *self.at_work.lock().unwrap_or_else(PoisonError::into_inner) = closed;
        let _ = UnixStream::connect(self.socket());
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
    fn request_wanted(&self) -> Result<Option<String>, String> {
        let wanted = tell(&self.socket, &Call::Wanted).and_then(|stream| read_line(&stream));
        wanted.map_err(|error: io::Error| error.to_string())
    }

    fn looked(&self, what: &str) {
        let _ = tell(&self.socket, &Call::Tells(Note::Looked(what.to_owned())));
    }

    fn saved(&self, said: &str, shown: &[BeforeAndAfter]) {
        let note = Note::Saved { said: said.to_owned(), shown: shown.to_vec() };
        let _ = tell(&self.socket, &Call::Tells(note));
    }

    fn took_back(&self, said: &str, told: &str) {
        let note = Note::TookBack { said: said.to_owned(), told: told.to_owned() };
        let _ = tell(&self.socket, &Call::Tells(note));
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
