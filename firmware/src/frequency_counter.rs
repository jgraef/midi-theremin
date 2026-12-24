use core::marker::PhantomData;

use cortex_m::singleton;
use defmt::{
    Format,
    unwrap,
};
use embassy_executor::Spawner;
use embassy_stm32::{
    Peri,
    bind_interrupts,
    dma,
    gpio::Pull,
    interrupt::typelevel::Binding,
    peripherals::{
        DMA1_CH4,
        DMA1_CH5,
        PA1,
        PA5,
        TIM2,
        TIM5,
    },
    time::Hertz,
    timer::{
        CaptureCompareInterruptHandler,
        Ch1,
        Ch2,
        Ch3,
        Ch4,
        Dma,
        GeneralInstance4Channel,
        TimerChannel,
        TimerPin,
        input_capture::{
            CaptureInput,
            InputCapture,
        },
        low_level::{
            CountingMode,
            InputCaptureMode,
        },
    },
};
use embassy_sync::{
    blocking_mutex::raw::NoopRawMutex,
    watch,
};

#[allow(non_snake_case)]
pub struct Peripherals {
    pub TIM2: Peri<'static, TIM2>,
    pub TIM5: Peri<'static, TIM5>,
    pub DMA1_CH4: Peri<'static, DMA1_CH4>,
    pub DMA1_CH5: Peri<'static, DMA1_CH5>,
    pub PA1: Peri<'static, PA1>,
    pub PA5: Peri<'static, PA5>,
}

bind_interrupts!(
    struct Irqs {
        TIM2 => CaptureCompareInterruptHandler<TIM2>;
        TIM5 => CaptureCompareInterruptHandler<TIM5>;
        DMA1_STREAM4 => dma::InterruptHandler<DMA1_CH4>;
        DMA1_STREAM5 => dma::InterruptHandler<DMA1_CH5>;
    }
);

pub struct Detector {
    receiver: watch::Receiver<'static, NoopRawMutex, Detection, MAX_RECEIVERS>,
}

impl Detector {
    pub fn read(&mut self) -> Detection {
        self.receiver.try_get().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Format, Default)]
pub struct Detection {
    pub left: Option<f32>,
    pub right: Option<f32>,
}

pub const DETECTOR_FREQUENCY: Hertz = Hertz(14_000_000);
const DETECTOR_PULL: Pull = Pull::Down;
const MAX_RECEIVERS: usize = 1;

// note: we're interested in the audible (and lowpass filter for it). so let's
// assume a max rate of 20k rising edges per second. if we want to update once
// every 10ms that would be 200 rising edges.
// but for a tone at e.g. 440Hz it would take 500ms to fill this buffer, so we
// might want to make this smaller.
const BUFFER_SIZE: usize = 1024;

#[must_use]
pub fn initialize(spawner: Spawner, peripherals: Peripherals) -> Detector {
    let left_detect = FrequencyCounter::new(
        peripherals.TIM2,
        peripherals.DMA1_CH5,
        peripherals.PA5,
        Irqs,
        DETECTOR_PULL,
        DETECTOR_FREQUENCY,
    );
    let right_detect = FrequencyCounter::new(
        peripherals.TIM5,
        peripherals.DMA1_CH4,
        peripherals.PA1,
        Irqs,
        DETECTOR_PULL,
        DETECTOR_FREQUENCY,
    );

    let channel = unwrap!(
        singleton!(: watch::Watch::<NoopRawMutex, Detection, MAX_RECEIVERS> = watch::Watch::<NoopRawMutex, Detection, MAX_RECEIVERS>::new())
    );

    spawner.spawn(unwrap!(run_left(left_detect, channel.sender())));
    spawner.spawn(unwrap!(run_right(right_detect, channel.sender())));

    Detector {
        receiver: unwrap!(channel.receiver()),
    }
}

#[embassy_executor::task]
async fn run_left(
    detect: FrequencyCounter<'static, TIM2, Ch1, DMA1_CH5>,
    sender: watch::Sender<'static, NoopRawMutex, Detection, MAX_RECEIVERS>,
) {
    run_detect(detect, sender, Irqs, |measurement, value| {
        measurement.left = Some(value);
    })
    .await;
}

#[embassy_executor::task]
async fn run_right(
    detect: FrequencyCounter<'static, TIM5, Ch2, DMA1_CH4>,
    sender: watch::Sender<'static, NoopRawMutex, Detection, MAX_RECEIVERS>,
) {
    run_detect(detect, sender, Irqs, |measurement, value| {
        measurement.right = Some(value);
    })
    .await;
}

