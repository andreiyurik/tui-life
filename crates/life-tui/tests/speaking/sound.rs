use super::*;
use rustix::fd::OwnedFd;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, listen, socket_with};
use std::io::Read;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

fn frame(number: u32, loudest: f32) -> Vec<u8> {
    let peak = if loudest <= 1e-6 { -120.0 } else { 20.0 * loudest.log10() };
    [number.to_ne_bytes(), (-loudest).to_ne_bytes(), (loudest / 2.0).to_ne_bytes(), peak.to_ne_bytes()]
        .concat()
}

fn goes_on(stream: &mut UnixStream, bytes: &[u8]) -> bool {
    stream.write_all(bytes).is_ok()
}

type Play = fn(UnixStream);

fn sounding(daemon: &Daemon, play: Play) -> Arc<AtomicBool> {
    let listener = UnixListener::bind(daemon.folder().join("audio.sock")).unwrap();
    let is_left = Arc::new(AtomicBool::new(false));
    let left = is_left.clone();
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            play(stream);
            left.store(true, Ordering::Relaxed);
        }
    });
    is_left
}

fn speak(mut stream: UnixStream) {
    for number in 0.. {
        let loudest = if number < 60 { 0.0 } else { 0.6 };
        if !goes_on(&mut stream, &frame(number, loudest)) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn flood(mut stream: UnixStream) {
    let many: Vec<u8> = (0..4096).flat_map(|number| frame(number, 0.5)).collect();
    while goes_on(&mut stream, &many) {}
}

fn rave(mut stream: UnixStream) {
    while goes_on(&mut stream, &[0xa7; 4096]) {}
}

fn drip(mut stream: UnixStream) {
    while goes_on(&mut stream, &[0xa7]) {
        thread::sleep(Duration::from_millis(1));
    }
}

fn halt(mut stream: UnixStream) {
    goes_on(&mut stream, &frame(0, 0.5)[..9]);
    let _ = stream.read_to_end(&mut Vec::new());
}

fn hang_up(_: UnixStream) {}

fn lie(mut stream: UnixStream) {
    let mut number = 0;
    while goes_on(&mut stream, &frame(number, 0.5)) {
        number += 7000;
        thread::sleep(Duration::from_millis(5));
    }
}

fn fill(listener: &UnixListener, path: &Path) -> Vec<OwnedFd> {
    listen(listener, 0).unwrap();
    let call = || {
        let caller =
            socket_with(AddressFamily::UNIX, SocketType::STREAM, SocketFlags::NONBLOCK, None).unwrap();
        connect(&caller, &SocketAddrUnix::new(path).unwrap()).ok().map(|()| caller)
    };
    std::iter::from_fn(call).collect()
}

fn bars_in(stage: &Stage) -> String {
    let shown = stage.app.text();
    let row = shown.lines().find(|line| line.contains("● Listening")).unwrap_or_default();
    row.chars().skip_while(|letter| *letter != '●').filter(|letter| BARS.contains(letter)).collect()
}

fn ends(stage: &Stage, is_left: &AtomicBool) -> bool {
    stage.app.wait_until(PATIENCE, || is_left.load(Ordering::Relaxed))
}

#[test]
fn the_level_is_what_the_socket_tells_and_reading_ends_with_the_listening() {
    for state in ["transcribing", "idle"] {
        let daemon = Daemon::ready();
        let is_left = sounding(&daemon, speak);
        let stage = beside(&daemon, (80, 24), echo);
        assert!(!is_left.load(Ordering::Relaxed));
        stage.hears(&daemon, "recording");
        assert!(stage.app.wait_until(PATIENCE, || bars_in(&stage).contains('▁')));
        assert!(!bars_in(&stage).contains('█'));
        assert!(stage.app.wait_until(PATIENCE, || bars_in(&stage).contains('█')), "{}", bars_in(&stage));
        assert!(!is_left.load(Ordering::Relaxed));
        daemon.becomes(state);
        assert!(ends(&stage, &is_left), "{state}");
        stage.app.idle(UNTIL_THE_LINE_IS_FREE);
        assert_eq!(bars_in(&stage), "");
    }
}

#[test]
fn the_level_reads_as_sound_with_a_gap_between_the_bars_and_a_track_for_what_is_not_measured_yet() {
    for (width, places) in [(130, 16), (80, 16), (50, 13)] {
        let daemon = Daemon::ready();
        let _is_left = sounding(&daemon, speak);
        let stage = beside(&daemon, (width, 24), echo);
        stage.hears(&daemon, "recording");
        assert!(stage.app.wait_until(PATIENCE, || !bars_in(&stage).is_empty()));
        let shown = stage.app.text();
        let row = shown.lines().find(|line| line.contains("● Listening")).unwrap();
        assert!(row.contains("· · ▁"), "{row}");
        assert!(stage.app.wait_until(PATIENCE, || bars_in(&stage).chars().count() == places), "{width}");
        let shown = stage.app.text();
        let row = shown.lines().find(|line| line.contains("● Listening")).unwrap();
        assert!(!row.contains('·') && !row.contains("██") && !row.contains("▁▁"), "{row}");
    }
}

#[test]
fn a_closed_window_reads_no_sound() {
    let daemon = Daemon::ready();
    let is_left = sounding(&daemon, speak);
    let stage = beside(&daemon, (80, 24), echo);
    stage.hears(&daemon, "recording");
    assert!(stage.app.wait_until(PATIENCE, || !bars_in(&stage).is_empty()));
    stage.app.press("ctrl+l");
    assert!(ends(&stage, &is_left));
}

#[test]
fn a_hostile_socket_shows_no_level_and_stops_nothing() {
    let plays: [(&str, Play); 6] = [
        ("rave", rave),
        ("drip", drip),
        ("halt", halt),
        ("hang up", hang_up),
        ("lie", lie),
        ("flood", flood),
    ];
    for (name, play) in plays {
        let daemon = Daemon::ready();
        let is_left = sounding(&daemon, play);
        let stage = beside(&daemon, (80, 24), echo);
        stage.hears(&daemon, "recording");
        let ends_by_itself = name != "halt";
        assert!(!ends_by_itself || ends(&stage, &is_left), "{name}");
        stage.app.wait_until(Duration::from_millis(150), || false);
        assert_eq!(bars_in(&stage), "", "{name}");
        stage.must_show(&["● Listening  0:00"]);
        stage.hears(&daemon, "transcribing");
        stage.app.type_text("Buy milk");
        stage.dictation_ends(&daemon);
        assert_eq!(stage.ui.asked_text(), "Buy milk", "{name}");
        assert!(ends(&stage, &is_left), "{name}");
    }
}

#[test]
fn a_socket_that_is_not_there_is_a_plain_file_or_never_answers_changes_nothing() {
    for what in ["nothing", "a file", "nobody", "a full one"] {
        let daemon = Daemon::ready();
        let path = daemon.folder().join("audio.sock");
        let listener = (what != "nothing" && what != "a file").then(|| UnixListener::bind(&path).unwrap());
        if what == "a file" {
            std::fs::write(&path, [0; 64]).unwrap();
        }
        let listener = listener.filter(|_| what == "a full one");
        let callers: Vec<_> = listener.iter().flat_map(|listener| fill(listener, &path)).collect();
        let stage = beside(&daemon, (80, 24), echo);
        stage.hears(&daemon, "recording");
        stage.app.wait_until(Duration::from_millis(150), || false);
        assert_eq!(bars_in(&stage), "", "{what}");
        stage.hears(&daemon, "transcribing");
        drop(callers);
    }
}
