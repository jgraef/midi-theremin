#![no_std]
#![no_main]
#![allow(async_fn_in_trait)]

pub mod blackpill;
pub mod config;
pub mod frequency_counter;
pub mod pwm_oscillator;
pub mod theremin;
pub mod usb;

use defmt::unwrap;
use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_stm32::time::Hertz;
use panic_probe as _;

use crate::{
    blackpill::{
        blinky,
        initialize_blackpill,
    },
    config::{
        Config,
        Handedness,
        Interpolation,
    },
    usb::info,
};

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    defmt::info!("{} v{}", info::PRODUCT_NAME, info::FIRMWARE_VERSION_STR);

    let peripherals = initialize_blackpill();

    // blinky - runs continously in background to blink LED. This is just for
    // diagnostics.
    spawner.spawn(unwrap!(blinky(peripherals.PC13)));

    // usb
    let usb = usb::initialize(
        spawner,
        usb::Peripherals {
            USB_OTG_FS: peripherals.USB_OTG_FS,
            PA12: peripherals.PA12,
            PA11: peripherals.PA11,
        },
    );

    // frequency detectors
    //
    // note: these run in separate tasks so they can continously read timers via
    // DMA. The returned struct is just a receiver to receive the latest
    // measurements from these tasks.
    let detect = frequency_counter::initialize(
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

    let calibration = Config {
        left_mixer_frequency: Hertz(478_000),
        left_value_range: Interpolation::lerp(6000.0, 1000.0),
        right_mixer_frequency: Hertz(374_000),
        right_value_range: Interpolation::lerp(25000.0, 4000.0),
        handedness: Handedness::VolumeLeft,
    };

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
        calibration,
        usb,
    )));
}
