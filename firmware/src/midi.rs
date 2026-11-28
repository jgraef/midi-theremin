use midly::live::LiveEvent;

pub const MIDI_PACKET_SIZE: usize = 4;

#[derive(Default)]
struct State {
    /// stores partially read packages
    partial_buffer: [u8; MIDI_PACKET_SIZE],

    /// how many bytes are in the buffer?
    partial_fill: usize,
    // buffer for assembling packets from fragmented packets
    //
    // note: we would need one per cable
    //
    // todo: too lazy to implement this correctly right now. would be nice to support sysex
    // messages. but more importantly we need to handle [0f, ff]. that's what get send if you send
    // a RESET 0xff. but the 0xf CIN is actually just verbatim bytes of a MIDI stream, so we have
    // to assemble the following midi packet (not in this case, but in general).

    // assembly_buffer: Vec<u8, 64>,
}

#[derive(Default)]
pub struct PacketReader {
    state: State,
}

impl PacketReader {
    pub fn parse<'a>(&'a mut self, data: &'a [u8]) -> PacketStream<'a> {
        PacketStream {
            state: &mut self.state,
            data,
        }
    }
}

pub struct PacketStream<'a> {
    state: &'a mut State,
    data: &'a [u8],
}

impl<'a> PacketStream<'a> {
    pub fn next(&mut self) -> Option<Result<Packet<'_>, UsbMidiParserError>> {
        if self.state.partial_fill > 0 {
            // the internal buffer used for incomplete packets has some data, so
            // we'll try to fill this buffer first

            // how many bytes can we take from the new data and shove into the
            // partial buffer to fill it?
            let n = self
                .data
                .len()
                .min(MIDI_PACKET_SIZE - self.state.partial_fill);

            // fill partial buffer. this might fill it completely or not.
            self.state.partial_buffer[self.state.partial_fill..].copy_from_slice(&self.data[..n]);
            self.state.partial_fill += n;

            // advance the data we're reading - accounting for what we pushed
            // into the internal buffer
            self.data = &self.data[n..];

            if self.state.partial_fill == MIDI_PACKET_SIZE {
                // if we were able to fill it we can parse this buffer
                self.state.partial_fill = 0;
                return parse_packet(&self.state.partial_buffer[..]);
            }

            // if we haven't returned at this point, we couldn't fill the
            // internal buffer from the supplied data. but that means we have
            // exhausted it and `self.data` is now empty.
            // this will cause the next check to return `Ok(None)`.
            debug_assert!(self.data.is_empty());
        }

        if self.data.is_empty() {
            // if the new data is empty we are done for now.
            None
        }
        else if self.data.len() < 4 {
            // the remaining amount of data is not a full usb midi packet, so we
            // have to buffer it.

            self.state.partial_buffer.copy_from_slice(self.data);
            self.state.partial_fill = self.data.len();
            self.data = &[];

            None
        }
        else {
            // there's at least one more full usb midi packet in the supplied
            // data
            let output = parse_packet(&self.data[..4]);
            self.data = &self.data[4..];
            output
        }
    }
}

fn parse_packet<'a>(data: &'a [u8]) -> Option<Result<Packet<'a>, UsbMidiParserError>> {
    let cable_number = data[0] >> 4;
    let code_index_number = data[0] & 0x0f;

    // we would like to filter fragmented messages here, but it really isn't
    // that easy. actually we should just reassemble messages. see comment
    // above.
    //
    // code_index_number != 0x4 && code_index_number != 0xf
    if cable_number == 0 {
        let event_result = LiveEvent::parse(&data[1..4]);

        match event_result {
            Ok(event) => {
                Some(Ok(Packet {
                    cable_number,
                    code_index_number,
                    event,
                }))
            }
            Err(error) => Some(Err(UsbMidiParserError::Midly(error))),
        }
    }
    else {
        defmt::debug!(
            "skipping packet: cable_number={=u8}, code_index_number={=u8:01x}, data={:02x}",
            cable_number,
            code_index_number,
            data
        );

        None
    }
}

#[derive(Clone, Copy)]
pub struct Packet<'a> {
    pub cable_number: u8,
    pub code_index_number: u8,
    pub event: LiveEvent<'a>,
}

pub enum UsbMidiParserError {
    Midly(midly::Error),
    Truncated,
}

impl From<midly::Error> for UsbMidiParserError {
    fn from(value: midly::Error) -> Self {
        Self::Midly(value)
    }
}

