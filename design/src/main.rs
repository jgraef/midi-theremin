pub mod util;

use std::{
    cmp::Reverse,
    f64::consts::TAU,
    path::PathBuf,
};

use anyhow::Error;
use clap::{
    Parser,
    Subcommand,
    ValueEnum,
};
use itertools::iproduct;
use ordered_float::OrderedFloat;
use tabled::{
    Table,
    Tabled,
    settings::Style,
};

use crate::util::{
    parts::Parts,
    si,
};

fn main() -> Result<(), Error> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    match args.command {
        Command::Oscillator {
            parts,
            limit,
            options,
        } => {
            // note: with our sets we have 28 inductors and 24 capacitors, and
            // thus a total of 387072 configurations. this is not too much to
            // exhaustively search.

            let parts = Parts::from_path(&parts)?;

            let designs = Oscillator::design(&parts, options.c_antenna);

            // filter designs
            let f_in_range = |f| f >= options.min_frequency && f <= options.max_frequency;
            let mut designs = designs
                .filter(|(_, analysis)| {
                    f_in_range(analysis.f_0)
                            //&& f_in_range(analysis.f_1)
                            && analysis.f_d >= options.min_frequency_range
                            && analysis.f_d <= options.max_frequency_range
                })
                .collect::<Vec<_>>();

            // sort designs
            match options.sort_by {
                SortBy::Frequency => {
                    designs.sort_by_key(|(_, analysis)| OrderedFloat(analysis.f_0));
                }
                SortBy::Range => {
                    designs.sort_by_key(|(_, analysis)| OrderedFloat(analysis.f_d));
                }
            }
            if options.descending {
                designs.reverse();
            }

            // limit designs
            if let Some(limit) = limit {
                println!(
                    "Showing {} out of {} designs",
                    designs.len().min(limit),
                    designs.len()
                );
                designs.truncate(limit);
            }

            let mut table = Table::new(&designs);
            table.with(Style::markdown());
            println!("{table}");
        }
    }

    Ok(())
}

#[derive(Debug, Parser)]
struct Args {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Oscillator {
        #[clap(long, default_value = "./parts.json")]
        parts: PathBuf,

        #[clap(short, long)]
        limit: Option<usize>,

        #[clap(flatten)]
        options: Options,
    },
}

#[derive(Clone, Copy, Debug, clap::Args)]
struct Options {
    #[clap(short = 'a', long = "antenna_capacitance", value_parser = si::parse_capacitance::<f64>, default_value = "2 pF")]
    c_antenna: f64,

    #[clap(short = 'f', long, value_parser = si::parse_frequency::<f64>, default_value = "300 kHz")]
    min_frequency: f64,

    #[clap(short = 'F', long, value_parser = si::parse_frequency::<f64>, default_value = "500 kHz")]
    max_frequency: f64,

    #[clap(short = 'r', long, value_parser = si::parse_frequency::<f64>, default_value = "10 kHz")]
    min_frequency_range: f64,

    #[clap(short = 'R', long, value_parser = si::parse_frequency::<f64>, default_value = "12 kHz")]
    max_frequency_range: f64,

    #[clap(short, long, default_value = "frequency")]
    sort_by: SortBy,

    #[clap(short, long)]
    descending: bool,
}

#[derive(Clone, Copy, Debug, Tabled)]
struct Analysis {
    #[tabled(format("{:.2}", si::format(self.f_0, "Hz")))]
    f_0: f64,

    #[tabled(format("{:.2}", si::format(self.f_1, "Hz")))]
    f_1: f64,

    #[tabled(rename = "δf", format("{:.2}", si::format(self.f_d, "Hz")))]
    f_d: f64,
}

#[derive(Clone, Copy, Debug, Tabled)]
struct Oscillator {
    #[tabled(rename = "C_1", format("{:.2}", si::format(self.c_1, "F")))]
    c_1: f64,

    #[tabled(rename = "C_2", format("{:.2}", si::format(self.c_2, "F")))]
    c_2: f64,

    #[tabled(rename = "L_1", format("{:.2}", si::format(self.l, "H")))]
    l: f64,

    #[tabled(rename = "C_d", format("{:.2}", si::format_or_else(self.c_decoupling, "F", "-")))]
    c_decoupling: Option<f64>,
}

impl Oscillator {
    fn design(parts: &Parts, c_antenna: f64) -> impl Iterator<Item = (Oscillator, Analysis)> {
        let capacitors = parts
            .capacitors
            .iter()
            .copied()
            // todo: add filters like this to options?
            .filter(|capacitance| *capacitance < 101e-9);

        iproduct!(
            parts.inductors.iter().copied(),
            capacitors.clone(),
            capacitors.clone(),
            capacitors,
        )
        .map(move |(l, c_1, c_2, c_decoupling)| {
            let design = Self {
                c_1,
                c_2,
                l,
                c_decoupling: Some(c_decoupling),
            };

            let analysis = design.analyze(c_antenna);

            (design, analysis)
        })
    }

    fn analyze(&self, c_antenna: f64) -> Analysis {
        let f_0 = self.resonant_frequency(0.0);
        let f_1 = self.resonant_frequency(c_antenna);
        assert!(f_1 <= f_0);

        let analysis = Analysis {
            f_0,
            f_1,
            f_d: f_0 - f_1,
        };

        analysis
    }

    fn resonant_frequency(&self, c_antenna: f64) -> f64 {
        let c_control = if let Some(c_decoupling) = self.c_decoupling {
            1.0 / (1.0 / c_decoupling + 1.0 / c_antenna)
        }
        else {
            c_antenna
        };

        let c_tank = 1.0 / (1.0 / (c_control + self.c_1) + 1.0 / self.c_2);

        // todo: do we need to take into account the decoupling capacitor at the
        // base of the transistor? let c_tank = 1.0 / (1.0 / 100e-9 + 1.0 /
        // c_tank);

        let f = 1.0 / (TAU * (self.l * c_tank).sqrt());

        f
    }
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
enum SortBy {
    Frequency,
    Range,
}
