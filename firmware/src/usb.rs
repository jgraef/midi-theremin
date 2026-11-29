use embassy_futures::join::join;
use embassy_stm32::{
    Peri,
    bind_interrupts,
    peripherals::{
        PA11,
        PA12,
        USB_OTG_FS,
    },
    time::Hertz,
    usb::{
        Driver,
        InterruptHandler,
    },
};
use embassy_usb::{
    Builder,
    Handler,
    class::midi::device::{
        MidiClass,
        MidiClassConfig,
        MidiClassState,
    },
    control::{
        InResponse,
        OutResponse,
        Recipient,
        Request,
        RequestType,
    },
    types::InterfaceNumber,
};

use crate::{
    channel::{
        self,
        Command,
    },
    midi::{
        self,
        PacketReader,
    },
};

pub mod info {
    pub use protocol::{
        PRODUCT_ID,
        VENDOR_ID,
    };

    pub const MANUFACTURER_NAME: &'static str = "switch";
    pub const PRODUCT_NAME: &'static str = "aetherphone";

    pub const DEVICE_INTERFACE_GUIDS: &[&str] = &["{6D39F0D2-9A44-4ACA-9AA9-CFF9AAC7A0AD}"];
}

pub const MAX_PACKET_SIZE: usize = 64;

#[allow(non_snake_case)]
pub struct Peripherals {
    pub USB_OTG_FS: Peri<'static, USB_OTG_FS>,
    pub PA12: Peri<'static, PA12>,
    pub PA11: Peri<'static, PA11>,
}

bind_interrupts!(struct Irqs {
    OTG_FS => InterruptHandler<USB_OTG_FS>;
});

#[embassy_executor::task]
pub async fn run(peripherals: Peripherals, channel: channel::Sender) {
    let mut ep_out_buffer = [0u8; 0x400];
    let mut config = embassy_stm32::usb::Config::default();
    config.vbus_detection = false;

    let driver = Driver::new_fs(
        peripherals.USB_OTG_FS,
        peripherals.PA12,
        peripherals.PA11,
        Irqs,
        &mut ep_out_buffer,
        config,
    );

    // device info
    let mut config = embassy_usb::Config::new(info::VENDOR_ID, info::PRODUCT_ID);
    config.manufacturer = Some(info::MANUFACTURER_NAME);
    config.product = Some(info::PRODUCT_NAME);
    config.serial_number = Some("00000001"); // todo

    // buffers
    let mut config_descriptor = [0; 256];
    let mut bos_descriptor = [0; 256];
    let mut msos_descriptor = [0; 256];
    let mut control_buf = [0; 64];

    // these needs to be created before the builder

    // midi usb handler. this is needed so that names can be queried from the
    // midi endpoint
    let mut midi_class_state = MidiClassState::new();

    // we'll just register this handler and have it handle vendor commands on a
    // separate interface. we want to use a separate interface so that you can
    // use nusb to control the device while the interface with the midi endpoint
    // is claimed by the kernel.
    let mut vendor_handler = VendorHandler {
        vendor_interface: InterfaceNumber(0),
        channel: channel.clone(),
    };

    // this builds our USB device
    let mut builder = Builder::new(
        driver,
        config,
        &mut config_descriptor,
        &mut bos_descriptor,
        &mut msos_descriptor,
        &mut control_buf,
    );

    // create the MIDI class

    let mut midi_class_config = MidiClassConfig::default();
    midi_class_config.n_out_jacks = 1;
    midi_class_config.max_packet_size = defmt::unwrap!(MAX_PACKET_SIZE.try_into());
    midi_class_config.interface_name = Some("hello-synth");

    let midi_class =
        MidiClass::new_with_names(&mut builder, &mut midi_class_state, midi_class_config);
    let midi_handler = MidiHandler::new(midi_class, channel);

    // create our vendor control interface
    {
        // we explicitely allocate an interface
        // note: we could set the subclass and protocol so that it's easier to
        // pick out the interface at the client side.

        let mut function_builder = builder.function(0xff, 0, 0);
        let mut interface = function_builder.interface();
        // we need to create this or the interface can't be found
        let _alternate = interface.alt_setting(0xff, 0, 0, None);
    }
    builder.handler(&mut vendor_handler);

    // build usb device driver and run it
    let mut usb = builder.build();
    join(usb.run(), midi_handler.run()).await;
}

