use std::fmt::Debug;

use midly::live::LiveEvent;

use crate::util::midi::{
    Error,
    Options,
    PortSelector,
};

pub struct MidiOutput {
    connection: Option<midir::MidiOutputConnection>,
    buffer: Vec<u8>,
}

impl MidiOutput {
    pub fn open(
        mut port_selector: impl PortSelector,
        options: Options<'_>,
    ) -> Result<MidiOutput, Error> {
        let midi_output = midir::MidiOutput::new(options.client_name)?;

        let ports = midi_output.ports();
        let mut selected = None;

        for (i, port) in ports.iter().enumerate() {
            let id = port.id();
            let name = midi_output.port_name(&port)?;

            if port_selector.select(&id, &name) {
                tracing::debug!(i, id, %name, "found MIDI output port");
                selected = Some(i);
            }
        }

        let selected = selected.ok_or_else(|| Error::PortNotFound)?;

        let connection = midi_output.connect(&ports[selected], options.port_name)?;

        Ok(Self {
            connection: Some(connection),
            buffer: vec![],
        })
    }

    pub fn send(&mut self, event: LiveEvent<'_>) -> Result<(), Error> {
        tracing::debug!(?event, "sending");

        self.buffer.clear();
        event
            .write(&mut self.buffer)
            .map_err(|message| Error::Encode(message))?;

        self.buffer.resize(4, 0);
        tracing::debug!(?self.buffer);

        // todo: this should probably be done by a background thread.
        self.connection.as_mut().unwrap().send(&self.buffer)?;

        Ok(())
    }
}

impl Drop for MidiOutput {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.close();
        }
    }
}

impl Debug for MidiOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MidiOutput").finish_non_exhaustive()
    }
}
