use std::fmt::Debug;

use midly::live::LiveEvent;
use tokio::sync::mpsc;

use crate::util::midi::{
    Error,
    Options,
    PortSelector,
};

pub struct MidiInput {
    connection: Option<midir::MidiInputConnection<StreamHandler>>,
    receiver: mpsc::Receiver<Result<LiveEvent<'static>, Error>>,
}

impl MidiInput {
    pub fn open(
        mut port_selector: impl PortSelector,
        options: Options<'_>,
    ) -> Result<MidiInput, Error> {
        let midi_input = midir::MidiInput::new(options.client_name)?;

        let ports = midi_input.ports();
        let mut selected = None;

        for (i, port) in ports.iter().enumerate() {
            let id = port.id();
            let name = midi_input.port_name(&port)?;

            if port_selector.select(&id, &name) {
                tracing::debug!(i, id, %name, "found MIDI input port");
                selected = Some(i);
            }
        }

        let selected = selected.ok_or_else(|| Error::PortNotFound)?;

        let (sender, receiver) = mpsc::channel(1024);

        let connection = midi_input.connect(
            &ports[selected],
            options.port_name,
            |timestamp, midi_data, stream_handler| stream_handler.on_data(timestamp, midi_data),
            StreamHandler { sender },
        )?;

        Ok(Self {
            connection: Some(connection),
            receiver,
        })
    }

    pub async fn receive(&mut self) -> Result<LiveEvent<'static>, Error> {
        self.receiver.recv().await.unwrap()
    }
}

impl Drop for MidiInput {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            tracing::debug!("closing MidiInputConnection");
            connection.close();
        }
    }
}

impl Debug for MidiInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MidiInput").finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct StreamHandler {
    sender: mpsc::Sender<Result<LiveEvent<'static>, Error>>,
}

impl StreamHandler {
    fn on_data(&mut self, _timestamp: u64, midi_data: &[u8]) {
        let result = LiveEvent::parse(midi_data)
            .map(|event| event.to_static())
            .map_err(Error::Decode);

        if let Err(error) = self.sender.try_send(result) {
            // todo: we think this should only happen if the queue is full. in
            // that case we're just out of luck. but this can't happen for
            // closed channels as that would also close the connection.
            tracing::warn!(%error);
        }
    }
}
