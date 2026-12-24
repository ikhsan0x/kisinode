//! Simulates whole networks in memory. Time is a number, delays come from a
//! seed, and nothing touches a socket, so every run is exactly the same.

use std::{collections::BTreeMap, sync::OnceLock};

use kisi_chain::{ChainView, Node, RecentStore, Storage};
use kisi_core::{
    Action, Address, Amount, Genesis, Rules, Transaction, TransactionBody,
    block::Block,
    crypto::{Domain, SecretKey, sha3_256},
    wallet::{Account, SeedPhrase},
};
use kisi_net::{DisconnectReason, Engine, Hello, Message, NewBlock, Output, PeerId};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const START: u64 = 1_800_000_000;
/// Raise these for a thorough search after changing the protocol.
const CHAOS_ROUNDS: u8 = 8;
const FUZZ_ROUNDS: u64 = 3_000;

/// Kept, because deriving a key takes a few milliseconds.
fn account(index: usize) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let accounts = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[0; 32]);
        (0..10).map(|i| Account::new(&phrase, i, 0)).collect()
    });
    &accounts[index]
}

fn validator() -> SecretKey {
    SecretKey::ml_dsa_44(&[0xaa; 32])
}

fn genesis() -> Genesis {
    Genesis {
        chain_id: 1,
        start_time: START,
        rules: Rules::default(),
        community_pool: Address::from_bytes([0xcc; 20]),
        validators: vec![validator().public_key()],
        balances: (0..4)
            .map(|i| (account(i).address(), "1000".parse().unwrap()))
            .collect(),
    }
}

