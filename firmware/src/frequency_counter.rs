use embassy_stm32::{
    Peri,
    gpio::Pull,
    interrupt::typelevel::Binding,
    time::Hertz,
    timer::{
        CaptureCompareInterruptHandler,
        Ch1,
        Ch2,
        GeneralInstance4Channel,
        TimerChannel,
        TimerPin,
        pwm_input::PwmInput,
    },
};
use embassy_time::Duration;

pub struct FrequencyCounter<'d, T>
where
    T: GeneralInstance4Channel,
{
    pwm_input: PwmInput<'d, T>,
    previous: Option<FrequencyMeasurement>,
}

impl<'d, T> FrequencyCounter<'d, T>
where
    T: GeneralInstance4Channel,
{
    pub fn new<C>(
        timer: Peri<'d, T>,
        pin: Peri<'d, impl TimerPin<T, C>>,
        irq: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        pull: Pull,
        timer_frequency: Hertz,
    ) -> Self
    where
        C: PwmInputChannel,
    {
        let mut pwm_input = C::new_pwm_input(timer, pin, irq, pull, timer_frequency);
        pwm_input.enable();

        Self {
            pwm_input,
            previous: None,
        }
    }

    pub async fn wait(&mut self) -> Option<FrequencyMeasurement> {
        loop {
            let measurement = self.read();
            if measurement.is_some() || self.previous != measurement {
                self.previous = measurement;
                return measurement;
            }

            self.pwm_input.wait_for_period().await;
        }
    }

    pub fn read(&self) -> Option<FrequencyMeasurement> {
        let period_ticks = self.pwm_input.get_period_ticks()?;
        let width_ticks = self.pwm_input.get_width_ticks()?;

        Some(FrequencyMeasurement {
            period_ticks,
            width_ticks,
        })
    }
}

#[derive(Clone, Copy, defmt::Format, PartialEq, Eq)]
pub struct FrequencyMeasurement {
    pub period_ticks: u32,
    pub width_ticks: u32,
}

impl FrequencyMeasurement {
    pub fn period(&self) -> Duration {
        Duration::from_micros(self.period_ticks.into())
    }

    pub fn width(&self) -> Duration {
        Duration::from_micros(self.width_ticks.into())
    }

    pub fn duty_cycle(&self) -> f32 {
        self.width_ticks as f32 / self.period_ticks as f32
    }

    pub fn frequency(&self, timer_frequency: Hertz) -> f32 {
        timer_frequency.0 as f32 / self.period_ticks as f32
    }
}

pub trait PwmInputChannel: TimerChannel + Sized {
    fn new_pwm_input<'d, T>(
        timer: Peri<'d, T>,
        pin: Peri<'d, impl TimerPin<T, Self>>,
        irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        pull: Pull,
        frequency: Hertz,
    ) -> PwmInput<'d, T>
    where
        T: GeneralInstance4Channel;
}

impl PwmInputChannel for Ch1 {
    fn new_pwm_input<'d, T>(
        timer: Peri<'d, T>,
        pin: Peri<'d, impl TimerPin<T, Self>>,
        irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        pull: Pull,
        frequency: Hertz,
    ) -> PwmInput<'d, T>
    where
        T: GeneralInstance4Channel,
    {
        PwmInput::new_ch1(timer, pin, irqs, pull, frequency)
    }
}

impl PwmInputChannel for Ch2 {
    fn new_pwm_input<'d, T>(
        timer: Peri<'d, T>,
        pin: Peri<'d, impl TimerPin<T, Self>>,
        irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        pull: Pull,
        frequency: Hertz,
    ) -> PwmInput<'d, T>
    where
        T: GeneralInstance4Channel,
    {
        PwmInput::new_ch2(timer, pin, irqs, pull, frequency)
    }
}
