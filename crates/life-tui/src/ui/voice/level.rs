use super::super::Ui;
use super::line::SpokenLine;
use super::{News, Wake};
use crate::ask::Press;
use crate::key_row::{How, Piece, told};
use crate::voxtype::Phase;
use crate::voxtype::level::{Ear, HEIGHTS};

const MOST_LEVELS: usize = 16;
const COLUMNS_OF_A_LEVEL: i32 = 2;
const NOT_MEASURED_YET: &str = "· ";
const COLUMNS_BEFORE_THE_LEVELS: i32 = 21;
const BARS: [char; HEIGHTS as usize] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

impl Ui {
    pub(super) fn open_or_close_the_ear_for_the_level(&self) {
        let voice = &self.0.voice;
        let is_heard = voice.phase.get() == Phase::Listening
            && self.line_for_words() == Some(SpokenLine::Window)
            && !self.0.is_away.get()
            && voice.thrown_away.get().is_none();
        let Some(voxtype) = voice.voxtype.as_ref().filter(|_| is_heard) else {
            self.forget_the_level();
            return;
        };
        if voice.ear.borrow().is_none() {
            let (proxy, tell) = (self.0.app.proxy(), voice.tell.clone());
            let ear = Ear::at(&voxtype.socket_of_the_sound(), move |level| {
                tell.send(News::Level(level)).is_ok() && proxy.send(Wake).is_ok()
            });
            voice.ear.replace(Some(ear));
        }
    }

    pub(in crate::ui) fn forget_the_level(&self) {
        self.0.voice.ear.take();
        self.0.voice.levels.take();
    }

    pub(super) fn hear_the_level(&self, level: Option<u8>) {
        let voice = &self.0.voice;
        if voice.ear.borrow().is_none() {
            return;
        }
        {
            let mut levels = voice.levels.borrow_mut();
            match level {
                Some(level) => levels.push_back(level),
                None => levels.clear(),
            }
            if levels.len() > MOST_LEVELS {
                levels.pop_front();
            }
        }
        self.show_the_sign_of_the_voice();
    }

    pub(super) fn level_in_bars(&self) -> Vec<Piece<Press>> {
        let levels = self.0.voice.levels.borrow();
        if levels.is_empty() {
            return Vec::new();
        }
        let room = (self.0.talk.window.width() - COLUMNS_BEFORE_THE_LEVELS).max(0) / COLUMNS_OF_A_LEVEL;
        let places = MOST_LEVELS.min(room as usize);
        let shown = levels.iter().skip(levels.len().saturating_sub(places));
        let track = told(NOT_MEASURED_YET.repeat(places.saturating_sub(levels.len())), How::Quiet);
        let bars = shown.filter_map(|level| {
            let how = if *level == 0 { How::Quiet } else { How::Key };
            BARS.get(usize::from(*level)).map(|bar| told(format!("{bar} "), how))
        });
        std::iter::once(track).chain(bars).collect()
    }
}