fn transfer(sender: usize, nonce: u64, randomness: u8) -> Transaction {
    let sender = account(sender);
    let body = TransactionBody {
        chain_id: 1,
        nonce,
        sender: sender.address(),
        gas_limit: 2_000_000,
        max_fee_per_gas: Amount::from_units(10_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Call {
            to: account(9).address(),
            value: Amount::from_units(1),
            input: Vec::new(),
        },
    };
    sender.sign(body, nonce == 0, &[randomness; 32])
}

/// A node that forgets all but its newest blocks.
fn new_node(max_blocks: usize) -> Node<RecentStore> {
    let store = RecentStore::new(account(1).address(), max_blocks);
    Node::with_store(genesis(), store).unwrap()
}

struct Member {
    node: Node<RecentStore>,
    engine: Engine,
    /// Other end of every open connection.
    links: BTreeMap<PeerId, (usize, PeerId)>,
    disconnects: Vec<DisconnectReason>,
}

enum Event {
    Message(PeerId, Vec<u8>),
    Closed(PeerId),
}

/// All nodes of a network and the messages between them.
struct Network {
    now: u64,
    members: Vec<Member>,
    /// Sorted by arrival time, then by order of sending.
    queue: BTreeMap<(u64, u64), (usize, Event)>,
    /// When the last message on a connection arrives. Keeps them in order.
    arrivals: BTreeMap<(usize, PeerId), u64>,
    counter: u64,
    seed: u8,
    /// How often each kind of message was sent, and how many bytes in total.
    sent: BTreeMap<&'static str, usize>,
    bytes: usize,
}

impl Network {
    fn new(size: usize, seed: u8) -> Self {
        let mut network = Self {
            now: 0,
            members: Vec::new(),
            queue: BTreeMap::new(),
            arrivals: BTreeMap::new(),
            counter: 0,
            seed,
            sent: BTreeMap::new(),
            bytes: 0,
        };
        (0..size).for_each(|_| network.join());
        network
    }

    fn join(&mut self) {
        self.join_as(new_node(usize::MAX));
    }

    fn join_as(&mut self, mut node: Node<RecentStore>) {
        let id = [self.members.len() as u8 + 1; 16];
        let engine = Engine::new(id, &ChainView::at(&mut node, START));
        self.members.push(Member {
            node,
            engine,
            links: BTreeMap::new(),
            disconnects: Vec::new(),
        });
    }

    /// Deterministic number below `limit`.
    fn random(&mut self, limit: u64) -> u64 {
        self.counter += 1;
        let hash = sha3_256(&[&[self.seed], &self.counter.to_le_bytes()]);
        u64::from_le_bytes(*hash.first_chunk().unwrap()) % limit
    }

    fn unix(&self) -> u64 {
        START + self.now / 1_000
    }

    fn connect(&mut self, a: usize, b: usize) {
        self.counter += 2;
        let (id_a, id_b) = (self.counter, self.counter + 1);
        self.counter += 2;
        self.members[a].links.insert(id_a, (b, id_b));
        self.members[b].links.insert(id_b, (a, id_a));
        for (member, id, outgoing) in [(a, id_a, true), (b, id_b, false)] {
            let output = self.with(member, |engine, chain, now| {
                engine.connected(id, outgoing, chain, now)
            });
            self.carry_out(member, output);
        }
    }

    /// Cuts the connection between two nodes, as when a cable is pulled.
    fn cut(&mut self, a: usize, b: usize) {
        let ids: Vec<PeerId> = self.members[a]
            .links
            .iter()
            .filter(|(_, (other, _))| *other == b)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.close(a, id);
            self.deliver(a, Event::Closed(id));
        }
    }

    fn close(&mut self, member: usize, id: PeerId) {
        if let Some((other, other_id)) = self.members[member].links.remove(&id) {
            let event = Event::Closed(other_id);
            self.enqueue(other, other_id, event);
        }
    }

    fn enqueue(&mut self, to: usize, id: PeerId, event: Event) {
        let delay = 20 + self.random(180);
        let earliest = self.arrivals.get(&(to, id)).copied().unwrap_or(0);
        let arrival = (self.now + delay).max(earliest + 1);
        self.arrivals.insert((to, id), arrival);
        self.counter += 1;
        self.queue.insert((arrival, self.counter), (to, event));
    }

    fn with<T>(
        &mut self,
        member: usize,
        action: impl FnOnce(&mut Engine, &mut ChainView<'_, RecentStore>, u64) -> anyhow::Result<T>,
    ) -> T {
        let (now, unix) = (self.now, self.unix());
        let member = &mut self.members[member];
        let mut chain = ChainView::at(&mut member.node, unix);
        action(&mut member.engine, &mut chain, now).unwrap()
    }

    fn carry_out(&mut self, member: usize, output: Vec<Output>) {
        for action in output {
            match action {
                Output::Send(id, message) => {
                    if let Some(&(to, to_id)) = self.members[member].links.get(&id) {
                        let bytes = message.encode();
                        self.bytes += bytes.len();
                        *self.sent.entry(name(&message)).or_default() += 1;
                        self.enqueue(to, to_id, Event::Message(to_id, bytes));
                    }
                }
                Output::Disconnect(id, reason) => {
                    self.members[member].disconnects.push(reason);
                    self.close(member, id);
                }
            }
        }
    }

    fn deliver(&mut self, member: usize, event: Event) {
        let output = match event {
            Event::Message(id, bytes) => {
                if !self.members[member].links.contains_key(&id) {
                    return;
                }
                self.with(member, |engine, chain, now| {
                    engine.received(id, &bytes, chain, now)
                })
            }
            Event::Closed(id) => {
                self.members[member].links.remove(&id);
                self.with(member, |engine, chain, now| {
                    engine.disconnected(id, chain, now)
                })
            }
        };
        self.carry_out(member, output);
    }

    /// Lets time pass. Member 0 is the validator and produces blocks.
    fn run(&mut self, milliseconds: u64) {
        let end = self.now + milliseconds;
        while self.now < end {
            let next_tick = (self.now / 100 + 1) * 100;
            while let Some(entry) = self.queue.first_entry() {
                if entry.key().0 > next_tick {
                    break;
                }
                let ((arrival, _), (member, event)) = entry.remove_entry();
                self.now = self.now.max(arrival);
                self.deliver(member, event);
            }
            self.now = next_tick;
            if next_tick.is_multiple_of(6_000) {
                self.produce();
            }
            for member in 0..self.members.len() {
                let output = self.with(member, |engine, chain, now| engine.tick(chain, now));
                self.carry_out(member, output);
            }
        }
    }

    fn produce(&mut self) {
        let slot = self.now / 6_000;
        let behind = self.with(0, |engine, chain, _| Ok(engine.is_behind(chain)));
        if !behind {
            let node = &mut self.members[0].node;
            node.produce(slot, &validator(), &[0; 32]).unwrap();
        }
    }

    fn submit(&mut self, member: usize, tx: Transaction) {
        self.members[member].node.submit(tx).unwrap();
    }

    fn heights(&self) -> Vec<u64> {
        let tips = self.members.iter().map(|member| member.node.tip().height);
        tips.collect()
    }

    fn assert_agreement(&self) {
        let tip = self.members[0].node.tip();
        for member in &self.members {
            assert_eq!(member.node.tip(), tip, "{:?}", self.heights());
        }
    }

    fn sent(&self, name: &str) -> usize {
        self.sent.get(name).copied().unwrap_or(0)
    }
}

fn name(message: &Message) -> &'static str {
    match message {
        Message::Hello(_) => "Hello",
        Message::Ping | Message::Pong => "Ping",
        Message::GetBlocks { .. } => "GetBlocks",
        Message::Block(_) => "Block",
        Message::NewBlock(_) => "NewBlock",
        Message::GetBlockTransactions { .. } => "GetBlockTransactions",
        Message::BlockTransactions { .. } => "BlockTransactions",
        Message::GetWaiting => "GetWaiting",
        Message::HaveTransactions(_) => "HaveTransactions",
        Message::GetTransactions(_) => "GetTransactions",
        Message::Transactions(_) => "Transactions",
    }
}

