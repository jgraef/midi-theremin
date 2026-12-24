use cortex_m::singleton;
use defmt::{
    Format,
    unwrap,
};
use embassy_sync::{
    blocking_mutex::raw::NoopRawMutex,
    channel,
};
use midly::live::LiveEvent;

const CHANNEL_CAPACITY: usize = 32;

#[derive(Format)]
pub enum HostMessage {
    Reset,
    Vendor(protocol::Command),
    EnableMidi {
        enable: bool,
    },
    Midi {
        #[defmt(Debug2Format)]
        event: LiveEvent<'static>,
    },
}

#[derive(Format)]
pub enum DeviceMessage {
    Midi {
        #[defmt(Debug2Format)]
        event: LiveEvent<'static>,
    },
}

pub fn new() -> (Channel, UsbProxy) {
    let host_to_device = unwrap!(
        singleton!(: channel::Channel::<NoopRawMutex, HostMessage, CHANNEL_CAPACITY> = channel::Channel::<NoopRawMutex, HostMessage, CHANNEL_CAPACITY>::new())
    );
    let device_to_host = unwrap!(
        singleton!(: channel::Channel::<NoopRawMutex, DeviceMessage, CHANNEL_CAPACITY> = channel::Channel::<NoopRawMutex, DeviceMessage, CHANNEL_CAPACITY>::new())
    );

    (
        Channel {
            sender: host_to_device.sender(),
            receiver: device_to_host.receiver(),
        },
        UsbProxy {
            sender: device_to_host.sender(),
            receiver: host_to_device.receiver(),
        },
    )
}

#[derive(Clone)]
pub struct Channel {
    sender: channel::Sender<'static, NoopRawMutex, HostMessage, CHANNEL_CAPACITY>,
    receiver: channel::Receiver<'static, NoopRawMutex, DeviceMessage, CHANNEL_CAPACITY>,
}

impl Channel {
    pub async fn receive(&self) -> DeviceMessage {
        self.receiver.receive().await
    }

    pub async fn send_command(&self, message: HostMessage) {
        self.sender.send(message).await;
    }

    pub fn try_send_command(&self, message: HostMessage) {
        if let Err(channel::TrySendError::Full(message)) = self.sender.try_send(message) {
            defmt::warn!("control channel full. dropping {:?}", message);
        }
    }
}

pub struct UsbProxy {
    sender: channel::Sender<'static, NoopRawMutex, DeviceMessage, CHANNEL_CAPACITY>,
    receiver: channel::Receiver<'static, NoopRawMutex, HostMessage, CHANNEL_CAPACITY>,
}

impl UsbProxy {
    pub async fn receive(&self) -> HostMessage {
        self.receiver.receive().await
    }

    pub async fn send(&self, message: DeviceMessage) {
        self.sender.send(message).await;
    }

    pub fn try_send(&self, message: DeviceMessage) {
        let _ = self.sender.try_send(message);
    }
}
