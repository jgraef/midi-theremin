use anyhow::Error;
use clap::{
    Parser,
    Subcommand,
};
use midly::{
    MidiMessage,
    live::LiveEvent,
    num::u4,
};

use crate::util::{
    midi::{
        MidiInput,
        MidiOutput,
        NameContains,
        Options,
    },
    run_til_shutdown,
};

#[derive(Debug, Parser)]
pub struct Args {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Read { name: String },
    ReadController,
    Connect,
}

const MIDI_OPTIONS: Options = Options {
    client_name: "ThereMIDI Test",
    port_name: "",
};

pub async fn run(args: Args) -> Result<(), Error> {
    match args.command {
        Command::Read { name } => {
            let mut device = MidiInput::open(NameContains::new(&name), MIDI_OPTIONS)?;
            run_til_shutdown::<Result<(), Error>>(async move {
                loop {
                    let event = device.receive().await?;

                    tracing::info!(?event);
                }
            })
            .await
            .transpose()?;
        }
        Command::ReadController => {
            let mut device = MidiInput::open(NameContains::new(&"ThereMIDI"), MIDI_OPTIONS)?;

            let mut left_value = 0;
            let mut right_value = 0;

            run_til_shutdown::<Result<(), Error>>(async move {
                loop {
                    let event = device.receive().await?;
                    match event {
                        LiveEvent::Midi {
                            channel: _,
                            message: MidiMessage::Controller { controller, value },
                        } => {
                            match controller.as_int() {
                                16 => {
                                    left_value = value.as_int();
                                }
                                17 => {
                                    right_value = value.as_int();
                                }
                                _ => {}
                            };

                            tracing::info!(?left_value, ?right_value);
                        }
                        _ => {}
                    }
                }
            })
            .await
            .transpose()?;
        }
        Command::Connect => {
            let mut reactor = Reactor::new()?;
            let _ = run_til_shutdown(reactor.run()).await;
        }
    }

    Ok(())
}

fn filter_event(event: &LiveEvent<'_>, controller: bool) -> bool {
    if controller {
        match event {
            LiveEvent::Midi {
                message: MidiMessage::Controller { .. },
                ..
            } => true,
            _ => false,
        }
    }
    else {
        true
    }
}

#[derive(Debug)]
pub struct Reactor {
    nano_kontrol: MidiInput,
    theremin_input: MidiInput,
    theremin_output: MidiOutput,
}

impl Reactor {
    pub fn new() -> Result<Self, Error> {
        let nano_kontrol = MidiInput::open(NameContains::new("nanoKONTROL2"), MIDI_OPTIONS)?;
        let theremin_input = MidiInput::open(NameContains::new("ThereMIDI"), MIDI_OPTIONS)?;
        let theremin_output = MidiOutput::open(NameContains::new("ThereMIDI"), MIDI_OPTIONS)?;

        Ok(Self {
            nano_kontrol,
            theremin_input,
            theremin_output,
        })
    }

    async fn run(&mut self) -> Result<(), Error> {
        loop {
            tokio::select! {
                result = self.nano_kontrol.receive() => {
                    self.handle_control(result?).await?;
                }
                result = self.theremin_input.receive() => {
                    self.handle_output(result?).await?;
                }
            }
        }
    }

    async fn handle_control(&mut self, event: LiveEvent<'static>) -> Result<(), Error> {
        tracing::debug!(?event, "controller");

        match event {
            LiveEvent::Midi {
                channel,
                message: MidiMessage::Controller { controller, value },
            } => {
                if channel.as_int() == 0 && matches!(controller.as_int(), 16..=19) {
                    self.theremin_output.send(LiveEvent::Midi {
                        channel: u4::from_int_lossy(0),
                        message: MidiMessage::Controller { controller, value },
                    })?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    async fn handle_output(&mut self, event: LiveEvent<'static>) -> Result<(), Error> {
        tracing::debug!(?event, "theremin output");
        Ok(())
    }
}