impl defmt::Format for UsbMidiParserError {
    fn format(&self, fmt: defmt::Formatter) {
        match self {
            UsbMidiParserError::Midly(error) => {
                defmt::write!(fmt, "{}", defmt::Debug2Format(error))
            }
            UsbMidiParserError::Truncated => defmt::write!(fmt, "Truncated"),
        }
    }
}

pub mod cc {
    // taken from https://docs.rs/beamer-core/latest/beamer_core/midi/cc/index.html

    /// Bank Select MSB (CC0).
    pub const BANK_SELECT: u8 = 0;
    /// Bank Select MSB (CC0) - explicit name.
    pub const BANK_SELECT_MSB: u8 = 0;
    /// Bank Select LSB (CC32).
    pub const BANK_SELECT_LSB: u8 = 32;
    /// Modulation Wheel (CC1).
    pub const MOD_WHEEL: u8 = 1;
    /// Breath Controller (CC2).
    pub const BREATH: u8 = 2;
    /// Volume (CC7).
    pub const VOLUME: u8 = 7;
    /// Pan (CC10).
    pub const PAN: u8 = 10;
    /// Expression (CC11).
    pub const EXPRESSION: u8 = 11;
    /// Sustain Pedal (CC64).
    pub const SUSTAIN_PEDAL: u8 = 64;
    /// Portamento (CC65).
    pub const PORTAMENTO: u8 = 65;
    /// Sostenuto Pedal (CC66).
    pub const SOSTENUTO: u8 = 66;
    /// Soft Pedal (CC67).
    pub const SOFT_PEDAL: u8 = 67;
    /// All Sound Off (CC120).
    pub const ALL_SOUND_OFF: u8 = 120;
    /// Reset All Controllers (CC121).
    pub const RESET_ALL_CONTROLLERS: u8 = 121;
    /// All Notes Off (CC123).
    pub const ALL_NOTES_OFF: u8 = 123;

    // =========================================================================
    // System Messages (VST3 SDK 3.8.0)
    // =========================================================================

    /// Poly Pressure (virtual CC 131) - per-note aftertouch via
    /// LegacyMIDICCOut.
    pub const POLY_PRESSURE: u8 = 131;
    /// MTC Quarter Frame (virtual CC 132).
    pub const QUARTER_FRAME: u8 = 132;
    /// Song Select (virtual CC 133).
    pub const SONG_SELECT: u8 = 133;
    /// Song Position Pointer (virtual CC 134).
    pub const SONG_POSITION: u8 = 134;
    /// Cable Select (virtual CC 135).
    pub const CABLE_SELECT: u8 = 135;
    /// Tune Request (virtual CC 136).
    pub const TUNE_REQUEST: u8 = 136;
    /// MIDI Clock Start (virtual CC 137).
    pub const CLOCK_START: u8 = 137;
    /// MIDI Clock Continue (virtual CC 138).
    pub const CLOCK_CONTINUE: u8 = 138;
    /// MIDI Clock Stop (virtual CC 139).
    pub const CLOCK_STOP: u8 = 139;
    /// Active Sensing (virtual CC 140).
    pub const ACTIVE_SENSING: u8 = 140;

    // =========================================================================
    // RPN/NRPN Controllers
    // =========================================================================

    /// Data Entry MSB (CC6) - Value for RPN/NRPN.
    pub const DATA_ENTRY_MSB: u8 = 6;
    /// Data Entry LSB (CC38) - Fine value for RPN/NRPN.
    pub const DATA_ENTRY_LSB: u8 = 38;
    /// Data Increment (CC96) - Increment RPN/NRPN value.
    pub const DATA_INCREMENT: u8 = 96;
    /// Data Decrement (CC97) - Decrement RPN/NRPN value.
    pub const DATA_DECREMENT: u8 = 97;
    /// NRPN LSB (CC98) - Non-Registered Parameter Number LSB.
    pub const NRPN_LSB: u8 = 98;
    /// NRPN MSB (CC99) - Non-Registered Parameter Number MSB.
    pub const NRPN_MSB: u8 = 99;
    /// RPN LSB (CC100) - Registered Parameter Number LSB.
    pub const RPN_LSB: u8 = 100;
    /// RPN MSB (CC101) - Registered Parameter Number MSB.
    pub const RPN_MSB: u8 = 101;
}
