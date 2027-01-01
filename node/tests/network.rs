//! The real network task of a node, with connections on this machine.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use kisi_core::{
    Address, ChainSpec, Genesis, Rules, block::Header, consensus::Certificate, crypto::SecretKey,
};
use kisi_net::{Hello, Message};
use kisinode::{Node, SharedNode, Store, network};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message as Frame, client::IntoClientRequest},
};

/// Names the address of visitors in these tests, as a proxy would.
const HEADER: &str = "x-real-ip";

fn spec() -> ChainSpec {
    let genesis = Genesis {
        chain_id: 1,
        start_time: 1_800_000_000,
        rules: Rules::default(),
        community_pool: Address::from_bytes([0xcc; 20]),
        validators: vec![SecretKey::ml_dsa_44(&[0xaa; 32]).public_key()],
        balances: vec![],
        nonces: vec![],
    };
    ChainSpec::new(genesis, vec![]).unwrap()
}

/// Starts the network of a node, and returns its port.
async fn start(behind_proxy: bool) -> (SharedNode, u16) {
    let node = Node::with_store(spec(), Store::in_memory().unwrap()).unwrap();
    let node = SharedNode::new(node);
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let config = network::Config {
        listen: Some(([127, 0, 0, 1], port).into()),
        proxy_header: behind_proxy.then(|| HEADER.parse().unwrap()),
        ..Default::default()
    };
    tokio::spawn(network::run(node.clone(), config));
    tokio::time::sleep(Duration::from_millis(300)).await;
    (node, port)
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// `None` if the node does not want the connection.
async fn connect(port: u16, visitor: Option<&str>) -> Option<(Socket, Hello)> {
    let mut request = format!("ws://127.0.0.1:{port}")
        .into_client_request()
        .unwrap();
    if let Some(visitor) = visitor {
        request
            .headers_mut()
            .insert(HEADER, visitor.parse().unwrap());
    }
    let connecting = async {
        let (mut socket, _) = connect_async(request).await.ok()?;
        let Some(Ok(Frame::Binary(bytes))) = socket.next().await else {
            return None;
        };
        match Message::decode(&bytes) {
            Some(Message::Hello(hello)) => Some((socket, hello)),
            _ => None,
        }
    };
    timeout(Duration::from_secs(5), connecting).await.ok()?
}

async fn send(socket: &mut Socket, bytes: Vec<u8>) {
    socket.send(Frame::Binary(bytes.into())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_height_that_cannot_exist_ends_the_connection_and_nothing_else() {
    // Behind a proxy, so that the ban for this does not affect the next connection
    let (node, port) = start(true).await;
    let (mut socket, mut hello) = connect(port, Some("203.0.113.1")).await.unwrap();
    hello.node = [9; 16];
    let mut header: Header = node.lock().tip().clone();
    (header.height, header.slot) = (u64::MAX, 0);
    let certificate = Certificate {
        slot: 0,
        signatures: vec![],
    };
    hello.tip = Some((header, certificate));
    send(&mut socket, Message::Hello(hello).encode()).await;
    let next = connect(port, Some("203.0.113.2")).await;
    assert!(next.is_some(), "the node has stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_address_has_only_some_of_the_places() {
    let (_node, port) = start(true).await;
    // The same /64, and the same address at the end of a list
    for (first, more, other) in [
        ("203.0.113.1", "198.51.100.1, 203.0.113.1", "203.0.113.2"),
        ("2001:db8::1", "2001:db8::2", "2001:db8:0:1::1"),
    ] {
        let mut held = Vec::new();
        for _ in 0..20 {
            held.push(connect(port, Some(first)).await.expect("there is room"));
        }
        assert!(connect(port, Some(more)).await.is_none(), "{more}");
        assert!(connect(port, Some(other)).await.is_some(), "{other}");
        // A place becomes free again
        held.pop();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(connect(port, Some(first)).await.is_some());
    }
}

/// Without a proxy, they may be many behind one router.
#[tokio::test(flavor = "multi_thread")]
async fn addresses_of_the_own_network_are_not_limited() {
    for behind_proxy in [false, true] {
        // A proxy that names nobody leaves nothing to count
        let (_node, port) = start(behind_proxy).await;
        let mut held = Vec::new();
        for _ in 0..25 {
            held.push(connect(port, None).await.expect("there is room"));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ban_covers_the_whole_64_of_an_ipv6_address() {
    let (_node, port) = start(true).await;
    let (mut socket, _) = connect(port, Some("2001:db8::1")).await.unwrap();
    send(&mut socket, b"nonsense".to_vec()).await;
    assert!(connect(port, Some("2001:db8::2")).await.is_none());
    assert!(connect(port, Some("2001:db8:0:1::1")).await.is_some());
}
