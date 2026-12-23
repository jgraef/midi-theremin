pub mod client;
pub mod midi;
pub mod util;
pub mod vendor;

use anyhow::Error;
use clap::{
    Parser,
    Subcommand,
};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    match args.command {
        Command::Vendor(args) => {
            vendor::run(args).await?;
        }
        Command::Midi(args) => {
            midi::run(args).await?;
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
    Vendor(vendor::Args),
    Midi(midi::Args),
}
