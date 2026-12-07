#![no_std]
#![no_main]
#![allow(async_fn_in_trait)]

pub mod channel;

pub mod frequency_counter;
pub mod midi;
pub mod note;
pub mod pwm_oscillator;
pub mod theremin;
pub mod usb;

use defmt::unwrap;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_stm32::{
    Config,
    gpio::{
        Level,
        Output,
        Speed,
    },
    time::Hertz,
};
use embassy_time::Timer;
use panic_probe as _;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    defmt::info!("Hello World");

    let mut config = Config::default();
    {
        use embassy_stm32::rcc::*;

        // Note:
        //
        // APB1: TIM2, TIM3, TIM4, TIM5
        // ABP2: TIM1, TIM9, TIM10, TIM11
        //
        // When the APB prescaler is greater than 1, the timer
        // clock is typically twice the corresponding APB bus clock.
        //
        // so all timers use a 84 MHz base.

        // The Black Pill board has an external 25 MHz crystal oscillator
        config.rcc.hse = Some(Hse {
            freq: Hertz(25_000_000),
            mode: HseMode::Oscillator,
        });

        /*config.rcc.ls.lse = Some(LseConfig {
            frequency: Hertz(32_768),
            mode: LseMode::Oscillator(LseDrive::MediumLow),
        });*/

        // This Black Pill board has a STM32F401CC.
        // The datasheet lists max bus speeds under 3.11

        // feed PLL from HSE
        config.rcc.pll_src = PllSource::Hse;

        // For STM32401CC the AHB and APB2 can run at 84 MHz, so we want PLL_P
        // to be that. Since we use USB, we must have PLL_Q be 48 MHz.
        config.rcc.pll = Some(Pll {
            // VCO = 25 MHz / 25 * 336 = 336 MHz
            prediv: PllPreDiv::Div25,
            mul: PllMul::Mul336,
            // PLL_P (SYSCLK) = 336 MHz / 4 = 84 MHz
            divp: Some(PllPDiv::Div4),
            // PLL_Q (USB) = 336 MHz / 7 = 48 MHz
            divq: Some(PllQDiv::Div7),
            // can't be used
            divr: None,
        });

        // AHB buses. max 84 Mhz
        // PLL_P / 1
        config.rcc.ahb_pre = AHBPrescaler::Div1;

        // low-speed APB domain. max 42 Mhz
        // PLL_P / 2
        config.rcc.apb1_pre = APBPrescaler::Div2;

        // high-speed APB domain. max 84 Mhz
        // PLL_P / 1
        config.rcc.apb2_pre = APBPrescaler::Div1;

        // use PLL P as system clock
        config.rcc.sys = Sysclk::Pll1P;

        // use PLL Q as 48 MHz clock
        //config.rcc.mux.clk48sel = Clk48sel::Pll1Q;
    }

    let peripherals = embassy_stm32::init(config);

    // channel used to send commands to the synth
    let (sender, receiver) = channel::new();

    // usb
    spawner.spawn(unwrap!(usb::run(
        usb::Peripherals {
            USB_OTG_FS: peripherals.USB_OTG_FS,
            PA12: peripherals.PA12,
            PA11: peripherals.PA11,
        },
        sender.clone(),
    )));

    // frequency detectors
    let detect = frequency_counter::spawn(
        spawner,
        frequency_counter::Peripherals {
            TIM2: peripherals.TIM2,
            TIM5: peripherals.TIM5,
            DMA1_CH4: peripherals.DMA1_CH4,
            DMA1_CH5: peripherals.DMA1_CH5,
            PA1: peripherals.PA1,
            PA5: peripherals.PA5,
        },
    );

    // theremin
    spawner.spawn(unwrap!(theremin::run(
        theremin::Peripherals {
            TIM10: peripherals.TIM10,
            PB8: peripherals.PB8,
            TIM11: peripherals.TIM11,
            PB9: peripherals.PB9,
            TIM3: peripherals.TIM3,
            PA6: peripherals.PA6,
            PA7: peripherals.PA7,
            PB0: peripherals.PB0,
            PB1: peripherals.PB1
        },
        detect,
        receiver
    )));

    // blinky
    let mut led = Output::new(peripherals.PC13, Level::High, Speed::Low);
    loop {
        led.set_low();
        Timer::after_millis(2000).await;

        led.set_high();
        Timer::after_millis(1000).await;
    }
}
