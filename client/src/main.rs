pub mod client;

use anyhow::Error;
use clap::{
    Parser,
    Subcommand,
};

use crate::client::Client;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    match args.command {
        Command::Reset => {
            let mut client = Client::open().await?;
            client.reset().await?;
        }
        Command::Ping => {
            let mut client = Client::open().await?;
            client.ping().await?;
        }
        Command::ConfigureOscillator {
            frequency,
            duty_cycle,
        } => {
            let mut client = Client::open().await?;
            client
                .configure_reference_oscillator(frequency, duty_cycle)
                .await?;
        }
        Command::DisableOscillator => {
            let mut client = Client::open().await?;
            client.disable_reference_oscillator().await?;
        }
        Command::SetPitchAdjust { value } => {
            let mut client = Client::open().await?;
            client.set_pitch_adjust(value).await?;
        }
    }

    Ok(())
}

/// Command-line tool to interface the theremin's via vendor commands.
#[derive(Debug, Parser)]
struct Args {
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

    ConfigureOscillator {
        #[clap(short, long)]
        frequency: Option<u32>,

        #[clap(short, long)]
        duty_cycle: Option<u8>,
    },

    DisableOscillator,

    SetPitchAdjust {
        value: u8,
    },
}