struct VendorHandler {
    #[allow(unused)]
    vendor_interface: InterfaceNumber,
    channel: channel::Sender,
}

impl VendorHandler {
    fn filter_request(&self, request: &Request) -> bool {
        let accept = request.request_type == RequestType::Vendor
            && request.recipient == Recipient::Interface;
        //&& request.index != self.interface.0 as u16;

        if accept {
            defmt::debug!("accepted control request: {:?}", request);
        }
        else {
            defmt::debug!("rejected control request: {:?}", request);
        }

        accept
    }
}

impl Handler for VendorHandler {
    fn enabled(&mut self, enabled: bool) {
        if enabled {
            defmt::debug!("USB device enabled");
        }
        else {
            defmt::debug!("USB device disabled");
        }
    }

    fn reset(&mut self) {
        defmt::debug!("USB device reset");
    }

    fn addressed(&mut self, address: u8) {
        defmt::debug!("USB device address set: {:02x}", address);
    }

    fn configured(&mut self, configured: bool) {
        if configured {
            defmt::debug!("USB device configuration enabled");
        }
        else {
            defmt::debug!("USB device configuration disabled");
        }
    }

    fn suspended(&mut self, suspended: bool) {
        if suspended {
            defmt::debug!("USB bus entered suspended state");
        }
        else {
            defmt::debug!("USB bus left suspended state");
        }
    }

    fn set_alternate_setting(&mut self, interface: InterfaceNumber, alternate_setting: u8) {
        defmt::debug!(
            "USB device set alternate setting: interface={:02x}, alternate_setting={:02x}",
            interface.0,
            alternate_setting,
        );
    }

    fn control_in<'a>(
        &'a mut self,
        request: Request,
        _buffer: &'a mut [u8],
    ) -> Option<InResponse<'a>> {
        if self.filter_request(&request) {
            // todo
            Some(InResponse::Rejected)
        }
        else {
            None
        }
    }

    fn control_out(&mut self, request: Request, data: &[u8]) -> Option<OutResponse> {
        if self.filter_request(&request) {
            match postcard::from_bytes::<protocol::Message>(data) {
                Ok(message) => {
                    defmt::debug!("usb vendor message: {:?}", message);

                    if message.protocol_version != protocol::PROTOCOL_VERSION {
                        defmt::error!(
                            "protocol version mismatch: client={:04x}, device={:04x}",
                            message.protocol_version,
                            protocol::PROTOCOL_VERSION
                        );
                    }

                    match message.command {
                        protocol::Command::Reset => {
                            self.channel.try_send_command(channel::Command::Reset);
                        }
                        protocol::Command::Ping => {}
                        protocol::Command::ConfigureReferenceOscillator {
                            frequency,
                            duty_cycle,
                        } => {
                            self.channel.try_send_command(
                                channel::Command::ConfigureReferenceOscillator {
                                    frequency: frequency.map(Hertz),
                                    duty_cycle: duty_cycle
                                        .map(|duty_cycle| duty_cycle.clamp(0, 100)),
                                },
                            );
                        }
                        protocol::Command::DisableReferenceOscillator => {
                            self.channel
                                .try_send_command(channel::Command::DisableReferenceOscillator);
                        }
                        protocol::Command::SetPitchAdjust { value } => {
                            self.channel
                                .try_send_command(channel::Command::SetPitchAdjust { value });
                        }
                    }

                    Some(OutResponse::Accepted)
                }
                Err(error) => {
                    defmt::error!("invalid usb control data: {}", error);
                    Some(OutResponse::Rejected)
                }
            }
        }
        else {
            None
        }
    }
}

