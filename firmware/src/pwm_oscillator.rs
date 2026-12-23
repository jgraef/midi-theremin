use core::marker::PhantomData;

use embassy_stm32::{
    Peri,
    gpio::OutputType,
    time::Hertz,
    timer::{
        Ch1,
        Ch2,
        Ch3,
        Ch4,
        GeneralInstance4Channel,
        TimerChannel,
        TimerPin,
        low_level::CountingMode,
        simple_pwm::{
            PwmPin,
            SimplePwm,
            SimplePwmChannel,
        },
    },
};

pub struct PwmOscillator<'d, T, P>
where
    T: GeneralInstance4Channel,
{
    pwm: SimplePwm<'d, T>,
    clock_frequency: Hertz,
    _phantom: PhantomData<P>,
}

impl<'d, T, P> PwmOscillator<'d, T, P>
where
    T: GeneralInstance4Channel,
    P: OscillatorPin<T>,
{
    pub fn new(timer: Peri<'d, T>, pin: Peri<'d, P>) -> Self
    where
        P: OscillatorPin<T>,
    {
        let channels = P::make_channels(pin, OutputType::PushPull);
        let mut pwm = SimplePwm::new(
            timer,
            channels.0,
            channels.1,
            channels.2,
            channels.3,
            Hertz(100_000),
            CountingMode::EdgeAlignedUp,
        );

        // todo: unfortunately the clock frequency of the timer is private. we
        // know its 84kHz, but if we want to make this work with other clock
        // configurations, we need to either make a PR to expose this in
        // `SimplePwm`, or implement our oscillator with the lowlevel API.
        let clock_frequency = Hertz(84_000_000);

        defmt::debug!("oscillator max duty cycle: {=u32}", pwm.max_duty_cycle());

        {
            let mut channel = P::channel(&mut pwm);
            channel.set_duty_cycle_fully_off();
            channel.enable();
        }

        Self {
            pwm,
            clock_frequency,
            _phantom: PhantomData,
        }
    }

    pub fn clock_frequency(&self) -> Hertz {
        self.clock_frequency
    }

    fn channel(&mut self) -> SimplePwmChannel<'_, T> {
        P::channel(&mut self.pwm)
    }

    pub fn enable(&mut self) {
        self.channel().set_duty_cycle_fraction(1, 2);
    }

    pub fn disable(&mut self) {
        self.channel().set_duty_cycle_fully_off();
    }

    pub fn set_frequency(&mut self, frequency: Hertz) -> Hertz {
        self.pwm.set_frequency(frequency);
        self.pwm.get_frequency()
    }

    pub fn set_duty_cycle(&mut self, num: u32, denom: u32) {
        self.pwm.ch1().set_duty_cycle_fraction(num, denom);
    }
}

pub trait OscillatorPin<T>: TimerPin<T, Self::Channel>
where
    T: GeneralInstance4Channel,
{
    type Channel: TimerChannel;

    fn make_channels<'d>(
        pin: Peri<'d, Self>,
        output_type: OutputType,
    ) -> (
        Option<PwmPin<'d, T, Ch1>>,
        Option<PwmPin<'d, T, Ch2>>,
        Option<PwmPin<'d, T, Ch3>>,
        Option<PwmPin<'d, T, Ch4>>,
    );

    fn channel<'a, 'd>(pwm: &'a mut SimplePwm<'d, T>) -> SimplePwmChannel<'a, T>;
}

macro_rules! impl_oscillator_pin {
    {$(impl OscillatorPin<$timer:ident, $channel:ident> for $pin:ident;)*} => {
        $(
            impl OscillatorPin<embassy_stm32::peripherals::$timer> for embassy_stm32::peripherals::$pin
            {
                type Channel = $channel;

                #[inline]
                fn make_channels<'d>(
                    pin: Peri<'d, Self>,
                    output_type: OutputType,
                ) -> (
                    Option<PwmPin<'d, embassy_stm32::peripherals::$timer, Ch1>>,
                    Option<PwmPin<'d, embassy_stm32::peripherals::$timer, Ch2>>,
                    Option<PwmPin<'d, embassy_stm32::peripherals::$timer, Ch3>>,
                    Option<PwmPin<'d, embassy_stm32::peripherals::$timer, Ch4>>,
                ) {
                    let pin = PwmPin::new(pin, output_type);
                    impl_oscillator_pin!(@make_tuple(pin, $channel))
                }

                #[inline]
                fn channel<'a, 'd>(pwm: &'a mut SimplePwm<'d, embassy_stm32::peripherals::$timer>) -> SimplePwmChannel<'a, embassy_stm32::peripherals::$timer> {
                    impl_oscillator_pin!(@get_channel(pwm, $channel))
                }
            }
        )*
    };
    (@make_tuple($pin:expr, Ch1)) => {
        (Some($pin), None, None, None)
    };
    (@make_tuple($pin:expr, Ch2)) => {
        (None, Some($pin), None, None)
    };
    (@make_tuple($pin:expr, Ch3)) => {
        (None, None, Some($pin), None)
    };
    (@make_tuple($pin:expr, Ch4)) => {
        (None, None, None, Some($pin))
    };
    (@get_channel($pwm:expr, Ch1)) => {
        $pwm.ch1()
    };
    (@get_channel($pwm:expr, Ch2)) => {
        $pwm.ch2()
    };
    (@get_channel($pwm:expr, Ch3)) => {
        $pwm.ch3()
    };
    (@get_channel($pwm:expr, Ch4)) => {
        $pwm.ch4()
    };
}

impl_oscillator_pin! {
    impl OscillatorPin<TIM1, Ch1> for PA8;
    impl OscillatorPin<TIM1, Ch2> for PA9;
    impl OscillatorPin<TIM1, Ch3> for PA10;
    impl OscillatorPin<TIM1, Ch4> for PA11;
    impl OscillatorPin<TIM2, Ch1> for PA0;
    impl OscillatorPin<TIM2, Ch1> for PA5;
    impl OscillatorPin<TIM2, Ch1> for PA15;
    impl OscillatorPin<TIM2, Ch2> for PA1;
    impl OscillatorPin<TIM2, Ch2> for PB3;
    impl OscillatorPin<TIM2, Ch3> for PA2;
    impl OscillatorPin<TIM2, Ch3> for PB10;
    impl OscillatorPin<TIM2, Ch4> for PA3;
    impl OscillatorPin<TIM3, Ch1> for PA6;
    impl OscillatorPin<TIM3, Ch1> for PB4;
    impl OscillatorPin<TIM3, Ch2> for PA7;
    impl OscillatorPin<TIM3, Ch2> for PB5;
    impl OscillatorPin<TIM3, Ch3> for PB0;
    impl OscillatorPin<TIM3, Ch4> for PB1;
    impl OscillatorPin<TIM4, Ch1> for PB6;
    impl OscillatorPin<TIM4, Ch2> for PB7;
    impl OscillatorPin<TIM4, Ch3> for PB8;
    impl OscillatorPin<TIM4, Ch4> for PB9;
    impl OscillatorPin<TIM5, Ch1> for PA0;
    impl OscillatorPin<TIM5, Ch2> for PA1;
    impl OscillatorPin<TIM5, Ch3> for PA2;
    impl OscillatorPin<TIM5, Ch4> for PA3;
    impl OscillatorPin<TIM9, Ch1> for PA2;
    impl OscillatorPin<TIM9, Ch2> for PA3;
    impl OscillatorPin<TIM10, Ch1> for PB8;
    impl OscillatorPin<TIM11, Ch1> for PB9;
}