/// Gives the validator a history before anyone else joins.
fn grow(network: &mut Network, blocks: u64) {
    for _ in 0..blocks {
        let nonce = network.members[0]
            .node
            .pending(account(0).address())
            .unwrap()
            .next_nonce;
        network.submit(0, transfer(0, nonce, 0));
        network.run(6_000);
    }
}

#[test]
fn measures_how_long_every_peer_takes_to_answer() {
    let mut network = Network::new(3, 1);
    network.connect(0, 1);
    network.connect(0, 2);
    network.run(2_000);
    let measured: Vec<_> = network.members[0].engine.latencies().collect();
    let links: Vec<_> = network.members[0].links.keys().copied().collect();
    assert_eq!(
        measured.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        links
    );
    // One way takes 20 to 199 ms
    for (_, latency) in measured {
        assert!((40..400).contains(&latency), "{latency}");
    }
    // Measures again, but not all the time
    network.run(20_000);
    assert_eq!(network.sent("Ping"), 2 * 4 * 3);
    network.cut(0, 1);
    assert_eq!(network.members[0].engine.latencies().count(), 1);
}

#[test]
fn a_new_node_downloads_the_whole_chain() {
    let mut network = Network::new(1, 1);
    grow(&mut network, 50);
    network.join();
    network.connect(1, 0);
    network.run(5_000);
    assert_eq!(network.heights(), [50, 50]);
    network.assert_agreement();
}

/// A browser forgets old blocks, so it can help some nodes but not all.
#[test]
fn a_node_asks_only_peers_that_still_have_the_blocks() {
    let mut network = Network::new(1, 7);
    network.join_as(new_node(10));
    network.connect(1, 0);
    grow(&mut network, 30);
    network.run(1_000);
    assert_eq!(network.members[1].node.store().first_block().unwrap(), 21);

    // Missed a few blocks, which the browser still has
    network.join();
    for height in 1..=25 {
        let block = network.members[0].node.store().block(height);
        let member = &mut network.members[2].node;
        member.import(&block.unwrap().unwrap()).unwrap();
    }
    network.connect(2, 1);
    // Starts from nothing. It waits instead of dropping the browser
    network.join();
    network.connect(3, 1);
    network.run(30_000);
    assert_eq!(network.heights(), [30, 30, 30, 0]);
    assert!(network.members[3].disconnects.is_empty());
    assert_eq!(network.members[3].engine.best_height(), 30);

    network.connect(3, 0);
    network.run(5_000);
    network.assert_agreement();
}

#[test]
fn transactions_and_blocks_travel_through_other_nodes() {
    // 0 - 1 - 2 - 3, so node 3 reaches the validator only through the others
    let mut network = Network::new(4, 2);
    for i in 0..3 {
        network.connect(i + 1, i);
    }
    network.run(1_000);
    for nonce in 0..20 {
        network.submit(3, transfer(1, nonce, 0));
    }
    network.run(14_000);
    network.assert_agreement();
    assert_eq!(network.members[0].node.tip().height, 1);
    assert_eq!(network.members[2].node.waiting(), 0);

    // Every hop needed the transactions once, and nobody sent a full block
    assert_eq!(network.sent("Block"), 0);
    assert_eq!(network.sent("BlockTransactions"), 0);
    let transactions = 3 * (20 * 2_539 + 1_313);
    assert!(network.bytes < transactions * 11 / 10, "{}", network.bytes);
}