#[derive(defmt::Format)]
enum Error {
    EndpointError(embassy_usb::driver::EndpointError),
    Midi(#[defmt(Debug2Format)] midly::Error),
}

impl From<embassy_usb::driver::EndpointError> for Error {
    fn from(value: embassy_usb::driver::EndpointError) -> Self {
        Self::EndpointError(value)
    }
}

impl From<midly::Error> for Error {
    fn from(value: midly::Error) -> Self {
        Self::Midi(value)
    }
}

struct MidiHandler<'d, D>
where
    D: embassy_usb::driver::Driver<'d>,
{
    midi_class: MidiClass<'d, D>,
    channel: channel::Sender,
    usb_buffer: [u8; MAX_PACKET_SIZE],
    packet_reader: PacketReader,
}

impl<'d, D> MidiHandler<'d, D>
where
    D: embassy_usb::driver::Driver<'d>,
{
    fn new(midi_class: MidiClass<'d, D>, channel: channel::Sender) -> Self {
        let usb_buffer = [0u8; MAX_PACKET_SIZE as usize];

        Self {
            midi_class,
            channel,
            usb_buffer,
            packet_reader: Default::default(),
        }
    }

    async fn run(mut self)
    where
        D: embassy_usb::driver::Driver<'d>,
    {
        loop {
            self.midi_class.wait_connection().await;
            defmt::info!("MIDI connected");

            loop {
                if let Err(error) = self.handle_packet().await {
                    defmt::error!("usb endpoint error: {:?}", error);

                    self.channel.send_command(channel::Command::Reset).await;

                    break;
                }
            }
        }
    }

    async fn handle_packet(&mut self) -> Result<(), Error>
    where
        D: embassy_usb::driver::Driver<'d>,
    {
        let num_bytes = self
            .midi_class
            .read_packet(&mut self.usb_buffer[..])
            .await?;

        let mut packets = self.packet_reader.parse(&self.usb_buffer[..num_bytes]);

        while let Some(result) = packets.next() {
            match result {
                Ok(packet) => {
                    let sender = &mut self.channel;

                    defmt::trace!("midi live event: {:?}", defmt::Debug2Format(&packet.event));

                    match packet.event {
                        midly::live::LiveEvent::Midi { channel, message } => {
                            let _channel = channel.as_int();

                            match message {
                                midly::MidiMessage::NoteOff { key, vel } => {
                                    let _ = (key, vel);
                                    // todo
                                }
                                midly::MidiMessage::NoteOn { key, vel } => {
                                    let _ = (key, vel);
                                    // todo
                                }
                                midly::MidiMessage::Controller { controller, value } => {
                                    match controller.as_int() {
                                        midi::cc::VOLUME => {
                                            // todo
                                        }
                                        _ => {
                                            defmt::debug!(
                                                "midi unhandled controller: controller={=u8}, value={=u8}",
                                                controller.as_int(),
                                                value.as_int(),
                                            );
                                        }
                                    }
                                }
                                _ => {
                                    defmt::debug!(
                                        "midi unhandled midi message: {:?}",
                                        defmt::Debug2Format(&message)
                                    );
                                }
                            }
                        }
                        midly::live::LiveEvent::Common(event) => {
                            match event {
                                _ => {
                                    defmt::debug!(
                                        "midi unhandled common event: {:?}",
                                        defmt::Debug2Format(&event)
                                    );
                                }
                            }
                        }
                        midly::live::LiveEvent::Realtime(event) => {
                            match event {
                                midly::live::SystemRealtime::Reset
                                | midly::live::SystemRealtime::Stop => {
                                    sender.send_command(Command::Reset).await;
                                }
                                _ => {
                                    defmt::debug!(
                                        "midi unhandled realtime event: {:?}",
                                        defmt::Debug2Format(&event)
                                    );
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    defmt::error!("usb: failed to parse midi packet: {}", error);
                }
            }
        }

        Ok(())
    }
}
