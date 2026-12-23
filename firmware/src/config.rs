use defmt::Format;
use embassy_stm32::time::Hertz;

#[derive(Clone, Copy, Format)]
pub struct Config {
    pub left_mixer_frequency: Hertz,
    pub left_value_range: Interpolation,
    pub right_mixer_frequency: Hertz,
    pub right_value_range: Interpolation,
    pub handedness: Handedness,
}

#[derive(Clone, Copy, Format)]
pub enum Interpolation {
    Lerp { min: f32, max: f32 },
}

impl Interpolation {
    pub const fn lerp(min: f32, max: f32) -> Self {
        Self::Lerp { min, max }
    }

    pub fn interpolate(&self, value: u32) -> f32 {
        match self {
            Interpolation::Lerp { min, max } => {
                ((value as f32 - *min) / (*max - *min)).clamp(0.0, 1.0)
            }
        }
    }
}

#[derive(Clone, Copy, Format, PartialEq, Eq)]
pub enum Handedness {
    PitchLeft,
    VolumeLeft,
}

impl Handedness {
    pub fn pitch_and_volume<T>(&mut self, left: T, right: T) -> (T, T) {
        match self {
            Handedness::PitchLeft => (left, right),
            Handedness::VolumeLeft => (right, left),
        }
    }
}
