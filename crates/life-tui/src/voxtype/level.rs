use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, socket_with};
use std::io::{ErrorKind, Read};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const HEIGHTS: u8 = 8;
const LISTENER: &str = "hear-the-level";
const BYTES_OF_A_FRAME: usize = 16;
const LONGEST_READ: Duration = Duration::from_millis(100);
const BETWEEN_LEVELS: Duration = Duration::from_millis(100);
const SILENT_SOCKET: Duration = Duration::from_millis(400);
const MOST_AT_ONCE: u64 = 400;
const MOST_IN_A_SECOND: u64 = 200;
const LONGEST_GAP: u32 = 100;
const LOUDEST_SAMPLE: f32 = 8.0;
const SILENCE: f32 = 1e-6;
const DECIBELS_OF_SILENCE: f32 = -120.0;
const SLACK_IN_DECIBELS: f32 = 0.5;
const QUIETEST_SHOWN: f32 = -54.0;
const LOUDEST_SHOWN: f32 = -6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    number: u32,
    peak: f32,
}

impl Frame {
    fn read(bytes: &[u8; BYTES_OF_A_FRAME]) -> Option<Self> {
        let word = |at: usize| [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        let [lowest, highest, peak] = [4, 8, 12].map(|at| f32::from_ne_bytes(word(at)));
        let is_possible = [lowest, highest].iter().all(|sample| sample.abs() <= LOUDEST_SAMPLE);
        if !is_possible || lowest > highest {
            return None;
        }
        let farthest = lowest.abs().max(highest.abs());
        let counted = if farthest <= SILENCE { DECIBELS_OF_SILENCE } else { 20.0 * farthest.log10() };
        let agrees = (counted - peak).abs() <= SLACK_IN_DECIBELS;
        agrees.then(|| Self { number: u32::from_ne_bytes(word(0)), peak })
    }

    fn follows(self, before: Option<u32>) -> bool {
        let gap = before.map_or(1, |before| self.number.wrapping_sub(before));
        self.number == 0 || (1..=LONGEST_GAP).contains(&gap)
    }
}

fn height_of(peak: f32) -> u8 {
    let share = (peak - QUIETEST_SHOWN) / (LOUDEST_SHOWN - QUIETEST_SHOWN);
    (share.clamp(0.0, 1.0) * f32::from(HEIGHTS - 1)).round() as u8
}

pub struct Ear(Arc<AtomicBool>);

impl Drop for Ear {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Ear {
    pub fn at(socket: &Path, tell: impl Fn(Option<u8>) -> bool + Send + 'static) -> Self {
        let is_closed = Arc::new(AtomicBool::new(false));
        let (socket, closed) = (socket.to_owned(), is_closed.clone());
        let _ = thread::Builder::new().name(LISTENER.to_owned()).spawn(move || {
            if let Ok(stream) = reach(&socket) {
                hear(stream, &closed, &tell);
                let _ = closed.load(Ordering::Relaxed) || tell(None);
            }
        });
        Self(is_closed)
    }
}

fn reach(socket: &Path) -> Result<UnixStream, Errno> {
    let flags = SocketFlags::NONBLOCK | SocketFlags::CLOEXEC;
    let end = socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    connect(&end, &SocketAddrUnix::new(socket)?)?;
    let stream = UnixStream::from(end);
    let is_set = stream.set_nonblocking(false).and_then(|()| stream.set_read_timeout(Some(LONGEST_READ)));
    is_set.map(|()| stream).map_err(|_| Errno::IO)
}

fn hear(mut stream: UnixStream, is_closed: &AtomicBool, tell: &impl Fn(Option<u8>) -> bool) {
    let began = Instant::now();
    let (mut frame, mut filled) = ([0; BYTES_OF_A_FRAME], 0);
    let (mut before, mut count) = (None, 0);
    let (mut loudest, mut told_at, mut is_told) = (DECIBELS_OF_SILENCE, began, false);
    while !is_closed.load(Ordering::Relaxed) {
        let mut bytes = [0; BYTES_OF_A_FRAME * 32];
        let read = match stream.read(&mut bytes) {
            Ok(0) => return,
            Ok(read) => read,
            Err(error) => match error.kind() {
                ErrorKind::Interrupted => continue,
                ErrorKind::WouldBlock | ErrorKind::TimedOut => {
                    if is_told && told_at.elapsed() > SILENT_SOCKET {
                        is_told = false;
                        if !tell(None) {
                            return;
                        }
                    }
                    continue;
                }
                _ => return,
            },
        };
        for byte in &bytes[..read] {
            frame[filled] = *byte;
            filled += 1;
            if filled < BYTES_OF_A_FRAME {
                continue;
            }
            filled = 0;
            count += 1;
            let Some(heard) = Frame::read(&frame).filter(|heard| heard.follows(before)) else { return };
            before = Some(heard.number);
            loudest = heard.peak.max(loudest);
        }
        if count > MOST_AT_ONCE + began.elapsed().as_secs() * MOST_IN_A_SECOND {
            return;
        }
        if before.is_some() && told_at.elapsed() >= BETWEEN_LEVELS {
            if !tell(Some(height_of(loudest))) {
                return;
            }
            (loudest, told_at, is_told) = (DECIBELS_OF_SILENCE, Instant::now(), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(number: u32, rest: [f32; 3]) -> [u8; BYTES_OF_A_FRAME] {
        let words =
            [number.to_ne_bytes(), rest[0].to_ne_bytes(), rest[1].to_ne_bytes(), rest[2].to_ne_bytes()];
        words.concat().try_into().unwrap()
    }

    #[test]
    fn a_frame_is_believed_only_when_its_numbers_agree_with_each_other() {
        assert!(Frame::read(&bytes(7, [-0.5, 0.25, -6.0206])).is_some());
        assert!(Frame::read(&bytes(7, [0.0, 0.0, -120.0])).is_some());
        for wrong in [
            [-0.5, 0.25, -30.0],
            [0.5, -0.5, -6.0206],
            [f32::NAN, 0.5, -6.0206],
            [-0.5, f32::INFINITY, -6.0206],
            [-0.5, 0.5, f32::NAN],
            [-900.0, 900.0, 59.08],
        ] {
            assert_eq!(Frame::read(&bytes(7, wrong)), None, "{wrong:?}");
        }
    }

    #[test]
    fn frames_follow_each_other_and_a_new_recording_begins_at_zero() {
        let follows = |number, before| Frame { number, peak: 0.0 }.follows(before);
        assert!(
            follows(900, None) && follows(6, Some(5)) && follows(0, Some(700)) && follows(0, Some(u32::MAX))
        );
        assert!(!follows(5, Some(5)) && !follows(4, Some(5)) && !follows(5000, Some(5)));
    }

    #[test]
    fn a_louder_voice_stands_higher() {
        assert_eq!([-120.0, -54.0, -30.0, -6.0, 0.0].map(height_of), [0, 0, 4, 7, 7]);
    }
}
