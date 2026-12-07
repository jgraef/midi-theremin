use defmt::Format;
use embassy_futures::select::{
    Either,
    select,
};
use embassy_stm32::{
    Peri,
    bind_interrupts,
    gpio::{
        OutputType,
        Pull,
    },
    peripherals::{
        PA1,
        PA5,
        PA6,
        PA7,
        PB0,
        PB1,
        PB8,
        PB9,
        TIM2,
        TIM3,
        TIM5,
        TIM10,
        TIM11,
    },
    time::Hertz,
    timer::{
        CaptureCompareInterruptHandler,
        simple_pwm::{
            PwmPin,
            SimplePwm,
            SimplePwmChannel,
        },
    },
};
use embassy_time::{
    Duration,
    Ticker,
};

use crate::{
    channel::{
        self,
        Command,
    },
    frequency_counter::FrequencyCounter,
    pwm_oscillator::PwmOscillator,
};

bind_interrupts!(
    struct Irqs {
        TIM2 => CaptureCompareInterruptHandler<TIM2>;
        TIM5 => CaptureCompareInterruptHandler<TIM5>;
    }
);

#[allow(non_snake_case)]
pub struct Peripherals {
    // volume reference oscillator
    pub TIM10: Peri<'static, TIM10>,
    pub PB8: Peri<'static, PB8>,

    // pitch reference oscillator
    pub TIM11: Peri<'static, TIM11>,
    pub PB9: Peri<'static, PB9>,

    // volume detector
    pub TIM5: Peri<'static, TIM5>,
    pub PA1: Peri<'static, PA1>,

    // volume detector
    pub TIM2: Peri<'static, TIM2>,
    pub PA5: Peri<'static, PA5>,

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

// todo: what's the optimal detector clock frequency?
const DETECTOR_FREQUENCY: Hertz = Hertz(4_000_000);
const DETECTOR_PULL: Pull = Pull::Down;
const CONTROL_FREQUENCY: Hertz = Hertz(1_000_000);
const INPUT_UPDATE_INTERVAL: Duration = Duration::from_millis(500);

pub struct Theremin {
    volume: Volume,
    pitch: Pitch,
}

impl Theremin {
    pub fn new(peripherals: Peripherals) -> Self {
        let volume_mixer = PwmOscillator::new(peripherals.TIM10, peripherals.PB8);
        let pitch_mixer = PwmOscillator::new(peripherals.TIM11, peripherals.PB9);

        let pitch_detect = FrequencyCounter::new(
            peripherals.TIM5,
            peripherals.PA1,
            Irqs,
            DETECTOR_PULL,
            DETECTOR_FREQUENCY,
        );
        let volume_detect = FrequencyCounter::new(
            peripherals.TIM2,
            peripherals.PA5,
            Irqs,
            DETECTOR_PULL,
            DETECTOR_FREQUENCY,
        );

        let control_pwm = SimplePwm::new(
            peripherals.TIM3,
            Some(PwmPin::new(peripherals.PA6, OutputType::PushPull)),
            Some(PwmPin::new(peripherals.PA7, OutputType::PushPull)),
            Some(PwmPin::new(peripherals.PB0, OutputType::PushPull)),
            Some(PwmPin::new(peripherals.PB1, OutputType::PushPull)),
            CONTROL_FREQUENCY,
            Default::default(),
        );
        let mut control_channels = control_pwm.split();
        control_channels.ch1.enable();
        control_channels.ch2.enable();
        control_channels.ch3.enable();
        control_channels.ch4.enable();

        Self {
            volume: Volume {
                null: ControlSignal {
                    channel: control_channels.ch1,
                },
                output: ControlSignal {
                    channel: control_channels.ch3,
                },
                mixer: volume_mixer,
                detect: volume_detect,
            },
            pitch: Pitch {
                null: ControlSignal {
                    channel: control_channels.ch2,
                },
                output: ControlSignal {
                    channel: control_channels.ch4,
                },
                mixer: pitch_mixer,
                detect: pitch_detect,
            },
        }
    }