#[test]
fn a_transaction_is_received_once_even_with_many_peers() {
    let mut network = Network::new(8, 3);
    for a in 0..8 {
        for b in 0..a {
            network.connect(a, b);
        }
    }
    network.run(1_000);
    let before = network.bytes;
    network.submit(7, transfer(1, 0, 0));
    // Shorter than the time to the next block
    network.run(4_000);
    let first_transaction = 2_539 + 1_313;
    let needed = 7 * first_transaction;
    assert!(
        network.bytes - before < needed * 12 / 10,
        "{}",
        network.bytes - before
    );
    assert!((0..8).all(|i| network.members[i].node.waiting() == 1));
}

/// Connections break and return at random while transactions keep coming.
#[test]
fn nodes_agree_again_after_chaos() {
    for seed in 0..CHAOS_ROUNDS {
        let mut network = Network::new(6, 100 + seed);
        let mut nonces = [0; 4];
        for _ in 0..60 {
            let (a, b) = (network.random(6) as usize, network.random(6) as usize);
            if a != b {
                match network.random(3) {
                    0 => network.cut(a, b),
                    _ => network.connect(a, b),
                }
            }
            let sender = network.random(4) as usize;
            // Each person always uses the same node, as with a wallet
            let tx = transfer(sender, nonces[sender], 0);
            if network.members[sender].node.submit(tx).is_ok() {
                nonces[sender] += 1;
            }
            let pause = network.random(3_000);
            network.run(pause);
        }
        // Calm returns: one connected line of nodes is enough
        for i in 0..5 {
            network.connect(i, i + 1);
        }
        network.run(60_000);
        network.assert_agreement();
        assert!(network.members[0].node.tip().height > 5, "seed {seed}");
        // No transaction got lost on the way
        for (sender, nonce) in nonces.iter().enumerate() {
            let address = account(sender).address();
            let ledger = network.members[5].node.account(address).unwrap();
            assert_eq!(ledger.nonce, *nonce, "seed {seed}, sender {sender}");
        }
        for member in &network.members {
            let honest = |reason: &DisconnectReason| *reason == DisconnectReason::Duplicate;
            assert!(
                member.disconnects.iter().all(honest),
                "{:?}",
                member.disconnects
            );
        }
    }
}

/// Ids are sorted by hash in the pool, while nonces must arrive in order.
#[test]
fn many_transactions_of_one_sender_reach_a_new_peer() {
    let mut network = Network::new(3, 6);
    network.connect(0, 1);
    for nonce in 0..30 {
        network.submit(2, transfer(1, nonce, 0));
    }
    network.connect(2, 1);
    network.run(5_000);
    assert_eq!(network.members[0].node.waiting(), 30);
}

#[test]
fn both_nodes_keep_the_same_one_of_two_connections() {
    for seed in 0..10 {
        let mut network = Network::new(2, seed);
        network.connect(0, 1);
        network.connect(1, 0);
        network.run(2_000);
        assert_eq!(network.members[0].engine.peer_count(), 1);
        assert_eq!(network.members[1].engine.peer_count(), 1);
        assert_eq!(network.members[0].links.len(), 1);
        network.submit(1, transfer(1, 0, 0));
        network.run(10_000);
        assert_eq!(network.heights(), [1, 1]);
    }
}

/// The sender signed one transaction twice, and the nodes hold different
/// versions. Ids match, but the signatures in the block do not.
#[test]
fn different_signatures_fall_back_to_the_full_block() {
    let mut network = Network::new(2, 4);
    network.submit(0, transfer(1, 0, 1));
    network.submit(1, transfer(1, 0, 2));
    network.connect(1, 0);
    network.run(10_000);
    assert_eq!(network.heights(), [1, 1]);
    network.assert_agreement();
    assert_eq!(network.sent("Block"), 1);
}

/// One real node, and a peer whose messages are written by hand.
struct Attack {
    network: Network,
    now: u64,
}

const EVIL: PeerId = 666;

impl Attack {
    fn new() -> Self {
        let mut network = Network::new(1, 5);
        grow(&mut network, 3);
        let now = network.now;
        let mut attack = Self { network, now };
        attack.network.with(0, |engine, chain, now| {
            engine.connected(EVIL, false, chain, now)
        });
        attack
    }

    fn hello(&self) -> Hello {
        Hello {
            version: 2,
            genesis: genesis().hash(),
            node: [0xee; 16],
            tip: None,
            first_block: 1,
        }
    }

