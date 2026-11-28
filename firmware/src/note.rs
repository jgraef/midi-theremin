#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Note(u8);

impl Note {
    const NAMES: [&str; 12] = [
        "C", "C#/Db", "D", "D#/Eb", "E", "F", "F#/Gb", "G", "G#/Ab", "A", "A#/Bb", "B",
    ];
    pub const C0: Self = Self(24);
    pub const A4: Self = Self(81);

    pub const COUNT: usize = 128;

    pub fn from_midi(midi: u8) -> Self {
        debug_assert_eq!(midi & 0x80, 0);
        Self(midi & 0x7f)
    }

    pub fn as_midi(&self) -> u8 {
        self.0
    }

    pub fn frequency(&self) -> f32 {
        440.0 * libm::powf(2.0f32, (self.0 as f32 - Self::A4.0 as f32) / 12.0)
    }

    pub fn from_frequency(frequency: f32) -> Self {
        Self(libm::roundf(
            (libm::log2f(frequency / 440.0) * 12.0 + Self::A4.0 as f32).clamp(0.0, 127.0),
        ) as u8)
    }

    fn octave_and_semitone(&self) -> (i8, u8) {
        let i = self.0 as i8 - Self::C0.0 as i8;
        let octave = i.div_euclid(12);
        let semitone = i.rem_euclid(12) as u8;
        (octave, semitone)
    }

    fn name_parts(&self) -> (&'static str, i8) {
        let (octave, semitone) = self.octave_and_semitone();
        let name = Self::NAMES[usize::from(semitone)];
        (name, octave)
    }

    pub fn all() -> AllNotes {
        AllNotes { i: 0 }
    }
}

impl defmt::Format for Note {
    fn format(&self, fmt: defmt::Formatter) {
        let (name, octave) = self.name_parts();
        defmt::write!(fmt, "Note({} {})", name, octave);
    }
}

#[derive(Clone, defmt::Format)]
pub struct AllNotes {
    i: u8,
}

impl Iterator for AllNotes {
    type Item = Note;

    fn next(&mut self) -> Option<Self::Item> {
        if self.i < 0x80 {
            let note = Note(self.i);
            self.i += 1;
            Some(note)
        }
        else {
            None
        }
    }
}
