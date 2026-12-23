mod channel;
pub mod info;

use defmt::{
    Format,
    unwrap,
};
use embassy_executor::Spawner;
use embassy_futures::{
    join::join,
    select::{
        Either,
        select,
    },
};
use embassy_stm32::{
    Peri,
    bind_interrupts,
    peripherals::{
        PA11,
        PA12,
        USB_OTG_FS,
    },
    uid::uid_hex,
    usb::{
        Driver,
        InterruptHandler,
    },
};
use embassy_usb::{
    Builder,
    Handler,
    class::midi::{
        MidiPacket,
        MidiPacketError,
        MidiPacketReader,
        device::{
            MidiClass,
            MidiClassConfig,
            MidiClassState,
        },
    },
    control::{
        InResponse,
        OutResponse,
        Recipient,
        Request,
        RequestType,
    },
    driver::EndpointError,
    types::InterfaceNumber,
};
use heapless::{
    CapacityError,
    Vec,
};
use midly::live::LiveEvent;

use crate::usb::channel::Channel;
pub use crate::usb::channel::{
    DeviceMessage,
    HostMessage,
    UsbProxy,
};

pub const MAX_PACKET_SIZE: usize = 0x40;
const EP_OUT_BUFFER_SIZE: usize = 0x100;
const DESCRIPTOR_BUFFER_SIZE: usize = 0x100;
const CONTROL_BUF_SIZE: usize = 0x40;
const CABLE_NUMBER: u8 = 0;

#[allow(non_snake_case)]
pub struct Peripherals {
    pub USB_OTG_FS: Peri<'static, USB_OTG_FS>,
    pub PA12: Peri<'static, PA12>,
    pub PA11: Peri<'static, PA11>,
}

bind_interrupts!(struct Irqs {
    OTG_FS => InterruptHandler<USB_OTG_FS>;
});

pub fn initialize(spawner: Spawner, peripherals: Peripherals) -> UsbProxy {
    // create channels
    let (channel, usb_proxy) = channel::new();

    spawner.spawn(unwrap!(run(channel, peripherals)));

    usb_proxy
}

#[embassy_executor::task]
async fn run(channel: Channel, peripherals: Peripherals) {
    let mut ep_out_buffer = [0u8; EP_OUT_BUFFER_SIZE];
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
    config.serial_number = Some(uid_hex());

    // buffers
    let mut config_descriptor = [0; DESCRIPTOR_BUFFER_SIZE];
    let mut bos_descriptor = [0; DESCRIPTOR_BUFFER_SIZE];
    let mut msos_descriptor = [0; DESCRIPTOR_BUFFER_SIZE];
    let mut control_buf = [0; CONTROL_BUF_SIZE];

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
    midi_class_config.n_in_jacks = 1;
    midi_class_config.max_packet_size = defmt::unwrap!(MAX_PACKET_SIZE.try_into());
    midi_class_config.interface_name = Some(info::PRODUCT_NAME);

    let midi_class =
        MidiClass::new_with_names(&mut builder, &mut midi_class_state, midi_class_config);
    let midi_handler = MidiHandler::new(midi_class, CABLE_NUMBER, channel);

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

    // build usb device driver
    let mut usb = builder.build();

    // run handlers
    join(usb.run(), midi_handler.run()).await;
}

struct VendorHandler {
    #[allow(unused)]
    vendor_interface: InterfaceNumber,
    channel: Channel,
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

                    self.channel
                        .try_send_command(channel::HostMessage::Vendor(message.command));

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
    channel: Channel,
    cable_number: u8,
    buffer: [u8; MAX_PACKET_SIZE],
}

