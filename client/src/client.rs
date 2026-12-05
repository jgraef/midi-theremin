use std::time::Duration;

use nusb::{
    DeviceSelector,
    transfer::{
        ControlOut,
        ControlType,
        Recipient,
    },
};
use protocol::{
    DutyCycle,
    Oscillator,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Usb(#[from] nusb::Error),

    #[error(transparent)]
    UsbTransfer(#[from] nusb::transfer::TransferError),

    #[error(transparent)]
    UsbActiveConfigurationError(#[from] nusb::ActiveConfigurationError),

    #[error("Device not found")]
    DeviceNotFound,

    #[error("Vendor control interface not found")]
    VendorInterfaceNotFound,

    #[error(transparent)]
    Postcard(#[from] postcard::Error),
}

async fn open_device() -> Result<nusb::Device, Error> {
    // request device
    let device_info = nusb::request_device(&[
        DeviceSelector::all().with_vid_pid(protocol::VENDOR_ID, protocol::PRODUCT_ID)
    ])
    .await?
    .ok_or(Error::DeviceNotFound)?;

    tracing::debug!(?device_info);

    // open device
    tracing::debug!("open device");
    let device = device_info.open().await?;

    Ok(device)
}

fn find_vendor_interface(device: &nusb::Device) -> Result<u8, Error> {
    let active_configuration = device.active_configuration()?;

    for interface in active_configuration.interfaces() {
        let first_alt_setting = interface.first_alt_setting();
        if first_alt_setting.class() == 0xff {
            return Ok(interface.interface_number());
        }
    }

    Err(Error::VendorInterfaceNotFound)
}

#[derive(Debug)]
pub struct Client {
    usb_interface: nusb::Interface,
    usb_timeout: Duration,
}

impl Client {
    pub async fn open() -> Result<Self, Error> {
        let device = open_device().await?;

        let interface_number = find_vendor_interface(&device)?;
        tracing::debug!(?interface_number, "claim interface");
        let interface = device.claim_interface(interface_number).await?;

        Ok(Self {
            usb_interface: interface,
            usb_timeout: Duration::from_millis(500),
        })
    }

    async fn send_command(&mut self, command: &protocol::Command) -> Result<(), Error> {
        let data = postcard::to_allocvec(&protocol::Message {
            protocol_version: protocol::PROTOCOL_VERSION,
            command,
        })?;

        self.usb_interface
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Interface,
                    request: 0,
                    value: 0,
                    index: 0,
                    data: &data,
                },
                self.usb_timeout,
            )
            .await?;

        Ok(())
    }

    pub async fn reset(&mut self) -> Result<(), Error> {
        self.send_command(&protocol::Command::Reset).await
    }

    pub async fn ping(&mut self) -> Result<(), Error> {
        self.send_command(&protocol::Command::Ping).await
    }

    pub async fn enable_reference_oscillator(
        &mut self,
        oscillator: Oscillator,
        enable: bool,
    ) -> Result<(), Error> {
        self.send_command(&protocol::Command::EnableReferenceOscillator { oscillator, enable })
            .await
    }

    pub async fn set_reference_oscillator_frequency(
        &mut self,
        oscillator: Oscillator,
        frequency: u32,
    ) -> Result<(), Error> {
        self.send_command(&protocol::Command::SetReferenceOscillatorFrequency {
            oscillator,
            frequency,
        })
        .await
    }

    pub async fn set_reference_oscillator_duty_cycle(
        &mut self,
        oscillator: Oscillator,
        duty_cycle: DutyCycle,
    ) -> Result<(), Error> {
        self.send_command(&protocol::Command::SetReferenceOscillatorDutyCycle {
            oscillator,
            duty_cycle,
        })
        .await
    }

    pub async fn set_reference_oscillator_null(
        &mut self,
        oscillator: Oscillator,
        frequency_offset: DutyCycle,
    ) -> Result<(), Error> {
        self.send_command(&protocol::Command::SetOscillatorNull {
            oscillator,
            frequency_offset,
        })
        .await
    }

    pub async fn set_output(
        &mut self,
        oscillator: Oscillator,
        value: DutyCycle,
    ) -> Result<(), Error> {
        self.send_command(&protocol::Command::SetOutput { oscillator, value })
            .await
    }
}
