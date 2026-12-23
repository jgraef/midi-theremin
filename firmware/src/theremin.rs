use defmt::Format;
use embassy_futures::select::{
    Either,
    select,
};
use embassy_stm32::{
    Peri,
    peripherals::{
        PA6,
        PA7,
        PB0,
        PB1,
        PB8,
        PB9,
        TIM3,
        TIM10,
        TIM11,
    },
    time::Hertz,
};
use embassy_time::{
    Duration,
    Ticker,
};
use heapless::Vec;
use midly::{
    MidiMessage,
    PitchBend,
    live::{
        LiveEvent,
        SystemCommon,
        SystemRealtime,
    },
    num::{
        u4,
        u7,
        u14,
    },
};

use crate::{
    config::Config,
    frequency_counter::{
        Detection,
        Detector,
    },
    pwm_oscillator::PwmOscillator,
    usb::{
        DeviceMessage,
        HostMessage,
        UsbProxy,
    },
};

#[allow(non_snake_case)]
pub struct Peripherals {
    // volume reference oscillator
    pub TIM10: Peri<'static, TIM10>,
    pub PB8: Peri<'static, PB8>,

    // pitch reference oscillator
    pub TIM11: Peri<'static, TIM11>,
    pub PB9: Peri<'static, PB9>,

    /// Timer for control signal PWM
    pub TIM3: Peri<'static, TIM3>,

    /// VOLUME_NULL
    pub PA6: Peri<'static, PA6>,

    /// PITCH_NULL
    pub PA7: Peri<'static, PA7>,

    /// VOLUME_OUT
    pub PB0: Peri<'static, PB0>,

    /// PITCH_OUT
    pub PB1: Peri<'static, PB1>,
}

const INPUT_UPDATE_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Format, PartialEq, Eq)]
pub enum MidiControllerInput {
    VolumeNull,
    VolumeRange,
    PitchNull,
    PitchRange,
}

impl MidiControllerInput {
    pub const CHANNEL: u4 = u4::from_int_lossy(0);

    pub const fn cc(&self) -> u7 {
        match self {
            MidiControllerInput::VolumeNull => u7::from_int_lossy(16),
            MidiControllerInput::VolumeRange => u7::from_int_lossy(17),
            MidiControllerInput::PitchNull => u7::from_int_lossy(18),
            MidiControllerInput::PitchRange => u7::from_int_lossy(19),
        }
    }

    pub fn from_cc(cc: u7) -> Option<Self> {
        match u8::from(cc) {
            16 => Some(Self::VolumeNull),
            17 => Some(Self::VolumeRange),
            18 => Some(Self::PitchNull),
            19 => Some(Self::PitchRange),
            _ => None,
        }
    }
}

pub const MIDI_CONTROLLER_INPUT_LEFT: u7 = u7::from_int_lossy(16);
pub const MIDI_CONTROLLER_INPUT_RIGHT: u7 = u7::from_int_lossy(17);

pub struct Theremin {
    left_mixer: PwmOscillator<'static, TIM10, PB8>,
    right_mixer: PwmOscillator<'static, TIM11, PB9>,
    detect: Detector,
    config: Config,
    current_note: Option<Note>,
    current_controller: Option<[u7; 2]>,
}

impl Theremin {
    pub fn new(peripherals: Peripherals, detect: Detector, config: Config) -> Self {
        let mut left_mixer = PwmOscillator::new(peripherals.TIM10, peripherals.PB8);
        let actual_frequency = left_mixer.set_frequency(config.left_mixer_frequency);
        defmt::debug!("left mixer actual frequency: {}", actual_frequency);
        left_mixer.set_duty_cycle(1, 2);

        let mut right_mixer = PwmOscillator::new(peripherals.TIM11, peripherals.PB9);
        let actual_frequency = right_mixer.set_frequency(config.right_mixer_frequency);
        defmt::debug!("right mixer actual frequency: {}", actual_frequency);
        right_mixer.set_duty_cycle(1, 2);

        Self {
            left_mixer,
            right_mixer,
            detect,
            config,
            current_note: None,
            current_controller: None,
        }
    }

    pub fn reset(&mut self) {
        self.current_note = None;
    }