    pub fn read_input(&mut self) -> PlayerInput {
        let volume = self.volume.detect.read();
        let pitch = self.pitch.detect.read();

        PlayerInput {
            volume: volume.map(|measurement| measurement.period_ticks),
            pitch: pitch.map(|measurement| measurement.period_ticks),
        }
    }
}

struct ControlSignal {
    channel: SimplePwmChannel<'static, TIM3>,
}

impl ControlSignal {
    #[inline]
    pub fn set(&mut self, num: u32, denom: u32) {
        self.channel.set_duty_cycle_fraction(num, denom);
    }
}

struct Volume {
    null: ControlSignal,
    output: ControlSignal,
    mixer: PwmOscillator<'static, TIM10, PB8>,
    detect: FrequencyCounter<'static, TIM2>,
}

struct Pitch {
    null: ControlSignal,
    output: ControlSignal,
    mixer: PwmOscillator<'static, TIM11, PB9>,
    detect: FrequencyCounter<'static, TIM5>,
}

#[derive(Clone, Copy, Format)]
pub struct PlayerInput {
    pub volume: Option<u32>,
    pub pitch: Option<u32>,
}

macro_rules! with_section {
    ($theremin:expr, $section:expr, |$var:ident| $body:tt) => {
        match $section {
            protocol::Oscillator::Volume => {
                let $var = &mut $theremin.volume;
                { $body }
            }
            protocol::Oscillator::Pitch => {
                let $var = &mut $theremin.pitch;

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
    input_ticker: Ticker,
    channel: channel::Receiver,
}

impl Reactor {
    pub fn new(theremin: Theremin, channel: channel::Receiver) -> Self {
        let input_ticker = Ticker::every(INPUT_UPDATE_INTERVAL);

        Self {
            theremin,
            input_ticker,
            channel,
        }
    }

    async fn run(mut self) {
        loop {
            match select(self.channel.receive_command(), self.input_ticker.next()).await {
                Either::First(command) => {
                    defmt::info!("received command: {:?}", command);
                    self.handle_command(command);
                }
                Either::Second(()) => {
                    let input = self.theremin.read_input();
                    if let Some(pitch_ticks) = input.pitch {
                        let pitch_frequency = Hertz(DETECTOR_FREQUENCY.0 / pitch_ticks);
                        defmt::debug!("player input: {} ({})", pitch_ticks, pitch_frequency);
                    }
                }
            }
        }
    }

    fn handle_command(&mut self, command: channel::Command) {
        match command {
            Command::Reset | Command::Vendor(protocol::Command::Reset) => {
                // todo
            }
            Command::Vendor(protocol::Command::Ping) => {
                // nop
            }
            Command::Vendor(protocol::Command::EnableReferenceOscillator {
                oscillator,
                enable,
            }) => {
                with_section!(self.theremin, oscillator, |oscillator| {
                    if enable {
                        oscillator.mixer.enable();
                    }
                    else {
                        oscillator.mixer.disable();
                    }
                });
            }
            Command::Vendor(protocol::Command::SetReferenceOscillatorFrequency {
                oscillator,
                frequency,
            }) => {
                with_section!(self.theremin, oscillator, |oscillator| {
                    oscillator.mixer.set_frequency(Hertz(frequency));
                });
            }
            Command::Vendor(protocol::Command::SetReferenceOscillatorDutyCycle {
                oscillator,
                duty_cycle,
            }) => {
                with_section!(self.theremin, oscillator, |oscillator| {
                    oscillator
                        .mixer
                        .set_duty_cycle(duty_cycle.num, duty_cycle.denom);
                });
            }
            Command::Vendor(protocol::Command::SetOscillatorNull {
                oscillator,
                frequency_offset,
            }) => {
                with_section!(self.theremin, oscillator, |oscillator| {
                    oscillator
                        .null
                        .set(frequency_offset.num, frequency_offset.denom);
                });
            }
            Command::Vendor(protocol::Command::SetOutput { oscillator, value }) => {
                with_section!(self.theremin, oscillator, |oscillator| {
                    oscillator.output.set(value.num, value.denom);
                });
            }
        }
    }
}

#[embassy_executor::task]
pub async fn run(peripherals: Peripherals, channel: channel::Receiver) {
    let theremin = Theremin::new(peripherals);
    let reactor = Reactor::new(theremin, channel);
    reactor.run().await;
}
