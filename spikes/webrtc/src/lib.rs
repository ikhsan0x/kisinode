//! Phase 0b risk check, not production code.
//!
//! A minimal native peer. Signaling is one offer and one answer that already
//! contain every ICE candidate, so any channel that carries text will do.

use std::sync::Arc;

use anyhow::{Context, Result};
use bytes::{Bytes, BytesMut};
use rtc::peer_connection::configuration::setting_engine::SctpMaxMessageSize;
use tokio::sync::mpsc;
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent},
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCIceGatheringState,
        RTCSessionDescription, SettingEngineBuilder,
    },
};

/// Largest block from docs/PLAN.md.
pub const BLOCK_LEN: usize = 100_000;

/// The crate defaults to 64 KiB, less than one block. Chromium also uses 256 KiB,
/// which is the most this crate allows.
const MAX_MESSAGE_LEN: u32 = 256 * 1024;

struct Handler {
    gathered: mpsc::Sender<()>,
    channels: mpsc::Sender<Arc<dyn DataChannel>>,
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_gathering_state_change(&self, state: RTCIceGatheringState) {
        if state == RTCIceGatheringState::Complete {
            let _ = self.gathered.try_send(());
        }
    }

    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        let _ = self.channels.send(channel).await;
    }
}

/// One side of a connection.
pub struct Peer {
    connection: Box<dyn PeerConnection>,
    gathered: mpsc::Receiver<()>,
    channels: mpsc::Receiver<Arc<dyn DataChannel>>,
}

impl Peer {
    /// `bind` is the local UDP address, for example `0.0.0.0:0`.
    pub async fn new(bind: &str) -> Result<Self> {
        let (gathered_tx, gathered) = mpsc::channel(1);
        let (channels_tx, channels) = mpsc::channel(4);
        let settings = SettingEngineBuilder::new()
            .with_sctp_max_message_size(SctpMaxMessageSize::Bounded(MAX_MESSAGE_LEN))
            .build();
        let connection = PeerConnectionBuilder::new()
            .with_setting_engine(settings)
            .with_handler(Arc::new(Handler {
                gathered: gathered_tx,
                channels: channels_tx,
            }))
            .with_udp_addrs(vec![bind.to_owned()])
            .build()
            .await?;
        Ok(Self {
            connection: Box::new(connection),
            gathered,
            channels,
        })
    }

    /// Opens a channel and returns it with the offer to send to the other side.
    pub async fn offer(&mut self) -> Result<(Arc<dyn DataChannel>, String)> {
        let channel = self.connection.create_data_channel("kisi", None).await?;
        let offer = self.connection.create_offer(None).await?;
        self.connection.set_local_description(offer).await?;
        Ok((channel, self.local_description().await?))
    }

    /// Accepts an offer and returns the answer to send back.
    pub async fn answer(&mut self, offer: &str) -> Result<String> {
        let offer: RTCSessionDescription = serde_json::from_str(offer)?;
        self.connection.set_remote_description(offer).await?;
        let answer = self.connection.create_answer(None).await?;
        self.connection.set_local_description(answer).await?;
        self.local_description().await
    }

    pub async fn accept_answer(&mut self, answer: &str) -> Result<()> {
        let answer: RTCSessionDescription = serde_json::from_str(answer)?;
        self.connection.set_remote_description(answer).await?;
        Ok(())
    }

    /// Waits for the channel that the other side opened.
    pub async fn incoming_channel(&mut self) -> Result<Arc<dyn DataChannel>> {
        self.channels.recv().await.context("connection closed")
    }

    pub async fn close(&self) -> Result<()> {
        self.connection.close().await?;
        Ok(())
    }

    async fn local_description(&mut self) -> Result<String> {
        self.gathered.recv().await.context("gathering stopped")?;
        let description = self.connection.local_description().await;
        Ok(serde_json::to_string(
            &description.context("no local description")?,
        )?)
    }
}

/// Next binary message, or `None` once the channel is closed.
pub async fn receive(channel: &Arc<dyn DataChannel>) -> Option<Bytes> {
    while let Some(event) = channel.poll().await {
        match event {
            DataChannelEvent::OnMessage(message) => return Some(message.data.freeze()),
            DataChannelEvent::OnClose => return None,
            _ => {}
        }
    }
    None
}

/// Sends every message back unchanged until the channel closes. Returns the
/// number of messages and bytes received.
pub async fn echo(channel: Arc<dyn DataChannel>) -> Result<(usize, usize)> {
    let (mut messages, mut bytes) = (0, 0);
    while let Some(data) = receive(&channel).await {
        messages += 1;
        bytes += data.len();
        channel.send(BytesMut::from(data)).await?;
    }
    Ok((messages, bytes))
}
