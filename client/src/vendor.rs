use anyhow::Error;
use clap::{
    Parser,
    Subcommand,
    ValueEnum,
};

use crate::{
    client::Client,
    util::si,
};

#[derive(Debug, Parser)]
pub struct Args {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Reset the theremin.
    ///
    /// This is a soft-reset in that it only resets the synthesizer state, but
    /// not the whole device.
    Reset,

    /// Test if the device accepts commands.
    Ping,

    Osc {
        oscillator: Oscillator,
        #[clap(subcommand)]
        command: OscillatorCommand,
    },
}

#[derive(Debug, Subcommand)]
enum OscillatorCommand {
    Enable,
    Disable,
    SetFrequency {
        #[clap(value_parser = si::parse_frequency::<f64>)]
        frequency: f64,
    },
    SetDutyCycle {
        #[clap(flatten)]
        duty_cycle: DutyCycle,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Oscillator {
    Left,
    Right,
}

impl From<Oscillator> for protocol::Oscillator {
    fn from(value: Oscillator) -> Self {
        match value {
            Oscillator::Left => Self::Left,
            Oscillator::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, clap::Args)]
struct DutyCycle {
    value: u32,

    #[clap(short, long, default_value = "100")]
    denominator: u32,
}

impl From<DutyCycle> for protocol::DutyCycle {
    fn from(value: DutyCycle) -> Self {
        Self {
            num: value.value,
            denom: value.denominator,
        }
    }
}

pub async fn run(args: Args) -> Result<(), Error> {
    let mut client = Client::open().await?;

    match args.command {
        Command::Reset => {
            client.reset().await?;
        }
        Command::Ping => {
            client.ping().await?;
        }
        Command::Osc {
            oscillator,
            command,
        } => {
            match command {
                OscillatorCommand::Enable => {
                    client
                        .enable_reference_oscillator(oscillator.into(), true)
                        .await?;
                }
                OscillatorCommand::Disable => {
                    client
                        .enable_reference_oscillator(oscillator.into(), false)
                        .await?;
                }
                OscillatorCommand::SetFrequency { frequency } => {
                    client
                        .set_reference_oscillator_frequency(oscillator.into(), frequency as u32)
                        .await?;
                }
                OscillatorCommand::SetDutyCycle { duty_cycle } => {
                    client
                        .set_reference_oscillator_duty_cycle(oscillator.into(), duty_cycle.into())
                        .await?;
                }
            }
        }
    }

    Ok(())
}
