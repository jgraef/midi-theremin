use cortex_m::singleton;
use defmt::{
    Format,
    unwrap,
};
use embassy_stm32::time::Hertz;
use embassy_sync::{
    blocking_mutex::raw::NoopRawMutex,
    channel,
};

const CONTROL_CHANNEL_CAPACITY: usize = 64;

#[derive(Format)]
pub enum Command {
    Reset,
    ConfigureReferenceOscillator {
        frequency: Option<Hertz>,
        duty_cycle: Option<u8>,
    },
    DisableReferenceOscillator,
    SetPitchAdjust {
        value: u8,
    },
}

pub fn new() -> (Sender, Receiver) {
    let control_channel = unwrap!(
        singleton!(: channel::Channel::<NoopRawMutex, Command, CONTROL_CHANNEL_CAPACITY> = channel::Channel::<NoopRawMutex, Command, CONTROL_CHANNEL_CAPACITY>::new())
    );

    (
        Sender {
            control_sender: control_channel.sender(),
        },
        Receiver {
            control_receiver: control_channel.receiver(),
        },
    )
}

#[derive(Clone)]
pub struct Sender {
    control_sender: channel::Sender<'static, NoopRawMutex, Command, CONTROL_CHANNEL_CAPACITY>,
}

impl Sender {
    pub async fn send_command(&self, command: Command) {
        self.control_sender.send(command).await
    }

    pub fn try_send_command(&self, command: Command) {
        if let Err(channel::TrySendError::Full(command)) = self.control_sender.try_send(command) {
            defmt::warn!("control channel full. droping {:?}", command);
        }
    }
}

pub struct Receiver {
    control_receiver: channel::Receiver<'static, NoopRawMutex, Command, CONTROL_CHANNEL_CAPACITY>,
}

impl Receiver {
    pub async fn receive_command(&self) -> Command {
        self.control_receiver.receive().await
    }
}