async fn run_detect<'d, T, C, D>(
    mut detect: FrequencyCounter<'d, T, C, D>,
    sender: watch::Sender<'static, NoopRawMutex, Detection, MAX_RECEIVERS>,
    irq: impl Binding<D::Interrupt, dma::InterruptHandler<D>>,
    update: impl Fn(&mut Detection, f32),
) where
    T: GeneralInstance4Channel<Word = u32>,
    C: InputChannel,
    D: Dma<T, C>,
{
    let mut current = detect.read(irq).await;

    loop {
        let value = detect.read(irq).await;

        if value != current {
            current = value;

            sender.send_modify(|measurement| {
                let measurement = measurement.get_or_insert_default();
                update(measurement, DETECTOR_FREQUENCY.0 as f32 / value as f32);
            });
        }
    }
}

struct FrequencyCounter<'d, T, C, D>
where
    T: GeneralInstance4Channel,
    C: TimerChannel,
    D: Dma<T, C>,
{
    input_capture: InputCapture<'d, T>,
    dma: Peri<'d, D>,
    buffer: [T::Word; BUFFER_SIZE],
    _marker: PhantomData<C>,
}

impl<'d, T, C, D> FrequencyCounter<'d, T, C, D>
where
    T: GeneralInstance4Channel,
    C: InputChannel,
    D: Dma<T, C>,
{
    pub fn new(
        timer: Peri<'d, T>,
        dma: Peri<'d, D>,
        pin: Peri<'d, impl TimerPin<T, C>>,
        irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        pull: Pull,
        timer_frequency: Hertz,
    ) -> Self {
        let input = defmt::unwrap!(CaptureInput::from_pin(pin, pull));
        let mut input_capture = C::make_input_capture(
            timer,
            input,
            irqs,
            timer_frequency,
            CountingMode::EdgeAlignedUp,
        );
        input_capture.set_input_capture_mode(C::CHANNEL, InputCaptureMode::Rising);

        Self {
            input_capture,
            dma,
            buffer: [Default::default(); _],
            _marker: PhantomData,
        }
    }

    pub async fn read(&mut self, irq: impl Binding<D::Interrupt, dma::InterruptHandler<D>>) -> u32
    where
        T::Word: Format, // todo: remove
    {
        // reads the timer values of rising edges via DMA
        C::receive_waveform(
            &mut self.input_capture,
            self.dma.reborrow(),
            irq,
            &mut self.buffer,
        )
        .await;

        // calculate differences between consecutive timer values and average
        // them.

        let mut dt_sum = 0;
        let mut previous: u32 = self.buffer[0].into();

        for value in &self.buffer[1..] {
            let value: u32 = (*value).into();
            let dt = value.wrapping_sub(previous);
            dt_sum += dt;
            previous = value;
        }

        let dt_average = dt_sum / (BUFFER_SIZE as u32 - 1);

        dt_average
    }
}

pub trait InputChannel: TimerChannel + Sized {
    fn make_input_capture<'d, T>(
        timer: Peri<'d, T>,
        input: CaptureInput<'d, T, Self>,
        irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
        frequency: Hertz,
        counting_mode: CountingMode,
    ) -> InputCapture<'d, T>
    where
        T: GeneralInstance4Channel;

    async fn receive_waveform<'d, T, D>(
        input_capture: &mut InputCapture<'d, T>,
        dma: Peri<'_, D>,
        irq: impl Binding<D::Interrupt, dma::InterruptHandler<D>>,
        buffer: &mut [T::Word],
    ) where
        T: GeneralInstance4Channel,
        D: Dma<T, Self>;
}

macro_rules! impl_input_channel {
    ($channel:ty: $input:ident => ($($args:expr),*)) => {
        impl InputChannel for $channel {
            fn make_input_capture<'d, T>(
                timer: Peri<'d, T>,
                input: CaptureInput<'d, T, Self>,
                irqs: impl Binding<T::CaptureCompareInterrupt, CaptureCompareInterruptHandler<T>> + 'd,
                frequency: Hertz,
                counting_mode: CountingMode,
            ) -> InputCapture<'d, T>
            where
                T: GeneralInstance4Channel,
            {
                let $input = input;
                let channels = ($($args),*);
                InputCapture::new(
                    timer,
                    channels.0,
                    channels.1,
                    channels.2,
                    channels.3,
                    irqs,
                    frequency,
                    counting_mode
                )
            }

            async fn receive_waveform<'d, T, D>(
                input_capture: &mut InputCapture<'d, T>,
                dma: Peri<'_, D>,
                irq: impl Binding<D::Interrupt, dma::InterruptHandler<D>>,
                buffer: &mut [T::Word],
            ) where
                T: GeneralInstance4Channel,
                D: Dma<T, Self>,
            {
                input_capture.receive_waveform(dma, irq, Self, buffer).await;
            }
        }
    };
}

impl_input_channel!(Ch1: input => (Some(input), None, None, None));
impl_input_channel!(Ch2: input => (None, Some(input), None, None));
impl_input_channel!(Ch3: input => (None, None, Some(input), None));
impl_input_channel!(Ch4: input => (None, None, None, Some(input)));
