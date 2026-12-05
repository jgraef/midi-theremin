pub mod util;

use std::{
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
        Command::Colpitts {
            parts,
            limit,
            options,
        } => {
            // note: with our sets we have 28 inductors and 24 capacitors, and
            // thus a total of 387072 configurations. this is not too much to
            // exhaustively search.

            let v_cc = 3.3;
            let base_emitter_on_voltage = 0.66;

            let parts = Parts::from_path(&parts)?;

            let designs = Oscillator::design(&parts, options.c_variable, v_cc);

            // filter designs
            let f_in_range = |f| f >= options.min_frequency && f <= options.max_frequency;
            let check_base_voltage = |v| v > base_emitter_on_voltage;

            let mut designs = designs
                .filter(|(_, analysis)| {
                    f_in_range(analysis.f_0)
                            //&& f_in_range(analysis.f_1)
                            && analysis.f_d >= options.min_frequency_range
                            && analysis.f_d <= options.max_frequency_range
                            && check_base_voltage(analysis.v_0) && check_base_voltage(analysis.v_1)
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

            print_table(&designs);
        }

        Command::Pwm {
            base_frequency,
            max_prescaler,
            min_frequency,
            max_frequency,
        } => {
            #[derive(Debug, Tabled)]
            struct Row {
                psc: u64,

                #[tabled(format("{:.2}", si::format(self.f, "Hz")))]
                f: f64,

                #[tabled(format("{:.2}", si::format_or_else(self.df, "Hz", "")))]
                df: Option<f64>,
            }

            let mut rows = vec![];
            let mut f_previous = None;
            for psc in 1..=max_prescaler {
                let f = base_frequency / psc as f64;
                if f >= min_frequency && f <= max_frequency {
                    let df = f_previous.map(|f_previous| f_previous - f);
                    rows.push(Row { psc, f, df });
                }
                f_previous = Some(f);
            }

            print_table(&rows);
        }
    }

    Ok(())
}

fn print_table<T>(rows: impl AsRef<[T]>)
where
    T: Tabled,
{
    let mut table = Table::new(rows.as_ref());
    table.with(Style::markdown());
    println!("{table}");
}

#[derive(Debug, Parser)]
struct Args {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Colpitts {
        #[clap(long, default_value = "./parts.json")]
        parts: PathBuf,

        #[clap(short, long)]
        limit: Option<usize>,

        #[clap(flatten)]
        options: Options,
    },
    Pwm {
        #[clap(short, long, value_parser = si::parse_frequency::<f64>, default_value = "84 MHz")]
        base_frequency: f64,

        #[clap(short, long, default_value = "65536")]
        max_prescaler: u64,

        #[clap(short = 'f', long, value_parser = si::parse_frequency::<f64>, default_value = "300 kHz")]
        min_frequency: f64,

        #[clap(short = 'F', long, value_parser = si::parse_frequency::<f64>, default_value = "500 kHz")]
        max_frequency: f64,
    },
}

#[derive(Clone, Copy, Debug, clap::Args)]
struct Options {
    #[clap(short = 'x', long = "variable_capacitance", value_parser = si::parse_capacitance::<f64>, default_value = "2 pF")]
    c_variable: f64,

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

    #[tabled(rename = "v_0", format("{:.2}", si::format(self.v_0, "V")))]
    v_0: f64,

    #[tabled(rename = "v_1", format("{:.2}", si::format(self.v_1, "V")))]
    v_1: f64,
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
    fn design(
        parts: &Parts,
        c_antenna: f64,
        v_cc: f64,
    ) -> impl Iterator<Item = (Oscillator, Analysis)> {
        let capacitors = parts.capacitors.iter().copied();
        // todo: add filters like this to options?
        //.filter(|capacitance| *capacitance < 200e-9 && *capacitance > 50e-12);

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

            let analysis = design.analyze(c_antenna, v_cc);

            (design, analysis)
        })
    }

    fn analyze(&self, c_antenna: f64, v_cc: f64) -> Analysis {
        let f_0 = self.resonant_frequency(0.0);
        let f_1 = self.resonant_frequency(c_antenna);
        assert!(f_1 <= f_0);

        let v_0 = self.voltage_divider(c_antenna, v_cc);
        let v_1 = self.voltage_divider(c_antenna, v_cc);

        let analysis = Analysis {
            f_0,
            f_1,
            f_d: f_0 - f_1,
            v_0,
            v_1,
        };

        analysis
    }

    fn c_control(&self, c_antenna: f64) -> f64 {
        if let Some(c_decoupling) = self.c_decoupling {
            1.0 / (1.0 / c_decoupling + 1.0 / c_antenna)
        }
        else {
            c_antenna
        }
    }

    fn c_tank(&self, c_antenna: f64) -> f64 {
        // todo: do we need to take into account the decoupling capacitor at the
        // base of the transistor? let c_tank = 1.0 / (1.0 / 100e-9 + 1.0 /
        // c_tank);

        1.0 / (1.0 / (self.c_control(c_antenna) + self.c_1) + 1.0 / self.c_2)
    }

    fn resonant_frequency(&self, c_antenna: f64) -> f64 {
        1.0 / (TAU * (self.l * self.c_tank(c_antenna)).sqrt())
    }

    fn voltage_divider(&self, c_antenna: f64, v_cc: f64) -> f64 {
        v_cc / self.c_2 * self.c_tank(c_antenna)
    }
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
enum SortBy {
    Frequency,
    Range,
}
