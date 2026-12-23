//! Two native peers, as between an Android node and a server.

use std::time::Duration;

use bytes::BytesMut;
use kisi_spike_webrtc::{BLOCK_LEN, Peer, echo, receive};
use webrtc::data_channel::DataChannelEvent;

#[tokio::test(flavor = "multi_thread")]
async fn blocks_arrive_intact_and_in_order() {
    let exchange = async {
        let mut alice = Peer::new("127.0.0.1:0").await.unwrap();
        let mut bob = Peer::new("127.0.0.1:0").await.unwrap();
        let (channel, offer) = alice.offer().await.unwrap();
        let answer = bob.answer(&offer).await.unwrap();
        alice.accept_answer(&answer).await.unwrap();
        tokio::spawn(async move { echo(bob.incoming_channel().await.unwrap()).await });

        while !matches!(channel.poll().await, Some(DataChannelEvent::OnOpen)) {}
        let block = |i: usize| -> Vec<u8> {
            (0..BLOCK_LEN)
                .map(|n| (n * 31 + n / 251 + i * 7) as u8)
                .collect()
        };
        for i in 0..20 {
            channel
                .send(BytesMut::from(block(i).as_slice()))
                .await
                .unwrap();
        }
        for i in 0..20 {
            assert!(receive(&channel).await.unwrap() == block(i), "block {i}");
        }
        alice.close().await.unwrap();
    };
    tokio::time::timeout(Duration::from_secs(30), exchange)
        .await
        .expect("timed out");
}