    fn send(&mut self, message: &Message) -> Vec<Output> {
        self.send_bytes(&message.encode())
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Vec<Output> {
        self.network.with(0, |engine, chain, now| {
            engine.received(EVIL, bytes, chain, now)
        })
    }

    fn introduce(mut self) -> Self {
        let hello = self.hello();
        assert!(!is_disconnected(&self.send(&Message::Hello(hello))));
        self
    }

    fn tick_after(&mut self, milliseconds: u64) -> Vec<Output> {
        self.network.now = self.now + milliseconds;
        self.network
            .with(0, |engine, chain, now| engine.tick(chain, now))
    }

    fn is_behind(&mut self) -> bool {
        self.network
            .with(0, |engine, chain, _| Ok(engine.is_behind(chain)))
    }

    /// The next block, as an honest validator would build it on another node.
    fn next_block(&self) -> Block {
        let mut other = new_node(usize::MAX);
        for height in 1..=3 {
            let block = self.network.members[0].node.store().block(height);
            other.import(&block.unwrap().unwrap()).unwrap();
        }
        other.submit(transfer(1, 0, 0)).unwrap();
        let slot = other.tip().slot + 1;
        let block = other.produce(slot, &validator(), &[0; 32]);
        block.unwrap().unwrap()
    }
}

fn is_disconnected(output: &[Output]) -> bool {
    output
        .iter()
        .any(|action| matches!(action, Output::Disconnect(EVIL, _)))
}

fn misbehaved(output: &[Output]) -> bool {
    output.iter().any(|action| {
        matches!(
            action,
            Output::Disconnect(EVIL, DisconnectReason::Misbehaved(_))
        )
    })
}

#[test]
fn strangers_are_turned_away() {
    let reason = |change: &dyn Fn(&mut Hello)| {
        let mut attack = Attack::new();
        let mut hello = attack.hello();
        change(&mut hello);
        match attack.send(&Message::Hello(hello)).pop() {
            Some(Output::Disconnect(EVIL, reason)) => reason,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(reason(&|h| h.version = 1), DisconnectReason::OtherVersion);
    assert_eq!(
        reason(&|h| h.genesis = [0; 32]),
        DisconnectReason::OtherNetwork
    );
    // Connected to itself
    assert_eq!(reason(&|h| h.node = [1; 16]), DisconnectReason::Duplicate);

    assert!(misbehaved(&Attack::new().send(&Message::GetWaiting)));
    assert!(misbehaved(&Attack::new().send_bytes(b"garbage")));
    assert!(misbehaved(&Attack::new().send_bytes(&[])));
    let mut silent = Attack::new();
    assert!(!is_disconnected(&silent.tick_after(9_000)));
    assert!(is_disconnected(&silent.tick_after(11_000)));
}

/// If a mere claim were enough, anyone could keep the validator waiting forever.
#[test]
fn nobody_can_fake_a_longer_chain() {
    let real = Attack::new().next_block();
    let mut header = real.header.clone();
    header.height = 1_000_000;
    let forged_key = SecretKey::ml_dsa_44(&[1; 32]);
    let forged = forged_key.sign(Domain::BlockProposal, &header.id(), &[0; 32]);

    for signature in [real.signature.clone(), forged] {
        let mut attack = Attack::new();
        let mut hello = attack.hello();
        hello.tip = Some((header.clone(), signature.clone()));
        assert!(misbehaved(&attack.send(&Message::Hello(hello))));
        assert!(!attack.is_behind());

        let mut attack = Attack::new().introduce();
        let new = NewBlock {
            header: header.clone(),
            signature,
            transactions: vec![],
        };
        assert!(misbehaved(&attack.send(&Message::NewBlock(new))));
        assert!(!attack.is_behind());
    }

    // Even the validator cannot announce a block from the future
    let mut attack = Attack::new().introduce();
    let mut future = NewBlock::from(&real);
    future.header.slot += 1_000;
    future.signature = validator().sign(Domain::BlockProposal, &future.header.id(), &[0; 32]);
    assert!(misbehaved(&attack.send(&Message::NewBlock(future))));
}

#[test]
fn a_peer_that_withholds_a_block_is_dropped() {
    let mut attack = Attack::new().introduce();
    let new = NewBlock::from(&attack.next_block());
    let request = attack.send(&Message::NewBlock(new));
    let asks = matches!(
        request[..],
        [Output::Send(
            EVIL,
            Message::GetBlockTransactions { height: 4, .. }
        )]
    );
    assert!(asks, "{request:?}");
    assert!(attack.is_behind());
    assert!(is_disconnected(&attack.tick_after(11_000)));
    assert!(!attack.is_behind());
}

#[test]
fn a_block_with_other_transactions_is_not_accepted() {
    let mut attack = Attack::new().introduce();
    let new = NewBlock::from(&attack.next_block());
    attack.send(&Message::NewBlock(new));
    let wrong = Message::BlockTransactions {
        height: 4,
        transactions: vec![transfer(2, 0, 0)],
    };
    // Asks for the whole block instead, in case the peer was honest
    let output = attack.send(&wrong);
    let asks = matches!(
        output[..],
        [Output::Send(EVIL, Message::GetBlocks { from: 4, count: 1 })]
    );
    assert!(asks, "{output:?}");
    let mut fake = attack.next_block();
    fake.transactions = vec![transfer(2, 0, 0)];
    assert!(misbehaved(&attack.send(&Message::Block(fake))));
    assert_eq!(attack.network.heights(), [3]);

    let mut attack = Attack::new().introduce();
    let new = NewBlock::from(&attack.next_block());
    attack.send(&Message::NewBlock(new));
    let nothing = Message::BlockTransactions {
        height: 4,
        transactions: vec![],
    };
    assert!(misbehaved(&attack.send(&nothing)));
}

/// Damages valid messages at random. The node may drop the peer, but it must
/// neither panic nor accept a block.
#[test]
fn damaged_messages_never_crash_a_node() {
    let mut attack = Attack::new().introduce();
    let block = attack.next_block();
    let tx = transfer(1, 0, 0);
    let mut hello = attack.hello();
    hello.tip = Some((block.header.clone(), block.signature.clone()));
    let messages = [
        Message::Hello(hello),
        Message::GetBlocks { from: 1, count: 2 },
        Message::Block(block.clone()),
        Message::NewBlock(NewBlock::from(&block)),
        Message::GetBlockTransactions {
            height: 1,
            positions: vec![0],
        },
        Message::BlockTransactions {
            height: 4,
            transactions: vec![tx.clone()],
        },
        Message::GetWaiting,
        Message::HaveTransactions(vec![tx.body.id()]),
        Message::GetTransactions(vec![tx.body.id()]),
        Message::Transactions(vec![tx]),
    ]
    .map(|message| message.encode());
    for round in 0..FUZZ_ROUNDS {
        let mut bytes = messages[attack.network.random(10) as usize].clone();
        for _ in 0..=attack.network.random(3) {
            // Most fields that matter are near the start
            let range = [16, 300, bytes.len() as u64][attack.network.random(3) as usize];
            let position = attack.network.random(range.min(bytes.len() as u64)) as usize;
            bytes[position] = attack.network.random(256) as u8;
        }
        if attack.network.random(4) == 0 {
            bytes.truncate(attack.network.random(bytes.len() as u64) as usize);
        }
        if is_disconnected(&attack.send_bytes(&bytes)) {
            let network = &mut attack.network;
            network.with(0, |engine, chain, now| {
                engine.connected(EVIL, false, chain, now)
            });
            attack = attack.introduce();
        }
        // Sometimes the damage changes nothing. Then the real block may get in,
        // but never any other
        let tip = attack.network.members[0].node.tip();
        if tip.height > 3 {
            assert_eq!(*tip, block.header, "round {round}");
            attack = Attack::new().introduce();
        }
    }
}

#[test]
fn requests_and_garbage_are_limited() {
    let mut attack = Attack::new().introduce();
    // Block 0 has no signature and is never sent
    let from_zero = Message::GetBlocks {
        from: 0,
        count: 255,
    };
    assert_eq!(attack.send(&from_zero), []);
    let from_one = Message::GetBlocks {
        from: 1,
        count: 255,
    };
    assert_eq!(attack.send(&from_one).len(), 3);
    let far = Message::GetBlocks {
        from: u64::MAX,
        count: 255,
    };
    assert_eq!(attack.send(&far), []);
    let repeated = Message::GetBlockTransactions {
        height: 1,
        positions: vec![0; 50],
    };
    assert!(misbehaved(&attack.send(&repeated)));

    let mut attack = Attack::new().introduce();
    assert!(misbehaved(
        &attack.send(&Message::HaveTransactions(vec![[0; 32]; 1_001]))
    ));

    // A few invalid transactions are normal, a flood is not
    let mut attack = Attack::new().introduce();
    let mut forged = transfer(1, 0, 0);
    forged.signature = transfer(2, 0, 0).signature;
    let some = Message::Transactions(vec![forged; 60]);
    assert!(!is_disconnected(&attack.send(&some)));
    assert!(misbehaved(&attack.send(&some)));
}