    pub fn on_detection(&mut self, detection: Detection, output: &mut Vec<MidiMessage, 5>) {
        let mut push = |message| {
            if let Err(_) = output.push(message) {
                defmt::panic!("message buffer full");
            }
        };

        let note = if let (Some(left_ticks), Some(right_ticks)) = (detection.left, detection.right)
        {
            let left_value = self.config.left_value_range.interpolate(left_ticks);
            let right_value = self.config.right_value_range.interpolate(right_ticks);

            {
                let left_value = u7_from_normalized(left_value);
                let right_value = u7_from_normalized(right_value);

                if let Some(current_controller) = &mut self.current_controller {
                    if current_controller[0] != left_value {
                        push(MidiMessage::Controller {
                            controller: MIDI_CONTROLLER_INPUT_LEFT,
                            value: left_value,
                        });
                        current_controller[0] = left_value;
                    }

                    if current_controller[1] != right_value {
                        push(MidiMessage::Controller {
                            controller: MIDI_CONTROLLER_INPUT_RIGHT,
                            value: right_value,
                        });
                        current_controller[1] = right_value;
                    }
                }
                else {
                    push(MidiMessage::Controller {
                        controller: MIDI_CONTROLLER_INPUT_LEFT,
                        value: left_value,
                    });
                    push(MidiMessage::Controller {
                        controller: MIDI_CONTROLLER_INPUT_RIGHT,
                        value: right_value,
                    });
                    self.current_controller = Some([left_value, right_value]);
                }
            }

            {
                let (pitch_value, volume_value) = self
                    .config
                    .handedness
                    .pitch_and_volume(left_value, right_value);

                let KeyAndPitchBend { key, pitch_bend } =
                    KeyAndPitchBend::from_normalized(pitch_value);
                let vel = u7_from_normalized(1.0 - volume_value);

                let note = Note {
                    key,
                    vel,
                    pitch_bend,
                };

                defmt::debug!(
                    "player input: left={}, right={}, note={}",
                    left_ticks,
                    right_ticks,
                    note,
                );

                if key == 0 || vel == 0 {
                    None
                }
                else {
                    Some(note)
                }
            }
        }
        else {
            None
        };

        match (note, self.current_note) {
            (Some(note), Some(current_note)) => {
                if current_note.key != note.key {
                    // stop current note
                    push(MidiMessage::NoteOff {
                        key: current_note.key,
                        vel: current_note.vel,
                    });

                    // start new note
                    push(MidiMessage::NoteOn {
                        key: note.key,
                        vel: note.vel,
                    });

                    self.current_note = Some(note);
                }
                else if current_note.vel != note.vel {
                    // change vel of playing note
                    push(MidiMessage::Aftertouch {
                        key: note.key,
                        vel: note.vel,
                    });

                    self.current_note = Some(note);
                }

                if current_note.pitch_bend != note.pitch_bend {
                    // set pitch bend
                    push(MidiMessage::PitchBend {
                        bend: note.pitch_bend,
                    });
                }
            }
            (Some(note), None) => {
                // start playing a new note
                push(MidiMessage::NoteOn {
                    key: note.key,
                    vel: note.vel,
                });

                // set pitch bend
                push(MidiMessage::PitchBend {
                    bend: note.pitch_bend,
                });

                self.current_note = Some(note);
            }
            (None, Some(current_note)) => {
                // stop current note
                push(MidiMessage::NoteOff {
                    key: current_note.key,
                    vel: current_note.vel,
                });

                self.current_note = None;
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
struct Note {
    key: u7,
    vel: u7,
    pitch_bend: PitchBend,
}

impl Format for Note {
    fn format(&self, fmt: defmt::Formatter) {
        defmt::write!(
            fmt,
            "Note {{ key: {=u8}, vel={=u8}, pitch_bend={=u16} }}",
            self.key.into(),
            self.vel.into(),
            self.pitch_bend.0.into(),
        )
    }
}

macro_rules! with_mixer {
    ($theremin:expr, $section:expr, |$var:ident| $body:tt) => {
        match $section {
            protocol::Oscillator::Left => {
                let $var = &mut $theremin.left_mixer;
                { $body }
            }
            protocol::Oscillator::Right => {
                let $var = &mut $theremin.right_mixer;

                #[allow(unused_braces)]
                {
                    $body
                }
            }
        }
    };
}

struct Reactor {
    theremin: Theremin,
    usb: UsbProxy,
    channel: u4,
    enable_midi: bool,
    input_ticker: Ticker,
}

impl Reactor {
    pub fn new(theremin: Theremin, usb: UsbProxy) -> Self {
        Self {
            theremin,
            usb,
            channel: 0.into(),
            enable_midi: false,
            input_ticker: Ticker::every(INPUT_UPDATE_INTERVAL),
        }
    }

    fn reset(&mut self) {
        self.enable_midi = false;
        self.theremin.reset();
    }

    async fn run(mut self) {
        loop {
            match select(self.usb.receive(), self.input_ticker.next()).await {
                Either::First(message) => {
                    defmt::debug!("received command: {:?}", message);
                    self.handle_command(message);
                }
                Either::Second(()) => {
                    let detection = self.theremin.detect.read();

                    let mut messages = Vec::new();
                    self.theremin.on_detection(detection, &mut messages);

                    for message in messages {
                        /*defmt::debug!(
                            "MIDI message: {:?} (enable_midi={=bool})",
                            Debug2Format(&message),
                            self.enable_midi
                        );*/

                        if self.enable_midi {
                            self.usb
                                .send(DeviceMessage::Midi {
                                    event: LiveEvent::Midi {
                                        channel: self.channel,
                                        message,
                                    },
                                })
                                .await;
                        }
                    }
                }
            }
        }
    }

    fn handle_command(&mut self, command: HostMessage) {
        match command {
            HostMessage::Reset
            | HostMessage::Vendor(protocol::Command::Reset)
            | HostMessage::Midi {
                event: LiveEvent::Realtime(SystemRealtime::Reset),
            } => {
                self.reset();
            }
            HostMessage::EnableMidi { enable } => {
                self.enable_midi = enable;
            }
            HostMessage::Vendor(protocol::Command::Tune)
            | HostMessage::Midi {
                event: LiveEvent::Common(SystemCommon::TuneRequest),
            } => {
                // todo
            }
            HostMessage::Vendor(protocol::Command::Ping) => {
                // nop
            }
            HostMessage::Vendor(protocol::Command::EnableReferenceOscillator {
                oscillator,
                enable,
            }) => {
                with_mixer!(self.theremin, oscillator, |oscillator| {
                    if enable {
                        oscillator.enable();
                    }
                    else {
                        oscillator.disable();
                    }
                });
            }
            HostMessage::Vendor(protocol::Command::SetReferenceOscillatorFrequency {
                oscillator,
                frequency,
            }) => {
                with_mixer!(self.theremin, oscillator, |oscillator| {
                    let actual_frequency = oscillator.set_frequency(Hertz(frequency));
                    defmt::debug!("actual frequency = {}", actual_frequency);
                });
            }
            HostMessage::Vendor(protocol::Command::SetReferenceOscillatorDutyCycle {
                oscillator,
                duty_cycle,
            }) => {
                with_mixer!(self.theremin, oscillator, |oscillator| {
                    oscillator.set_duty_cycle(duty_cycle.num, duty_cycle.denom);
                });
            }
            HostMessage::Midi {
                event:
                    LiveEvent::Midi {
                        channel,
                        message: MidiMessage::Controller { controller, value },
                    },
            } => {
                if channel == MidiControllerInput::CHANNEL
                    && let Some(controller) = MidiControllerInput::from_cc(controller)
                {
                    self.handle_controller(controller, value);
                }
            }
            _ => {}
        }
    }

    fn handle_controller(&mut self, controller: MidiControllerInput, value: u7) {
        defmt::debug!("controller: {:?}, value={=u8}", controller, value.into());
    }
}

#[embassy_executor::task]
pub async fn run(peripherals: Peripherals, detect: Detector, calibration: Config, usb: UsbProxy) {
    let theremin = Theremin::new(peripherals, detect, calibration);
    let reactor = Reactor::new(theremin, usb);
    reactor.run().await;
}

#[derive(Clone, Copy)]
pub struct KeyAndPitchBend {
    pub key: u7,
    pub pitch_bend: PitchBend,
}

impl KeyAndPitchBend {
    fn from_normalized(x: f32) -> Self {
        let x = x * 127.0;

        let key = libm::roundf(x);
        let pitch_bend = ((x - key) * 16384.0 + 8192.0).clamp(0.0, 16384.0);

        let key = u7::from_int_lossy(key as u8);
        let pitch_bend = PitchBend(u14::from_int_lossy(pitch_bend as u16));

        Self { key, pitch_bend }
    }
}

#[inline]
fn u7_from_normalized(x: f32) -> u7 {
    u7::from_int_lossy((x * 127.0) as u8)
}
