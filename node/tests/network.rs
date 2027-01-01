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

/// Some customers have 65,536 networks of IPv6.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_network_has_only_some_of_the_places() {
    let (_node, port) = start(true).await;
    let mut held = Vec::new();
    for number in 0..85 {
        let visitor = format!("2001:db8:1:{}::1", number / 17);
        held.extend(connect(port, Some(&visitor)).await);
    }
    assert_eq!(held.len(), 80);
    assert!(connect(port, Some("2001:db8:2::1")).await.is_some());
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

/// One of them must not be able to send all the others away.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_banned_for_an_address_that_many_share() {
    for behind_proxy in [false, true] {
        let (_node, port) = start(behind_proxy).await;
        let (mut socket, _) = connect(port, None).await.unwrap();
        send(&mut socket, b"nonsense".to_vec()).await;
        let end = timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap();
        assert!(!matches!(end, Some(Ok(Frame::Binary(_)))), "{end:?}");
        assert!(connect(port, None).await.is_some());
    }
}

/// Whoever asks for a lot is heard more slowly, and everybody else as quickly as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_flood_from_one_address_does_not_hold_up_others() {
    let (_node, port) = start(true).await;
    let introduce = |visitor: &'static str, node| async move {
        let (mut socket, mut hello) = connect(port, Some(visitor)).await.unwrap();
        hello.node = [node; 16];
        send(&mut socket, Message::Hello(hello).encode()).await;
        socket
    };
    let (mut flood, mut answers) = introduce("203.0.113.1", 1).await.split();
    tokio::spawn(async move { while let Some(Ok(_)) = answers.next().await {} });
    let handled = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = handled.clone();
    tokio::spawn(async move {
        let offer = Message::HaveTransactions((0..1_000u32).map(id).collect()).encode();
        while flood
            .send(Frame::Binary(offer.clone().into()))
            .await
            .is_ok()
        {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let handled = || handled.load(std::sync::atomic::Ordering::Relaxed);
    let second = Duration::from_secs(1);
    tokio::time::sleep(second).await;
    let at_first = handled();
    tokio::time::sleep(second * 2).await;
    let before = handled();
    tokio::time::sleep(second).await;
    let later = handled() - before;
    assert!(later < at_first / 2, "{at_first}, later {later}");

    let mut other = introduce("203.0.113.2", 2).await;
    let ping = Frame::Binary(Message::Ping.encode().into());
    other.send(ping).await.unwrap();
    let answer = async {
        while let Some(Ok(Frame::Binary(bytes))) = other.next().await {
            if matches!(Message::decode(&bytes), Some(Message::Pong)) {
                return true;
            }
        }
        false
    };
    assert_eq!(timeout(second, answer).await, Ok(true));
}

fn id(number: u32) -> [u8; 32] {
    let mut id = [0; 32];
    id[..4].copy_from_slice(&number.to_le_bytes());
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ban_covers_the_whole_64_of_an_ipv6_address() {
    let (_node, port) = start(true).await;
    let (mut socket, _) = connect(port, Some("2001:db8::1")).await.unwrap();
    let (mut second, _) = connect(port, Some("2001:db8::3")).await.unwrap();
    let (mut other, _) = connect(port, Some("2001:db8:0:1::2")).await.unwrap();
    send(&mut socket, b"nonsense".to_vec()).await;
    // Also for connections that are open already
    let end = timeout(Duration::from_secs(2), async {
        while let Some(Ok(frame)) = second.next().await {
            if matches!(frame, Frame::Close(_)) {
                break;
            }
        }
    });
    assert!(end.await.is_ok(), "the other connection goes on");
    let goes_on = timeout(Duration::from_millis(300), async {
        while let Some(Ok(_)) = other.next().await {}
    });
    assert!(goes_on.await.is_err());
    assert!(connect(port, Some("2001:db8::2")).await.is_none());
    assert!(connect(port, Some("2001:db8:0:1::1")).await.is_some());
}
