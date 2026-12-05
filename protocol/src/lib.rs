#![no_std]

use serde::{
    Deserialize,
    Serialize,
};

// test VID/PID from https://pid.codes/1209/000a/
pub const VENDOR_ID: u16 = 0x1209;
pub const PRODUCT_ID: u16 = 0x000a;

pub const PROTOCOL_VERSION: u16 = 0x0000;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Message<C = Command> {
    pub protocol_version: u16,
    pub command: C,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Command {
    Reset,
    Ping,
    EnableReferenceOscillator {
        oscillator: Oscillator,
        enable: bool,
    },
    SetReferenceOscillatorFrequency {
        oscillator: Oscillator,
        frequency: u32,
    },
    SetReferenceOscillatorDutyCycle {
        oscillator: Oscillator,
        duty_cycle: DutyCycle,
    },
    SetOscillatorNull {
        oscillator: Oscillator,
        frequency_offset: DutyCycle,
    },
    SetOutput {
        oscillator: Oscillator,
        value: DutyCycle,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Oscillator {
    Volume,
    Pitch,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DutyCycle {
    pub num: u32,
    pub denom: u32,
}
