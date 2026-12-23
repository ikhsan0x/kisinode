//! Echo peer for a browser. Reads an SDP offer as one line of JSON from stdin,
//! prints the answer the same way, then echoes until the channel closes.

use anyhow::{Context, Result};
use kisi_spike_webrtc::{Peer, echo};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let offer = lines.next_line().await?.context("no offer on stdin")?;

    let mut peer = Peer::new("0.0.0.0:0").await?;
    println!("{}", peer.answer(&offer).await?);

    let channel = peer.incoming_channel().await?;
    let (messages, bytes) = echo(channel).await?;
    println!("echoed {messages} messages, {bytes} bytes");
    peer.close().await
}
