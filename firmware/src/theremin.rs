use embassy_futures::select::{
    Either,
    select,
};
use embassy_stm32::{
    Peri,
    gpio::{
        OutputType,
        Pull,
    },
    peripherals::{
        PA1,
        PA8,
        TIM1,
        TIM2,
    },
    time::Hertz,
    timer::{
        Ch1,
        GeneralInstance4Channel,
        TimerPin,
        simple_pwm::{
            PwmPin,
            SimplePwm,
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
};

#[allow(non_snake_case)]
pub struct Peripherals {
    pub TIM2: Peri<'static, TIM2>,
    pub PA1: Peri<'static, PA1>,

    pub TIM1: Peri<'static, TIM1>,
    pub PA8: Peri<'static, PA8>,
}

const TIMER_FREQUENCY: Hertz = Hertz(1_000_000);
const DEFAULT_REFERENCE_FREQUENCY: Hertz = Hertz(335_000);
const DEFAULT_REFERENCE_DUTY_CYCLE: u8 = 40;

pub struct ReferenceOscillator<'d, T>
where
    T: GeneralInstance4Channel,
{
    pwm: SimplePwm<'d, T>,
}

impl<'d, T> ReferenceOscillator<'d, T>
where
    T: GeneralInstance4Channel,
{
    pub fn new<P>(timer: Peri<'d, T>, pin: Peri<'d, P>) -> Self
    where
        P: TimerPin<T, Ch1>,
    {
        let mut pwm = SimplePwm::new(
            timer,
            Some(PwmPin::new(pin, OutputType::PushPull)),
            None,
            None,
            None,
            DEFAULT_REFERENCE_FREQUENCY,
            Default::default(),
        );

        pwm.ch1()
            .set_duty_cycle_percent(DEFAULT_REFERENCE_DUTY_CYCLE);

        Self { pwm }
    }

    pub fn disable(&mut self) {
        self.pwm.ch1().disable();
    }

    pub fn configure(&mut self, frequency: Option<Hertz>, duty_cycle: Option<u8>) {
        defmt::info!(
            "configure reference oscillator: frequency={}, duty_cycle={}",
            frequency,
            duty_cycle
        );

        if let Some(frequency) = frequency {
            self.pwm.set_frequency(frequency);
        }

        let actual_frequency = self.pwm.get_frequency();
        defmt::debug!("actual frequency: {}", actual_frequency);

        if let Some(duty_cycle) = duty_cycle {
            self.pwm.ch1().set_duty_cycle_percent(duty_cycle);
        }

        self.pwm.ch1().enable();
    }
}

#[embassy_executor::task]
pub async fn run(peripherals: Peripherals, channel: channel::Receiver) {
    let mut reference_oscillator = ReferenceOscillator::new(peripherals.TIM1, peripherals.PA8);
    let frequency_counter = FrequencyCounter::new(
        peripherals.TIM2,
        peripherals.PA1,
        Pull::Down,
        TIMER_FREQUENCY,
    );

    // configure reference oscillator with defaults
    reference_oscillator.configure(
        Some(DEFAULT_REFERENCE_FREQUENCY),
        Some(DEFAULT_REFERENCE_DUTY_CYCLE),
    );

    let mut log_ticker = Ticker::every(Duration::from_secs(1));

    loop {
        match select(log_ticker.next(), channel.receive_command()).await {
            Either::First(()) => {
                let measurement = frequency_counter.read();
                if measurement.is_valid() {
                    defmt::info!(
                        "f={=f32}, d={=f32}",
                        measurement.frequency(TIMER_FREQUENCY),
                        measurement.duty_cycle()
                    );
                }
            }
            Either::Second(command) => {
                defmt::info!("received command: {:?}", command);

                match command {
                    Command::Reset => {
                        reference_oscillator.disable();
                    }
                    Command::ConfigureReferenceOscillator {
                        frequency,
                        duty_cycle,
                    } => {
                        reference_oscillator.configure(frequency, duty_cycle);
                    }
                    Command::DisableReferenceOscillator => {
                        reference_oscillator.disable();
                    }
                }
            }
        }
    }
}
