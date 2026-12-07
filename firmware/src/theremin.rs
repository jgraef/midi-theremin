use embassy_futures::select::{
    Either,
    select,
};
use embassy_stm32::{
    Peri,
    gpio::OutputType,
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
    timer::simple_pwm::{
        PwmPin,
        SimplePwm,
        SimplePwmChannel,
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
    frequency_counter::{
        DETECTOR_FREQUENCY,
        Detector,
    },
    pwm_oscillator::PwmOscillator,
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

// todo: what's the optimal detector clock frequency?

const CONTROL_FREQUENCY: Hertz = Hertz(1_000_000);
const INPUT_UPDATE_INTERVAL: Duration = Duration::from_millis(200);

pub struct Theremin {
    volume_controls: VolumeControls,
    pitch_controls: PitchControls,
    detect: Detector,
}

impl Theremin {
    pub fn new(peripherals: Peripherals, detect: Detector) -> Self {
        let volume_mixer = PwmOscillator::new(peripherals.TIM10, peripherals.PB8);
        let pitch_mixer = PwmOscillator::new(peripherals.TIM11, peripherals.PB9);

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
            volume_controls: VolumeControls {
                null: ControlSignal {
                    channel: control_channels.ch1,
                },
                output: ControlSignal {
                    channel: control_channels.ch3,
                },
                mixer: volume_mixer,
            },
            pitch_controls: PitchControls {
                null: ControlSignal {
                    channel: control_channels.ch2,
                },
                output: ControlSignal {
                    channel: control_channels.ch4,
                },
                mixer: pitch_mixer,
            },
            detect,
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

struct VolumeControls {
    null: ControlSignal,
    output: ControlSignal,
    mixer: PwmOscillator<'static, TIM10, PB8>,
}

struct PitchControls {
    null: ControlSignal,
    output: ControlSignal,
    mixer: PwmOscillator<'static, TIM11, PB9>,
}

macro_rules! with_section {
    ($theremin:expr, $section:expr, |$var:ident| $body:tt) => {
        match $section {
            protocol::Oscillator::Volume => {
                let $var = &mut $theremin.volume_controls;
                { $body }
            }
            protocol::Oscillator::Pitch => {
                let $var = &mut $theremin.pitch_controls;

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
                    let measurement = self.theremin.detect.read();

                    if let Some(period_ticks) = measurement.pitch {
                        let pitch_frequency = Hertz(DETECTOR_FREQUENCY.0 / period_ticks);
                        defmt::debug!("player input: {} ({})", period_ticks, pitch_frequency);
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
pub async fn run(peripherals: Peripherals, detect: Detector, channel: channel::Receiver) {
    let theremin = Theremin::new(peripherals, detect);
    let reactor = Reactor::new(theremin, channel);
    reactor.run().await;
}
