use life_core::Change;
use life_tools::person::{Answer, Person};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread;
use tempfile::TempDir;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Note {
    Looked(String),
    Saved(Vec<String>),
    Asks { changes: Vec<Change>, told: Vec<String> },
}

pub struct Reply(UnixStream);

impl Reply {
    pub fn send(mut self, answer: &Answer) -> io::Result<()> {
        write_line(&mut self.0, answer)
    }
}

pub struct Desk {
    folder: TempDir,
}

impl Desk {
    pub fn open(on_note: impl Fn(Note, Reply) + Send + Clone + 'static) -> io::Result<Self> {
        let folder = tempfile::Builder::new().prefix("life-").tempdir()?;
        let listener = UnixListener::bind(socket_in(folder.path()))?;
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let on_note = on_note.clone();
                thread::spawn(move || {
                    let mut line = String::new();
                    let read = BufReader::new(&stream).read_line(&mut line);
                    if let (Ok(_), Ok(note)) = (read, serde_json::from_str(&line)) {
                        on_note(note, Reply(stream));
                    }
                });
            }
        });
        Ok(Self { folder })
    }

    pub fn socket(&self) -> PathBuf {
        socket_in(self.folder.path())
    }
}

fn socket_in(folder: &Path) -> PathBuf {
    folder.join("desk")
}

fn tell(socket: &Path, note: &Note) -> io::Result<UnixStream> {
    let mut stream = UnixStream::connect(socket)?;
    write_line(&mut stream, note)?;
    Ok(stream)
}

fn ask(socket: &Path, changes: Vec<Change>, told: Vec<String>) -> io::Result<Answer> {
    let stream = tell(socket, &Note::Asks { changes, told })?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(Answer::Refused(String::new()));
    }
    serde_json::from_str(&line).map_err(io::Error::from)
}

pub(crate) struct PersonAtTheDesk {
    pub(crate) socket: PathBuf,
}

impl Person for PersonAtTheDesk {
    fn looked(&self, what: &str) {
        let _ = tell(&self.socket, &Note::Looked(what.to_owned()));
    }

    fn saved(&self, told: &[String]) {
        let _ = tell(&self.socket, &Note::Saved(told.to_vec()));
    }

    fn ask(&self, changes: Vec<Change>, told: Vec<String>) -> Result<Answer, String> {
        ask(&self.socket, changes, told).map_err(|error| error.to_string())
    }
}

fn write_line(stream: &mut UnixStream, value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}
