use life_tui::voxtype::Voxtype;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

pub(crate) struct Daemon {
    runtime: TempDir,
    process: Option<Child>,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(process) = &mut self.process {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}

impl Daemon {
    pub(crate) fn asleep() -> Self {
        Self { runtime: TempDir::new().unwrap(), process: None }
    }

    pub(crate) fn ready() -> Self {
        let mut daemon = Self::asleep();
        daemon.wake();
        daemon
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.runtime.path().join("voxtype")
    }

    pub(crate) fn program(&self) -> PathBuf {
        self.folder().join("voxtype")
    }

    pub(crate) fn wake(&mut self) {
        fs::create_dir(self.folder()).unwrap();
        symlink(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daemon/stub-voxtype"), self.program())
            .unwrap();
        let named_so = self.folder().join("voxtype-daemon");
        symlink("/bin/sh", &named_so).unwrap();
        let process = Command::new(named_so).args(["-c", "read end"]).stdin(Stdio::piped()).spawn().unwrap();
        let name = format!("/proc/{}/comm", process.id());
        while fs::read_to_string(&name).unwrap().trim() != "voxtype-daemon" {
            thread::sleep(Duration::from_millis(1));
        }
        self.runs_as(process.id());
        self.process = Some(process);
        self.becomes("idle");
    }

    pub(crate) fn runs_as(&self, process: u32) {
        fs::write(self.folder().join("voxtype.lock"), process.to_string()).unwrap();
    }

    pub(crate) fn becomes(&self, state: &str) {
        let new = self.folder().join("state.tmp");
        fs::write(&new, state).unwrap();
        fs::rename(new, self.folder().join("state")).unwrap();
    }

    pub(crate) fn will_hear(&self, words: &str) {
        fs::write(self.folder().join("words"), words).unwrap();
    }

    pub(crate) fn starts_slowly(&self) {
        fs::write(self.folder().join("starts-slowly"), "").unwrap();
    }

    pub(crate) fn refuses(&self) {
        fs::write(self.folder().join("refuses"), "").unwrap();
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.folder().join("asked")).unwrap_or_default();
        asked.lines().map(|line| line.split(" --").next().unwrap().to_owned()).collect()
    }

    pub(crate) fn voxtype(&self) -> Voxtype {
        Voxtype::new(self.folder(), self.program())
    }
}