impl<'d, D> MidiHandler<'d, D>
where
    D: embassy_usb::driver::Driver<'d>,
{
    fn new(midi_class: MidiClass<'d, D>, cable_number: u8, channel: Channel) -> Self {
        let buffer = [0u8; MAX_PACKET_SIZE as usize];

        Self {
            midi_class,
            channel,
            cable_number,
            buffer,
        }
    }

    async fn run(mut self)
    where
        D: embassy_usb::driver::Driver<'d>,
    {
        loop {
            self.midi_class.wait_connection().await;
            defmt::info!("MIDI connected");

            // enable theremin's MIDI output
            self.channel
                .send_command(channel::HostMessage::EnableMidi { enable: true })
                .await;

            loop {
                if let Err(error) = self.handle_connection().await {
                    defmt::error!("usb endpoint error: {:?}", error);

                    // reset theremin state
                    self.channel.send_command(channel::HostMessage::Reset).await;

                    break;
                }
            }
        }
    }

    async fn handle_connection(&mut self) -> Result<(), Error> {
        match select(
            self.midi_class.read_packet(&mut self.buffer[..]),
            self.channel.receive(),
        )
        .await
        {
            Either::First(result) => {
                let num_bytes = result?;
                let data = &self.buffer[..num_bytes];

                match MidiPacketReader::new(data) {
                    Ok(mut packet_reader) => {
                        while let Some(packet) = packet_reader.next() {
                            if packet.cable_number() == self.cable_number {
                                match LiveEvent::parse(packet.event()) {
                                    Ok(event) => {
                                        defmt::trace!(
                                            "midi live event: {:?}",
                                            defmt::Debug2Format(&event)
                                        );

                                        let event = event.to_static();

                                        self.channel
                                            .send_command(channel::HostMessage::Midi { event })
                                            .await;
                                    }
                                    Err(error) => {
                                        defmt::error!(
                                            "usb: failed to parse midi packet: {}",
                                            defmt::Debug2Format(&error)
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

            Either::Second(message) => {
                match message {
                    DeviceMessage::Midi { event } => {
                        if let Err(error) = self.send_midi_event(event).await {
                            defmt::error!("usb: failed to write packet: {}", error);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    pub async fn send_midi_event(&mut self, event: LiveEvent<'_>) -> Result<(), PacketError> {
        let mut event_buffer = EventBuffer::default();
        event.write(&mut event_buffer)?;

        let (packet, _length) = MidiPacket::try_encode(self.cable_number, event_buffer.bytes())?;
        self.midi_class.write_packet(packet.as_bytes()).await?;

        Ok(())
    }
}

#[derive(Default)]
struct EventBuffer {
    buffer: Vec<u8, 8>,
}

impl EventBuffer {
    pub fn bytes(&self) -> &[u8] {
        &self.buffer
    }
}

/*impl<'a> PacketWriter<'a> {
    pub fn flush(mut self) -> Result<(), PacketError> {
        let (packet, _) = MidiPacket::try_encode(self.cable_number, &self.buffer)?;

        //defmt::debug!("sending MIDI: {=[u8]:02x}",
        // packet.as_bytes().as_slice());

        let mut buffer = [0; 16];
        let mut packet_writer = MidiPacketWriter::new(&mut buffer);
        packet_writer.write(packet)?;

        let data = packet_writer.into_buf();

        Ok(())
    }

    pub fn write_and_flush(mut self, event: LiveEvent<'_>) -> Result<(), PacketError> {
        event.write(&mut self)?;
        self.flush()?;
        Ok(())
    }
}*/

impl midly::io::Write for EventBuffer {
    type Error = PacketError;
    type Seekable = midly::io::NotSeekable<Self>;

    fn write(&mut self, event: &[u8]) -> midly::io::WriteResult<Self> {
        self.buffer
            .extend_from_slice(event)
            .map_err(PacketError::Buffer)
    }

    fn invalid_input(msg: &'static str) -> Self::Error {
        PacketError::Midly(msg)
    }
}

#[derive(Format)]
pub enum PacketError {
    Usb(MidiPacketError),
    Midly(&'static str),
    Buffer(CapacityError),
    Endpoint(EndpointError),
}

impl From<MidiPacketError> for PacketError {
    fn from(value: MidiPacketError) -> Self {
        Self::Usb(value)
    }
}

impl From<EndpointError> for PacketError {
    fn from(value: EndpointError) -> Self {
        Self::Endpoint(value)
    }
}
