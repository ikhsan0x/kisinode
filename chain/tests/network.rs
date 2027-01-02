//! Simulates whole networks in memory. Time is a number, delays come from a
//! seed, and nothing touches a socket, so every run is exactly the same.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::OnceLock,
};

use kisi_chain::{
    ChainView, Checkpoint, Device, Duty, Fault, MAX_PRIVATE_SECONDS, Node, PoolError, RecentStore,
    Storage, SubmitError, Writes, mentions,
};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, KISI_NAMES, KISI_SCHEDULER, KISI_VRF, MULTI_SEND,
    Rules, Step, Transaction, TransactionBody, Upgrade, ValidatorSet,
    block::{Block, Header},
    consensus::{Ballot, Certificate, Proposal, Vote, VoteKind},
    crypto::{Hash, OneTimeKeys, PublicKey, SecretKey, sha3_256, tagged_hash},
    evm::{NEW_ACCOUNT_GAS, keccak},
    ledger::{
        Automatic, BlockError, InvalidTransaction, Simulation, build_block_with, verify_block,
    },
    randomness::Links,
    session::{SessionAction, SessionError},
    staking::{StakeAction, StakingRules},
    state::{Entry, Outline, StateUpdate},
    wallet::{Account, SeedPhrase},
};
use kisi_net::{
    DisconnectReason, Engine, Hello, MAX_MESSAGE_LEN, Message, NewBlock, NewProposal, Output,
    PeerId,
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const START: u64 = 1_800_000_000;
/// Raise these for a thorough search after changing the protocol. In a browser,
/// they only have to show that nothing depends on the target, and a test must not
/// take longer than 20 seconds.
const CHAOS_ROUNDS: u8 = if cfg!(target_arch = "wasm32") { 1 } else { 8 };
/// The same code runs everywhere, and a slow browser that is silent for 30 seconds is
/// taken for a dead one.
const FUZZ_ROUNDS: u64 = if cfg!(target_arch = "wasm32") {
    300
} else {
    3_000
};

/// Kept, because deriving a key takes a few milliseconds.
fn account(index: usize) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let accounts = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[0; 32]);
        (0..10).map(|i| Account::new(&phrase, i, 0)).collect()
    });
    &accounts[index]
}

fn validator_key(number: usize) -> SecretKey {
    SecretKey::ml_dsa_44(&[0xaa + number as u8; 32])
}

fn genesis(validators: usize) -> Genesis {
    static KEYS: OnceLock<Vec<PublicKey>> = OnceLock::new();
    let keys = KEYS.get_or_init(|| (0..7).map(|i| validator_key(i).public_key()).collect());
    Genesis {
        chain_id: 1,
        start_time: START,
        rules: Rules::default(),
        community_pool: Address::from_bytes([0xcc; 20]),
        validators: keys[..validators].to_vec(),
        balances: (0..4)
            .map(|i| (account(i).address(), "1000".parse().unwrap()))
            .collect(),
        nonces: vec![],
    }
}

fn spec(validators: usize) -> ChainSpec {
    ChainSpec::new(genesis(validators), vec![]).unwrap()
}

/// Allows contracts from `slot` on.
fn spec_with_contracts(validators: usize, slot: u64) -> ChainSpec {
    let upgrade = Upgrade {
        slot,
        rules: None,
        validators: None,
        contracts: true,
        staking: None,
        extended: false,
        services: false,
        revised: false,
    };
    ChainSpec::new(genesis(validators), vec![upgrade]).unwrap()
}

const PERIOD: u64 = 10;

/// Whether this file runs as a part of `network_revised.rs`, where networks with stakes and
/// services follow the rules of kips/kip-20.md from their first slot on.
fn is_revised() -> bool {
    module_path!().contains("revised")
}

/// Room for the largest calls of the services.
fn large_blocks() -> Option<Rules> {
    Some(Rules {
        gas_limit: 60_000_000,
        ..Rules::default()
    })
}

/// Allows everything from slot 1 on. A period takes a minute.
fn spec_with_stakes(validators: usize) -> ChainSpec {
    spec_with_stakes_and(validators, 1)
}

/// Sessions and random numbers only come in a later slot.
fn spec_with_stakes_and(validators: usize, extended: u64) -> ChainSpec {
    let is_revised = is_revised() && extended == 1;
    let mut upgrades = vec![Upgrade {
        slot: 1,
        rules: large_blocks().filter(|_| is_revised),
        contracts: true,
        extended: extended == 1,
        services: is_revised,
        revised: is_revised,
        staking: Some(StakingRules {
            period_slots: PERIOD,
            max_validators: 6,
            min_stake: "10".parse().unwrap(),
            unbonding_periods: 3,
            min_total_stake: "400".parse().unwrap(),
            min_validators: 4,
            faucet: None,
        }),
        ..Upgrade::default()
    }];
    if extended > 1 {
        upgrades.push(Upgrade {
            slot: extended,
            extended: true,
            ..Upgrade::default()
        });
    }
    ChainSpec::new(genesis(validators), upgrades).unwrap()
}

fn validator_address(number: usize) -> Address {
    Address::from_first_key(&validator_key(number).public_key())
}

/// The same amount for each of the first validators.
fn delegate(sender: usize, nonce: u64, validators: usize, amount: &str) -> Transaction {
    let targets = (0..validators).map(|n| (validator_address(n), amount.parse().unwrap()));
    let mut targets: Vec<_> = targets.collect();
    targets.sort();
    let mut body = transfer(sender, nonce, 0).body;
    body.action = Action::Stake(StakeAction::Delegate { targets });
    account(sender).sign(body, nonce == 0, &[0; 32])
}

/// A contract that stores the height and the time, and announces its creator. So
/// it does something else in every block.
const NOTARY: [u8; 20] = [
    0x43, 0x60, 0, 0x55, // slot 0 = NUMBER
    0x42, 0x60, 1, 0x55, // slot 1 = TIMESTAMP
    0x33, 0x60, 0, 0x60, 0, 0xa1, // LOG1 with CALLER as the topic
    0x60, 1, 0x60, 0, 0xf3, // Code of the contract: one byte, STOP
    0,
];

fn create(sender: usize, nonce: u64) -> Transaction {
    let mut body = transfer(sender, nonce, 0).body;
    body.action = Action::Create {
        value: Amount::ZERO,
        init_code: NOTARY.to_vec(),
    };
    account(sender).sign(body, nonce == 0, &[0; 32])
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

/// The log of a [`RecentStore`] that survives a crash.
type Disk = BTreeMap<Vec<u8>, Vec<u8>>;

fn load(spec: &ChainSpec, max_blocks: usize, disk: Disk) -> Node<RecentStore> {
    let store = RecentStore::load(account(1).address(), max_blocks, disk).unwrap();
    Node::with_store(spec.clone(), store).unwrap()
}

/// A node of a network with one validator. Forgets all but its newest blocks.
fn new_node(max_blocks: usize) -> Node<RecentStore> {
    load(&spec(1), max_blocks, Disk::new())
}

struct Member {
    node: Node<RecentStore>,
    engine: Engine,
    /// Number of the validator whose key it has.
    validator: Option<usize>,
    /// Other end of every open connection.
    links: BTreeMap<PeerId, (usize, PeerId)>,
    disconnects: Vec<DisconnectReason>,
    disk: Disk,
    /// Highest block that was compared with the other members.
    compared: u64,
    alive: bool,
    /// How many seconds its clock goes ahead, or behind if this is negative.
    clock: i64,
    /// Runs in a browser: it votes carefully, and its disk is slow.
    browser: bool,
    /// What it has not written yet, with the messages that wait for that.
    unwritten: VecDeque<Batch>,
}

struct Batch {
    /// When it is on the disk.
    done: u64,
    writes: Writes,
    output: Vec<Output>,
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
    /// Every block that any member has ever stored. There can be only one per
    /// height.
    decided: BTreeMap<u64, Hash>,
    faults: Vec<Fault>,
    /// Every vote that has left a browser. There can be only one for the same slot,
    /// no matter which of them it comes from.
    browser_votes: BTreeMap<(u64, u64, VoteKind), Hash>,
    known_votes: BTreeSet<Hash>,
    /// Connections that a member has sent news over, which nobody asked for.
    news: BTreeSet<(usize, PeerId)>,
    /// Whether some members have another chain on purpose.
    has_liars: bool,
}

impl Network {
    /// One validator, which is member 0, and nodes that only follow.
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
            decided: BTreeMap::new(),
            faults: Vec::new(),
            browser_votes: BTreeMap::new(),
            known_votes: BTreeSet::new(),
            news: BTreeSet::new(),
            has_liars: false,
        };
        network.join_as(new_node(usize::MAX), Some(0));
        (1..size).for_each(|_| network.join());
        network
    }

    /// Validators that are all connected to each other.
    fn of_validators(count: usize, seed: u8) -> Self {
        Self::with_spec(&spec(count), seed)
    }

    fn with_spec(spec: &ChainSpec, seed: u8) -> Self {
        let count = spec.genesis().validators.len();
        let mut network = Self::new(0, seed);
        network.members.clear();
        for number in 0..count {
            let node = load(spec, usize::MAX, Disk::new());
            network.join_as(node, Some(number));
        }
        network.connect_all(count);
        network
    }

    fn connect_all(&mut self, count: usize) {
        for a in 0..count {
            for b in 0..a {
                self.connect(a, b);
            }
        }
    }

    fn join(&mut self) {
        self.join_as(new_node(usize::MAX), None);
    }

    fn join_as(&mut self, node: Node<RecentStore>, validator: Option<usize>) {
        self.join_with(node, validator, false);
    }

    fn join_with(&mut self, mut node: Node<RecentStore>, validator: Option<usize>, browser: bool) {
        let engine = self.start(self.members.len(), &mut node, validator, browser);
        self.members.push(Member {
            browser,
            unwritten: VecDeque::new(),
            node,
            engine,
            validator,
            links: BTreeMap::new(),
            disconnects: Vec::new(),
            disk: Disk::new(),
            compared: 0,
            alive: true,
            clock: 0,
        });
        self.settle(self.members.len() - 1);
    }

    fn start(
        &mut self,
        member: usize,
        node: &mut Node<RecentStore>,
        validator: Option<usize>,
        browser: bool,
    ) -> Engine {
        if let Some(number) = validator {
            let seed = sha3_256(&[&self.random(u64::MAX).to_le_bytes()]);
            let key = validator_key(number);
            if browser {
                node.vote_carefully(key, seed, Device::Phone).unwrap();
            } else {
                node.vote_with(key, seed).unwrap();
            }
        }
        let chain = ChainView::at(node, self.unix());
        Engine::new([member as u8 + 1; 16], validator.is_some(), &chain)
    }

    /// Kills a node. Only what it has stored survives.
    fn crash(&mut self, member: usize) {
        self.members[member].alive = false;
        self.members[member].unwritten.clear();
        let links = std::mem::take(&mut self.members[member].links);
        for (other, id) in links.into_values() {
            self.enqueue(other, id, Event::Closed(id));
        }
    }

    /// Starts a node again, possibly as another version of the program.
    fn restart(&mut self, member: usize, spec: &ChainSpec) {
        self.crash(member);
        let disk = self.members[member].disk.clone();
        let mut node = load(spec, usize::MAX, disk);
        let Member {
            validator, browser, ..
        } = self.members[member];
        let engine = self.start(member, &mut node, validator, browser);
        self.members[member].node = node;
        self.members[member].engine = engine;
        self.members[member].alive = true;
    }

    /// Writes what a member has changed to its disk, before anyone can see its
    /// messages. Also compares its new blocks with those of all others.
    fn settle(&mut self, member: usize) {
        let delay = self.random(400);
        let member = &mut self.members[member];
        self.faults.extend(member.node.take_faults());
        if let Some(writes) = member.node.store_mut().take_writes() {
            if member.browser {
                let last = member.unwritten.back().map_or(0, |batch| batch.done);
                member.unwritten.push_back(Batch {
                    done: last.max(self.now + delay),
                    writes,
                    output: Vec::new(),
                });
            } else {
                writes.apply(&mut member.disk);
            }
        }
        while !self.has_liars && member.compared < member.node.tip().height {
            member.compared += 1;
            let header = member.node.store().header(member.compared).unwrap();
            // Some members forget old blocks
            if let Some(id) = header.map(|header| header.id()) {
                let decided = *self.decided.entry(member.compared).or_insert(id);
                assert_eq!(decided, id, "two final blocks at {}", member.compared);
            }
        }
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
        if !self.members[a].alive || !self.members[b].alive {
            return;
        }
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

    /// Only `a` notices that the connection is gone, as when a proxy in between
    /// loses it.
    fn cut_one_side(&mut self, a: usize, b: usize) {
        let links = &mut self.members[a].links;
        let id = links.iter().find(|(_, (other, _))| *other == b);
        let id = *id.expect("they are connected").0;
        links.remove(&id);
        self.deliver(a, Event::Closed(id));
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
        let unix = self.unix().strict_add_signed(self.members[member].clock);
        let now = self.now;
        let Member { node, engine, .. } = &mut self.members[member];
        let mut chain = ChainView::at(node, unix);
        let result = action(engine, &mut chain, now).unwrap();
        self.settle(member);
        result
    }

    fn carry_out(&mut self, member: usize, output: Vec<Output>) {
        match self.members[member].unwritten.back_mut() {
            Some(batch) => batch.output.extend(output),
            None => self.carry_out_now(member, output),
        }
    }

    /// Sends what had to wait for the disk.
    fn finish_writing(&mut self, member: usize) {
        while let Some(batch) = self.members[member].unwritten.front()
            && batch.done <= self.now
        {
            let batch = self.members[member].unwritten.pop_front().unwrap();
            batch.writes.apply(&mut self.members[member].disk);
            self.carry_out_now(member, batch.output);
        }
    }

    fn carry_out_now(&mut self, member: usize, output: Vec<Output>) {
        for action in output {
            // Whoever sends a vote first has made it. All others only pass it on
            if let Output::Send(_, message @ Message::Vote(vote)) = &action
                && self.known_votes.insert(sha3_256(&[&message.encode()]))
                && self.members[member].browser
            {
                let Ballot {
                    height,
                    slot,
                    block,
                } = vote.ballot;
                let key = (height, slot, vote.kind);
                let first = *self.browser_votes.entry(key).or_insert(block);
                assert_eq!(first, block, "voted twice at {height} in slot {slot}");
            }
            match action {
                Output::Send(id, message) => {
                    if let Some(&(to, to_id)) = self.members[member].links.get(&id) {
                        let bytes = message.encode();
                        self.bytes += bytes.len();
                        *self.sent.entry(name(&message)).or_default() += 1;
                        if let Message::NewBlock(_)
                        | Message::HaveTransactions(_)
                        | Message::Proposal(_)
                        | Message::Vote(_)
                        | Message::HaveVotes(_) = message
                        {
                            self.news.insert((member, id));
                        }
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
        if !self.members[member].alive {
            return;
        }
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

    /// Lets time pass.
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
            for member in 0..self.members.len() {
                if self.members[member].alive {
                    self.finish_writing(member);
                    let output = self.with(member, |engine, chain, now| engine.tick(chain, now));
                    self.carry_out(member, output);
                }
            }
        }
    }

    fn submit(&mut self, member: usize, tx: Transaction) {
        self.members[member].node.submit(tx).unwrap();
    }

    /// Sends a transfer from an account, unless the member is down or has too many.
    /// Every third transaction creates a contract instead, once there are any.
    fn pay(&mut self, member: usize, sender: usize) {
        let member = &mut self.members[member];
        if member.alive {
            let next = member.node.pending(account(sender).address()).unwrap();
            let nonce = next.next_nonce;
            let _ = member
                .node
                .submit(if member.node.has_contracts() && nonce % 3 == 1 {
                    create(sender, nonce)
                } else {
                    transfer(sender, nonce, 0)
                });
        }
    }

    fn heights(&self) -> Vec<u64> {
        let tips = self.members.iter().map(|member| member.node.tip().height);
        tips.collect()
    }

    /// Runs until every living member has this many blocks, and returns how long
    /// that took.
    fn run_until(&mut self, height: u64) -> u64 {
        let start = self.now;
        let done = |network: &Self| {
            let mut living = network.members.iter().filter(|member| member.alive);
            living.all(|member| member.node.tip().height >= height)
        };
        while !done(self) {
            assert!(self.now < start + 120_000, "{:?}", self.heights());
            self.run(100);
        }
        self.now - start
    }

    /// Runs until these validators, and nobody else, decide on the next block.
    fn run_until_elected(&mut self, expected: &[usize]) {
        let expected: BTreeSet<_> = expected.iter().map(|n| validator_address(*n)).collect();
        let start = self.now;
        let done = |network: &Self| {
            let mut living = network.members.iter().filter(|member| member.alive);
            living.all(|member| {
                let validators = member.node.validators();
                validators.is_elected()
                    && validators.addresses().collect::<BTreeSet<_>>() == expected
            })
        };
        while !done(self) {
            assert!(
                self.now < start + 5 * PERIOD * 6_000,
                "{:?}",
                self.heights()
            );
            self.run(100);
        }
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
        Message::Headers { .. } => "Headers",
        Message::Block(_) => "Block",
        Message::NewBlock(_) => "NewBlock",
        Message::GetBlockTransactions { .. } => "GetBlockTransactions",
        Message::BlockTransactions { .. } => "BlockTransactions",
        Message::GetWaiting => "GetWaiting",
        Message::HaveTransactions(_) => "HaveTransactions",
        Message::GetTransactions(_) => "GetTransactions",
        Message::Transactions(_) => "Transactions",
        Message::Proposal(_) => "Proposal",
        Message::Vote(_) => "Vote",
        Message::HaveVotes(_) => "HaveVotes",
        Message::GetVotes(_) => "GetVotes",
        Message::GetSnapshot(_) => "GetSnapshot",
        Message::Snapshot { .. } => "Snapshot",
        Message::GetSnapshotPart { .. } => "GetSnapshotPart",
        Message::SnapshotPart { .. } => "SnapshotPart",
        Message::Private(_) => "Private",
    }
}

/// The first versions sent every vote to everybody who might lack it. With 16
/// validators, that took 20 MB for each block.
#[test]
fn many_validators_do_not_drown_in_votes() {
    // Everybody is connected to everybody, or only to two servers in between
    for all_connected in [true, false] {
        let mut network = Network::new(0, 3);
        network.members.clear();
        for number in 0..7 {
            let node = load(&spec(7), usize::MAX, Disk::new());
            network.join_as(node, Some(number));
        }
        if all_connected {
            network.connect_all(7);
        } else {
            for home in 2..7 {
                network.connect(home, 0);
                network.connect(home, 1);
            }
        }
        network.run(3_000);
        network.sent.clear();
        network.submit(3, transfer(1, 0, 0));
        let time = network.run_until(1);
        network.run(1_000);
        network.assert_agreement();
        println!("{time} ms, {:?}", network.sent);
        assert!(time < 8_500, "{time} ms");
        // Everybody needs the votes of the six others in both rounds. Only a few
        // come twice, if they were on their way already
        let needed = 7 * 6 * 2;
        let votes = network.sent("Vote");
        assert!(votes < needed * 13 / 10, "{votes} votes");
        assert!(votes >= needed / 2);
    }
}

/// Offers cost nothing, so a peer may lie about them.
#[test]
fn votes_come_from_somebody_else_if_a_peer_does_not_answer() {
    let mut network = Network::of_validators(4, 21);
    network.with(0, |engine, chain, now| {
        engine.connected(EVIL, false, chain, now)
    });
    let mut hello = Attack::new().hello();
    hello.genesis = spec(4).hash();
    hello.rules = spec(4).fingerprint(0);
    hello.votes = true;
    let say = |network: &mut Network, message: &Message| {
        network.with(0, |engine, chain, now| {
            engine.received(EVIL, &message.encode(), chain, now)
        })
    };
    say(&mut network, &Message::Hello(hello));
    network.run(500);
    let lies: Vec<Hash> = (0..1_000u32)
        .map(|i| sha3_256(&[&i.to_le_bytes()]))
        .collect();
    let output = say(&mut network, &Message::HaveVotes(lies.clone()));
    // Only so many from one peer
    let some = &lies[..256];
    assert!(matches!(&output[..], [Output::Send(EVIL, Message::GetVotes(all))] if all == some));
    // Never twice, and nothing for things that were never offered
    assert_eq!(say(&mut network, &Message::HaveVotes(lies.clone())), []);
    assert_eq!(say(&mut network, &Message::GetVotes(lies.clone())), []);
    // It gets what it does not have directly, since it speaks an old version
    network.submit(0, transfer(1, 0, 0));
    network.run_until(1);
    network.assert_agreement();
    let too_many = [&lies[..], &lies[..1]].concat();
    for message in [
        Message::HaveVotes(too_many.clone()),
        Message::GetVotes(too_many),
    ] {
        let output = say(&mut network, &message);
        assert!(output.is_empty() || misbehaved(&output));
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
    network.join_as(new_node(10), None);
    network.connect(1, 0);
    grow(&mut network, 30);
    network.run(1_000);
    assert_eq!(network.members[1].node.store().first_block().unwrap(), 21);

    // Missed a few blocks, which the browser still has
    network.join();
    for height in 1..=25 {
        let block = network.members[0].node.store().block(height);
        let member = &mut network.members[2].node;
        member.import(&block.unwrap().unwrap(), None).unwrap();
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

#[test]
fn four_validators_make_a_block_final_within_seconds() {
    let mut network = Network::of_validators(4, 1);
    network.join_as(load(&spec(4), 10, Disk::new()), None);
    network.connect(4, 0);
    // Slot 1 has just begun, so its proposer can still use it
    network.run(6_100);
    network.submit(4, transfer(1, 0, 0));
    let time = network.run_until(1);
    // The transaction, the proposal and two rounds of votes need up to 0.2 s per
    // hop, and a node looks at the clock ten times per second
    assert!(time <= 1_500, "{time} ms");
    network.assert_agreement();
    let node = &network.members[4].node;
    let certificate = node.store().certificate(1).unwrap().unwrap();
    assert_eq!(certificate.signatures.len(), 3);
    assert_eq!(node.store().signers(1).unwrap().unwrap().len(), 3);
    // Every validator sends two votes to the three others, which pass each one on
    // to the two that may lack it. Followers do not get any
    let before = network.sent("Vote");
    assert!(before <= 8 * (3 + 3 * 2), "{before}");

    // Without transactions, nobody votes on anything
    network.run(60_000);
    assert_eq!(network.sent("Vote"), before);
    assert_eq!(network.heights(), [1; 5]);
}

#[test]
fn the_chain_survives_one_dead_validator_and_waits_for_the_second() {
    for dead in 0..4 {
        let mut network = Network::of_validators(4, 10 + dead as u8);
        network.crash(dead);
        let sender = (dead + 1) % 4;
        for nonce in 0..4 {
            network.submit(sender, transfer(1, nonce, 0));
            // At worst, the dead one is next, and the transaction came too late for
            // the current slot
            let time = network.run_until(nonce + 1);
            assert!(time <= 13_500, "{time} ms");
        }

        let second = (dead + 2) % 4;
        network.crash(second);
        network.submit(sender, transfer(1, 4, 0));
        network.run(120_000);
        assert_eq!(network.heights().into_iter().max(), Some(4));

        // One of them comes back and has to catch up first
        network.restart(dead, &spec(4));
        network.connect_all(4);
        network.run_until(5);
    }
}

/// Nobody's clock is exactly right. A few seconds do no harm, and one that is completely
/// wrong counts like a validator that is offline.
#[test]
fn wrong_clocks_slow_the_network_down_but_never_split_it() {
    for (seed, clocks, longest) in [
        (70, [2, -2, 0, 1], 20_000),
        (71, [3, 0, 0, -3], 30_000),
        (72, [600, 0, 0, 0], 30_000),
        (73, [0, -600, 0, 0], 30_000),
    ] {
        let mut network = Network::of_validators(4, seed);
        // Nobody starts before the first slot
        network.run(1_200_000);
        for (member, clock) in clocks.into_iter().enumerate() {
            network.members[member].clock = clock;
        }
        for nonce in 0..6 {
            network.submit(2, transfer(1, nonce, 0));
            // Whose clock is ten minutes late cannot believe what it hears
            let start = network.now;
            let has_it = |height: &u64| *height > nonce;
            while network.heights().into_iter().filter(has_it).count() < 3 {
                network.run(100);
                let time = network.now - start;
                assert!(time <= longest, "{clocks:?}: {time} ms");
            }
        }
        // They all agree again once the clocks are right
        network.members.iter_mut().for_each(|m| m.clock = 0);
        network.connect_all(4);
        network.submit(2, transfer(1, 6, 0));
        network.run_until(7);
        network.run(30_000);
        network.assert_agreement();
        assert!(network.faults.is_empty(), "{:?}", network.faults);
    }
}

#[test]
fn a_divided_network_waits_instead_of_splitting() {
    let mut network = Network::of_validators(4, 3);
    for (a, b) in [(0, 2), (0, 3), (1, 2), (1, 3)] {
        network.cut(a, b);
    }
    network.submit(0, transfer(1, 0, 0));
    network.submit(3, transfer(2, 0, 0));
    network.run(60_000);
    assert_eq!(network.heights(), [0; 4]);
    network.connect(1, 2);
    network.run(30_000);
    network.assert_agreement();
    let nonces = [1, 2].map(|i| {
        let account = network.members[0].node.account(account(i).address());
        account.unwrap().nonce
    });
    assert_eq!(nonces, [1, 1]);
}

/// Everything at once: broken connections, crashes at any moment, and a validator
/// that cheats by running twice with the same key. It votes for different blocks
/// and proposes different blocks in the same slot. Every new block is compared in
/// `settle`.
#[test]
fn validators_agree_despite_crashes_and_a_cheater() {
    let (mut caught, mut punished, mut elections) = (0, 0, 0);
    let spec = spec_with_stakes(4);
    for seed in 0..CHAOS_ROUNDS {
        let mut network = Network::with_spec(&spec, 150 + seed);
        network.join_as(load(&spec, usize::MAX, Disk::new()), Some(3));
        network.join_as(load(&spec, 10, Disk::new()), None);
        (0..4).for_each(|other| network.connect(4, other));
        network.connect(5, 0);
        if seed % 4 != 0 {
            network.run(6_000);
            network.submit(0, delegate(0, 0, 4, "200"));
            // Everybody else could decide without the cheater
            network.run_until_elected(&[0, 1, 2, 3]);
        }
        for _ in 0..80 {
            let (a, b) = (network.random(6) as usize, network.random(6) as usize);
            match network.random(8) {
                0 | 1 if a != b => network.cut(a, b),
                2..=4 if a != b => network.connect(a, b),
                // Often several at the same time
                5 => network.crash(a),
                _ => {
                    network.restart(a, &spec);
                    (0..6)
                        .filter(|other| *other != a)
                        .for_each(|b| network.connect(a, b));
                }
            }
            let sender = network.random(4) as usize;
            network.pay(sender, sender);
            if network.random(5) == 0 {
                // Slots 3, 7, 11 and so on belong to the cheater. Just before one of
                // them, its two halves get different transactions
                let turn = (network.now / 24_000) * 24_000 + 18_000;
                if turn > network.now {
                    network.run(turn - 100 - network.now % 100 - network.now);
                }
                network.pay(3, 2);
                network.pay(4, 3);
            }
            let pause = network.random(3_000);
            network.run(pause);
        }

        (0..6).for_each(|member| network.restart(member, &spec));
        network.connect_all(6);
        let height = network.heights().into_iter().max().unwrap();
        println!("seed {seed}: {height} blocks, caught {caught} times before");
        // Sometimes two validators are down most of the time, and nothing may happen
        assert!(height > 2, "seed {seed}");
        network.run_until(height);
        network.pay(0, 0);
        network.run_until(height + 1);
        network.run(5_000);
        network.assert_agreement();
        for member in &network.members {
            let honest = |reason: &DisconnectReason| *reason == DisconnectReason::Duplicate;
            let reasons = &member.disconnects;
            assert!(reasons.iter().all(honest), "{reasons:?}");
        }
        for fault in &network.faults {
            match fault {
                // The cheater runs twice, but does not care
                Fault::SameKey => {}
                Fault::DoubleVote { validator, .. } => {
                    assert_eq!(*validator, validator_address(3));
                    caught += 1;
                }
                other => panic!("{other:?}"),
            }
        }
        let ledger = network.members[0].node.ledger();
        elections += ledger.staking().unwrap().unwrap().period;
        for number in 0..4 {
            let validator = ledger.validator(validator_address(number)).unwrap();
            let banned = validator.unwrap().banned;
            assert!(!banned || number == 3, "an honest validator was banned");
            punished += u32::from(banned);
        }
    }
    println!("caught {caught} times, punished {punished} times, {elections} periods");
    assert!(caught > 0, "the cheater never cheated");
    if CHAOS_ROUNDS >= 8 {
        assert!(punished > 0, "nobody reported the cheater");
    }
}

/// Nobody has to do anything for this, except to run a node.
#[test]
fn validators_come_and_go_while_the_network_runs() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 31);
    // Only follows, and forgets old blocks
    network.join_as(load(&spec, 10, Disk::new()), None);
    network.connect(4, 0);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);

    // A new validator gets some money, and registers
    let key = validator_key(5);
    let mut pay = transfer(1, 0, 0).body;
    pay.action = Action::Call {
        to: validator_address(5),
        value: "900".parse().unwrap(),
        input: Vec::new(),
    };
    network.submit(1, account(1).sign(pay, true, &[0; 32]));
    network.run(20_000);
    network.join_as(load(&spec, usize::MAX, Disk::new()), Some(5));
    network.connect(5, 1);
    network.connect(5, 2);
    network.run(5_000);
    let mut register = transfer(1, 0, 0).body;
    register.sender = validator_address(5);
    register.action = Action::Stake(StakeAction::Register {
        commission: 10,
        amount: "200".parse().unwrap(),
    });
    let register = Transaction::sign(register, &key, true, &[0; 32]);
    network.submit(5, register);
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    network.members[5]
        .node
        .validators()
        .members()
        .for_each(|(_, weight)| assert!(weight >= 200));

    // Loses its place after a while, and gets it back by itself
    network.crash(5);
    network.run_until_elected(&[0, 1, 2, 3]);
    network.run(PERIOD * 6_000);
    network.restart(5, &spec);
    network.connect(5, 0);
    network.connect(5, 3);
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    network.run(5_000);
    network.assert_agreement();

    // A stranger who comes much later learns all these validators one by one. One
    // of the nodes that it asks does not have the first blocks anymore
    network.join_as(load(&spec, usize::MAX, Disk::new()), None);
    network.connect(6, 4);
    network.connect(6, 5);
    network.run(5_000);
    network.assert_agreement();
    assert_eq!(network.faults, []);
    for member in &network.members {
        let honest = |reason: &DisconnectReason| *reason == DisconnectReason::Duplicate;
        assert!(
            member.disconnects.iter().all(honest),
            "{:?}",
            member.disconnects
        );
    }
    let ledger = network.members[6].node.ledger();
    assert_eq!(
        ledger
            .validator(validator_address(5))
            .unwrap()
            .unwrap()
            .commission,
        10
    );
}

/// Somebody starts the new server before the old one is off.
#[test]
fn a_second_machine_with_the_same_wallet_notices_the_first() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 32);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    network.join_as(load(&spec, usize::MAX, Disk::new()), Some(3));
    (0..4).for_each(|other| network.connect(4, other));
    network.run(3_000);
    assert!(network.members[4].node.is_listening());
    network.run(PERIOD * 6_000);
    // The first machine never hears anything from the second one
    assert!(!network.faults.is_empty());
    assert!(network.faults.iter().all(|fault| *fault == Fault::SameKey));
    assert!(network.members[4].node.is_listening());

    // The old one is off. After a while, the new one can be sure
    network.crash(3);
    network.restart(4, &spec);
    (0..3).for_each(|other| network.connect(4, other));
    network.faults.clear();
    network.run(2 * PERIOD * 6_000);
    assert!(!network.members[4].node.is_listening());
    network.crash(2);
    let height = network.members[0].node.tip().height;
    network.submit(0, transfer(1, 0, 0));
    network.run_until(height + 1);
    assert_eq!(network.faults, []);
}

/// Gives a new validator some money, and registers it.
fn register(network: &mut Network, number: usize) {
    let mut pay = transfer(1, 0, 0).body;
    pay.action = Action::Call {
        to: validator_address(number),
        value: "900".parse().unwrap(),
        input: Vec::new(),
    };
    network.submit(1, account(1).sign(pay, true, &[0; 32]));
    network.run(20_000);
    let mut register = transfer(1, 0, 0).body;
    register.sender = validator_address(number);
    register.action = Action::Stake(StakeAction::Register {
        commission: 10,
        amount: "200".parse().unwrap(),
    });
    let key = validator_key(number);
    network.submit(0, Transaction::sign(register, &key, true, &[0; 32]));
}

fn duty(network: &Network, member: usize) -> Duty {
    network.members[member].node.duty().unwrap().unwrap()
}

/// Everything that the page of the web app offers: start, reload, and stop.
#[test]
fn a_browser_can_be_a_validator_and_leave_without_a_trace() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 61);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    register(&mut network, 5);

    network.join_with(load(&spec, 100, Disk::new()), Some(5), true);
    network.connect(4, 0);
    network.connect(4, 2);
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    network.run(2_000);
    assert!(duty(&network, 4).votes);

    // With one server down, no block is possible without it
    network.crash(0);
    network.connect(4, 1);
    network.connect(4, 3);
    let height = network.members[1].node.tip().height;
    network.submit(1, transfer(2, 0, 0));
    network.run_until(height + 1);

    // The tab is loaded again, and the user takes a while to unlock the wallet
    network.members[4].validator = None;
    network.restart(4, &spec);
    assert!(network.members[4].node.is_missed().unwrap());
    (1..4).for_each(|other| network.connect(4, other));
    network.run(5_000);
    network.submit(1, transfer(2, 1, 0));
    network.run(20_000);
    assert_eq!(network.members[1].node.tip().height, height + 1);
    // Nobody has sent votes to a node that does not vote, so it has to connect again
    network.members[4].validator = Some(5);
    (1..4).for_each(|other| network.cut(4, other));
    let Member { node, engine, .. } = &mut network.members[4];
    node.vote_carefully(validator_key(5), [9; 32], Device::Phone)
        .unwrap();
    assert!(!node.is_missed().unwrap());
    *engine = Engine::new([5; 16], true, &ChainView::at(node, START));
    (1..4).for_each(|other| network.connect(4, other));
    assert!(duty(&network, 4).votes);
    network.run_until(height + 2);

    // Stop. It has to go on until the others do not need it anymore
    network.restart(0, &spec);
    (1..5).for_each(|other| network.connect(0, other));
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    network.members[4].node.leave();
    let start = network.now;
    while !duty(&network, 4).is_free() {
        assert!(network.now < start + 3 * PERIOD * 6_000);
        network.run(100);
    }
    network.members[4].node.stop_voting().unwrap();
    assert!(!network.members[4].node.is_missed().unwrap());
    let votes = network.browser_votes.len();
    assert!(votes > 4, "{votes}");
    network.run(2 * PERIOD * 6_000);
    network.run_until_elected(&[0, 1, 2, 3]);
    assert_eq!(network.browser_votes.len(), votes);
    assert_eq!(network.faults, []);
}

/// Everybody can see it in the chain, and it costs the validators nothing.
#[test]
fn check_ins_tell_what_a_validator_runs_on() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 62);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    register(&mut network, 5);
    network.join_with(load(&spec, 100, Disk::new()), Some(5), true);
    network.connect(4, 0);
    network.run_until_elected(&[0, 1, 2, 3, 5]);

    let node = &network.members[1].node;
    let blocks = (1..=node.tip().height).map(|n| node.store().block(n).unwrap().unwrap());
    let all: Vec<_> = blocks.flat_map(|block| block.transactions).collect();
    let is_check_in =
        |tx: &&Transaction| matches!(&tx.body.action, Action::Stake(a) if a.is_check_in());
    let devices: BTreeSet<_> = all
        .iter()
        .filter(is_check_in)
        .map(|tx| (tx.body.sender, tx.body.max_fee_per_gas.units()))
        .collect();
    let said = |n: usize| {
        let own = devices
            .iter()
            .filter(|(who, _)| *who == validator_address(n));
        own.map(|(_, device)| *device).collect::<Vec<_>>()
    };
    assert_eq!(said(5), [3]);
    // Without any money, a server cannot say it yet. Fees of its first block are enough
    let servers: Vec<_> = (0..4).flat_map(said).collect();
    assert!(servers.contains(&1));
    assert!(
        servers.iter().all(|device| [0, 1].contains(device)),
        "{servers:?}"
    );
}

/// The same wallet is open on a computer and a phone. Whoever checks in first goes on,
/// and the other one notices it.
#[test]
fn only_one_of_two_browsers_votes() {
    let spec = spec_with_stakes(4);
    // With one seed in five, a check below comes just when the devices take turns. Nobody
    // votes twice with any of them
    let mut network = Network::with_spec(&spec, 63);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    register(&mut network, 5);
    for member in [4, 5] {
        network.join_with(load(&spec, 100, Disk::new()), Some(5), true);
        (0..3).for_each(|other| network.connect(member, other));
    }
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    network.run(PERIOD * 6_000);
    let votes = [4, 5].map(|member| duty(&network, member).votes);
    assert_eq!(votes.iter().filter(|votes| **votes).count(), 1);
    assert!(!network.faults.is_empty());
    assert!(network.faults.iter().all(|fault| *fault == Fault::SameKey));

    // The first one is gone, so the other one takes over
    let (first, second) = if votes[0] { (4, 5) } else { (5, 4) };
    while !duty(&network, second).checked_in {
        network.run(100);
    }
    network.run(6_000);
    assert!(duty(&network, second).elsewhere);
    assert!(!duty(&network, first).elsewhere);
    network.crash(first);
    let start = network.now;
    while !duty(&network, second).votes {
        assert!(network.now < start + 3 * PERIOD * 6_000);
        network.run(100);
    }
    // It comes back without knowing that. Nobody votes twice, see `carry_out_now`
    network.restart(first, &spec);
    (0..3).for_each(|other| network.connect(first, other));
    network.run(PERIOD * 6_000);
    assert!(duty(&network, second).votes);
    assert!(!duty(&network, first).votes);
}

/// Three browsers with the same wallet, whose tabs and connections come and go at any
/// moment, sometimes with an empty storage.
#[test]
fn browsers_with_the_same_wallet_never_vote_against_each_other() {
    let spec = spec_with_stakes(4);
    let (mut total, mut takeovers) = (0, 0);
    for seed in 0..CHAOS_ROUNDS {
        let mut network = Network::with_spec(&spec, 180 + seed);
        network.run(6_000);
        network.submit(0, delegate(0, 0, 4, "200"));
        network.run_until_elected(&[0, 1, 2, 3]);
        register(&mut network, 5);
        for _ in 0..3 {
            network.join_with(load(&spec, 100, Disk::new()), Some(5), true);
        }
        let mut last = None;
        for _ in 0..120 {
            let (a, b) = (network.random(4) as usize, 4 + network.random(3) as usize);
            match network.random(16) {
                0 => network.cut(a, b),
                1 => network.crash(b),
                2 => {
                    network.members[b].disk.clear();
                    network.restart(b, &spec);
                    (0..4).for_each(|other| network.connect(b, other));
                }
                3 | 4 => {
                    network.restart(b, &spec);
                    (0..7)
                        .filter(|other| *other != b)
                        .for_each(|other| network.connect(b, other));
                }
                5..=7 => network.connect(a, b),
                _ => {}
            }
            let sender = network.random(4) as usize;
            network.pay(sender, sender);
            let pause = network.random(6_000);
            network.run(pause);

            let tips = network.members[4..]
                .iter()
                .map(|member| member.node.tip().id());
            let voting: Vec<_> = (4..).zip(tips).collect();
            let mut voting: Vec<_> = voting
                .into_iter()
                .filter(|(member, _)| network.members[*member].alive)
                .filter(|(member, _)| duty(&network, *member).votes)
                .collect();
            for (member, _) in &voting {
                if last.is_some_and(|last| last != *member) {
                    takeovers += 1;
                }
                last = Some(*member);
            }
            let count = voting.len();
            voting.dedup_by_key(|(_, tip)| *tip);
            assert_eq!(voting.len(), count, "two of them vote on the same block");
        }
        total += network.browser_votes.len();
        assert!(network.faults.iter().all(|fault| *fault == Fault::SameKey));
    }
    println!("{total} votes, {takeovers} takeovers");
    assert!(total > 0);
    if CHAOS_ROUNDS >= 8 {
        assert!(takeovers > 0, "always the same one voted");
    }
}

/// The worst moment for a power cut: everyone has promised to accept a block, but
/// nobody knows yet that it is final.
#[test]
fn validators_that_crash_together_finish_what_they_started() {
    let mut found = false;
    for moment in 0..12 {
        let mut network = Network::of_validators(4, 77);
        network.submit(0, transfer(1, 0, 0));
        network.run(6_000);
        for _ in 0..moment {
            network.run(100);
        }
        let locked = network.members.iter().filter(|member| {
            let ballot = member.node.store().ballot().unwrap();
            // Contains the block, which is by far the largest part
            member.node.tip().height == 0 && ballot.is_some_and(|b| b.len() > 5_000)
        });
        let all_locked = locked.count() == 4;
        let proposed = network.members[0].node.round_block();
        (0..4).for_each(|member| network.crash(member));
        // The waiting transactions are gone, so only the stored votes can lead to
        // a block
        network.run(10_000);
        (0..4).for_each(|member| network.restart(member, &spec(4)));
        network.connect_all(4);
        network.run(40_000);
        if all_locked {
            found = true;
            assert_eq!(network.heights(), [1; 4]);
            assert_eq!(network.members[0].node.tip().id(), proposed.unwrap());
        }
        network.assert_agreement();
    }
    assert!(found, "no moment was the worst one");
}

#[test]
fn an_invalid_proposal_gets_no_votes() {
    let mut network = Network::of_validators(4, 5);
    network.crash(1);
    // Slot 1 belongs to validator 1, which now sends handwritten messages
    network.run(6_100);
    let mut cheater = load(&spec(4), usize::MAX, Disk::new());
    cheater.submit(transfer(1, 0, 0)).unwrap();
    cheater.vote_with(validator_key(1), [0; 32]).unwrap();
    cheater.tick(1, true).unwrap();
    let id = cheater.round_block().unwrap();
    let block = {
        let chain = ChainView::at(&mut cheater, network.unix());
        kisi_net::Chain::block_with_id(&chain, &id)
            .unwrap()
            .unwrap()
    };
    let mut lie = block.clone();
    lie.header.state_root[0] ^= 1;
    let propose = |block: &Block| {
        let ballot = Ballot {
            height: 1,
            slot: 1,
            block: block.header.id(),
        };
        let hash = spec(4).hash();
        let proposal = Proposal::sign(ballot, None, &hash, &validator_key(1), &[0; 32]);
        Message::Proposal(NewProposal::new(proposal, block))
    };

    let hello = Hello {
        version: 3,
        genesis: spec(4).hash(),
        rules: spec(4).fingerprint(0),
        node: [0xee; 16],
        votes: true,
        tip: None,
        first_block: 1,
    };
    network.with(0, |engine, chain, now| {
        engine.connected(EVIL, false, chain, now)
    });
    let mut say = |message: &Message| {
        let output = network.with(0, |engine, chain, now| {
            engine.received(EVIL, &message.encode(), chain, now)
        });
        network.carry_out(0, output);
    };
    say(&Message::Hello(hello));
    say(&propose(&lie));
    // Nobody else has this transaction, so everybody has to ask for it
    say(&Message::BlockTransactions {
        block: lie.header.id(),
        transactions: lie.transactions.clone(),
    });
    // Only the first proposal of a slot counts, even if the second one is fine
    say(&propose(&block));
    assert!(matches!(
        network.faults[..],
        [Fault::InvalidBlock { slot: 1, .. }]
    ));
    assert_eq!(network.sent("Vote"), 0);
    // Whoever passes it on can still tell what is in it, so nobody blames another
    network.run(12_000);
    let disconnects = network.members.iter().flat_map(|m| &m.disconnects);
    assert_eq!(disconnects.count(), 0);
    // The others go on without it
    network.submit(0, transfer(2, 0, 0));
    network.run_until(1);
    assert_ne!(network.members[0].node.tip().id(), lie.header.id());
}

/// Nodes are updated one after the other before new rules apply. One is late.
#[test]
fn an_upgrade_does_not_stop_the_network() {
    let upgrade = Upgrade {
        slot: 20,
        rules: Some(Rules {
            community_percent: 50,
            ..Rules::default()
        }),
        validators: None,
        contracts: false,
        staking: None,
        extended: false,
        services: false,
        revised: false,
    };
    let new = ChainSpec::new(genesis(4), vec![upgrade]).unwrap();
    let mut network = Network::of_validators(4, 9);
    network.join_as(load(&spec(4), usize::MAX, Disk::new()), None);
    network.connect(4, 0);
    network.submit(0, transfer(1, 0, 0));
    network.run_until(1);
    for member in 0..3 {
        network.restart(member, &new);
        (0..5)
            .filter(|other| *other != member)
            .for_each(|b| network.connect(member, b));
        network.submit(member, transfer(1, member as u64 + 1, 0));
        network.run_until(member as u64 + 2);
    }
    assert!(network.now < 20 * 6_000);
    network.run(20 * 6_000 - network.now);
    assert_eq!(network.heights(), [4; 5]);

    // Validator 3 and the follower still have the old program
    network.submit(0, transfer(1, 4, 0));
    network.run(20_000);
    assert_eq!(network.heights(), [5, 5, 5, 4, 4]);
    assert_eq!(network.members[0].node.tip().version, 2);
    for old in [3, 4] {
        assert!(network.members[old].node.is_outdated());
        let reasons = &network.members[old].disconnects;
        assert!(reasons.contains(&DisconnectReason::OtherRules));
        // Nobody blames it, since that would lock it out for a while
        network.restart(old, &new);
        (0..3).for_each(|other| network.connect(old, other));
    }
    let blamed = |reason: &DisconnectReason| matches!(reason, DisconnectReason::Misbehaved(_));
    let mut reasons = network.members.iter().flat_map(|m| &m.disconnects);
    assert!(!reasons.any(blamed));
    network.run(10_000);
    network.assert_agreement();
    assert_eq!(network.heights(), [5; 5]);
}

/// The first message of one arrives when the new rules already apply.
#[test]
fn nodes_can_meet_at_the_moment_of_an_upgrade() {
    for seed in 0..20 {
        let mut network = Network::with_spec(&spec_with_contracts(4, 20), 100 + seed);
        network.run(20 * 6_000 - 200);
        for a in 0..4 {
            network.crash(a);
            network.restart(a, &spec_with_contracts(4, 20));
        }
        // Everybody calls everybody else a little later, up to the first second
        for a in 0..4 {
            for b in 0..a {
                network.connect(a, b);
                network.run(100);
            }
        }
        network.submit(0, create(0, 0));
        network.run(15_000);
        network.assert_agreement();
        assert!(network.heights()[0] == 1);
        let mut reasons = network.members.iter().flat_map(|m| &m.disconnects);
        assert!(!reasons.any(|reason| *reason == DisconnectReason::OtherRules));
    }
}

/// The upgrade comes while everything else goes on. Afterwards every builder shows a
/// link of its secrets, also after a crash, and small signatures travel like others.
#[test]
fn sessions_and_random_numbers_start_while_the_network_runs() {
    let slot = 45;
    let spec = spec_with_stakes_and(4, slot);
    let mut network = Network::with_spec(&spec, 77);
    // Only follows, and forgets old blocks
    network.join_as(load(&spec, 10, Disk::new()), None);
    network.connect(4, 0);
    network.connect(4, 1);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);

    let steps = vec![Step {
        to: account(9).address(),
        value: Amount::from_units(1),
        input: Vec::new(),
    }];
    let batch = |sender, nonce| {
        let mut body = transfer(sender, nonce, 0).body;
        body.action = Action::Batch {
            steps: steps.clone(),
        };
        account(sender).sign(body, nonce == 0, &[0; 32])
    };
    let not_yet = network.members[0].node.submit(batch(1, 0));
    assert!(
        not_yet
            .unwrap_err()
            .to_string()
            .contains("not supported yet")
    );
    while network.now < (slot - 1) * 6_000 {
        network.pay(1, 1);
        network.run(3_000);
    }
    assert!(!network.members[0].node.tip().has_random());

    // Two periods later, everybody has checked in with a link
    for _ in 0..2 * PERIOD {
        network.pay(2, 1);
        network.run(6_000);
    }
    let shown = |network: &Network| {
        let header = network.members[4].node.tip();
        assert!(header.has_random());
        assert_ne!(header.random.reveal, [0; 32]);
        header.random.mix
    };
    let mut mixes = BTreeSet::from([shown(&network)]);

    // A session: one large signature, then small ones before that is even in a block
    let owner = account(2);
    let keys = OneTimeKeys::new([5; 32], owner.address().as_bytes(), 0);
    let mut open = transfer(2, 0, 0).body;
    open.action = Action::Session(SessionAction::Open {
        root: keys.root(),
        expires: network.unix() + 3_600,
        limit: "5".parse().unwrap(),
        payments: true,
        targets: Vec::new(),
    });
    network.submit(3, owner.sign(open, true, &[0; 32]));
    let small = |nonce, value: &str| {
        let mut body = transfer(2, nonce, 0).body;
        body.gas_limit = 500_000;
        body.action = Action::Call {
            to: account(8).address(),
            value: value.parse().unwrap(),
            input: Vec::new(),
        };
        Transaction::sign_in_session(body, &keys, 0).unwrap()
    };
    for nonce in 1..=4 {
        network.submit(3, small(nonce, "1"));
    }
    // What still waits counts against the limit too
    let too_much = network.members[3].node.submit(small(5, "1"));
    assert!(too_much.unwrap_err().to_string().contains("not enough"));
    network.run(20_000);
    let paid = |network: &Network, member: usize| {
        let account = network.members[member].node.account(account(8).address());
        account.unwrap().balance
    };
    assert_eq!(paid(&network, 4), "4".parse().unwrap());

    // Account 3 pays the fee of somebody who has nothing
    network.submit(1, transfer(3, 0, 0));
    network.run(12_000);
    let mut gift = transfer(7, 0, 0).body;
    gift.action = Action::Sponsored {
        sponsor: account(3).address(),
        steps: vec![Step {
            to: account(9).address(),
            value: Amount::ZERO,
            input: Vec::new(),
        }],
    };
    let phrase = SeedPhrase::from_entropy(&[0; 32]);
    let sponsor = Account::new(&phrase, 3, 0).into_key();
    let gift = account(7).sign(gift, true, &[0; 32]);
    network.submit(4, gift.sign_as_sponsor(&sponsor, &[0; 32]).unwrap());
    network.run(15_000);
    let nonce = |member: usize| {
        let account = network.members[member].node.account(account(7).address());
        account.unwrap().nonce
    };
    assert_eq!((nonce(0), nonce(4)), (1, 1));

    // Everybody forgets what was only in memory, and still knows its secrets
    (0..4).for_each(|member| network.crash(member));
    for member in 0..4 {
        network.restart(member, &spec);
        (0..5)
            .filter(|other| *other != member)
            .for_each(|other| network.connect(member, other));
    }
    for _ in 0..PERIOD {
        network.pay(0, 1);
        network.run(12_000);
        mixes.insert(shown(&network));
    }
    assert!(mixes.len() as u64 > PERIOD / 2);
    network.run(10_000);
    network.assert_agreement();

    // Who comes later checks all of it, from before the upgrade on
    network.join_as(load(&spec, usize::MAX, Disk::new()), None);
    network.connect(5, 0);
    network.run(10_000);
    network.assert_agreement();
    assert_eq!(network.faults, []);
    let blamed = |reason: &DisconnectReason| matches!(reason, DisconnectReason::Misbehaved(_));
    let mut reasons = network.members.iter().flat_map(|m| &m.disconnects);
    assert!(!reasons.any(blamed));
}

/// The queue of a node must not hold what no block would take, or its owner waits for
/// nothing.
#[test]
fn a_node_refuses_what_no_block_would_take() {
    let mut network = Network::with_spec(&spec_with_stakes(4), 78);
    network.run(6_000);
    for sender in [1, 2] {
        network.submit(0, transfer(sender, 0, 0));
    }
    let owner = account(3);
    let keys = OneTimeKeys::new([5; 32], owner.address().as_bytes(), 0);
    let mut open = transfer(3, 0, 0).body;
    open.action = Action::Session(SessionAction::Open {
        root: keys.root(),
        expires: network.unix() + 60,
        limit: "5".parse().unwrap(),
        payments: true,
        targets: Vec::new(),
    });
    network.submit(0, owner.sign(open, true, &[0; 32]));
    network.run(12_000);
    let refused = |network: &mut Network, tx| match network.members[0].node.submit(tx) {
        Ok(_) => panic!("it was accepted"),
        Err(error) => error,
    };
    use InvalidTransaction as Invalid;

    // The receiver has no account yet, which costs more than usual
    let mut body = transfer(1, 1, 0).body;
    body.action = Action::Call {
        to: account(7).address(),
        value: Amount::from_units(1),
        input: Vec::new(),
    };
    body.gas_limit = 782_700;
    let required = 782_700 + NEW_ACCOUNT_GAS;
    let error = refused(&mut network, account(1).sign(body.clone(), false, &[0; 32]));
    let expected = Invalid::GasLimitTooLow { required };
    assert!(matches!(error, SubmitError::Invalid(error) if error == expected));

    // More gas than a whole block has
    let node = &network.members[0].node;
    let rules = node.spec().rules_at(node.next_slot()).clone();
    body.action = Action::Create {
        value: Amount::ZERO,
        init_code: NOTARY.to_vec(),
    };
    body.gas_limit = rules.gas_limit + 1;
    let error = refused(&mut network, account(1).sign(body, false, &[0; 32]));
    assert!(matches!(error, SubmitError::TooLargeForBlock));

    // Nor does a payment need it, which could run the code of the receiver
    let mut body = transfer(1, 1, 0).body;
    body.gas_limit = rules.gas_limit + 1;
    let error = refused(&mut network, account(1).sign(body, false, &[0; 32]));
    assert!(matches!(error, SubmitError::TooLargeForBlock));

    // A sponsor cannot promise the same money to several people
    let phrase = SeedPhrase::from_entropy(&[0; 32]);
    let sponsor = Account::new(&phrase, 1, 0).into_key();
    let gift = |sender, nonce| {
        let mut body = transfer(sender, nonce, 0).body;
        // 200 KISI at most
        body.max_fee_per_gas = Amount::from_units(100_000_000_000_000);
        body.action = Action::Sponsored {
            sponsor: account(1).address(),
            steps: vec![Step {
                to: account(9).address(),
                value: Amount::ZERO,
                input: Vec::new(),
            }],
        };
        let tx = account(sender).sign(body, nonce == 0, &[0; 32]);
        tx.sign_as_sponsor(&sponsor, &[0; 32]).unwrap()
    };
    for nonce in 1..5 {
        network.submit(0, gift(2, nonce));
    }
    let poor = Invalid::SponsorCannotPay;
    for tx in [gift(2, 5), gift(0, 0)] {
        let error = refused(&mut network, tx);
        assert!(matches!(error, SubmitError::Invalid(error) if error == poor));
    }

    // The session is over by now, although nobody has ended it
    let mut body = transfer(3, 1, 0).body;
    body.gas_limit = 200_000;
    let small = Transaction::sign_in_session(body, &keys, 0).unwrap();
    network.members[0].node.submit(small.clone()).unwrap();
    // Whoever changes the key may have lost the device with the session
    let mut body = transfer(3, 2, 0).body;
    let next = Account::new(&phrase, 3, 1);
    body.action = Action::RotateKey {
        new_key: next.public_key(),
    };
    network.submit(0, owner.sign(body, false, &[0; 32]));
    let mut body = transfer(3, 3, 0).body;
    body.gas_limit = 200_000;
    let late = Transaction::sign_in_session(body, &keys, 0).unwrap();
    let error = refused(&mut network, late);
    let over = Invalid::Session(SessionError::NotOpen);
    assert!(matches!(error, SubmitError::Invalid(error) if error == over));

    // Nobody hears of it, because the others are gone
    for member in 1..4 {
        network.cut(0, member);
    }
    network.crash(0);
    network.run(60_000);
    network.restart(0, &spec_with_stakes(4));
    (1..4).for_each(|other| network.connect(0, other));
    network.run(6_000);
    let error = refused(&mut network, small);
    assert!(matches!(error, SubmitError::Invalid(error) if error == over));
}

/// There are no blocks without transactions, so nothing tells a quiet network that
/// the time has come, except the clock.
#[test]
fn contracts_start_in_a_quiet_network() {
    let new = spec_with_contracts(4, 20);
    let mut network = Network::with_spec(&new, 12);
    network.join_as(load(&spec(4), usize::MAX, Disk::new()), None);
    network.connect(4, 0);
    network.submit(0, transfer(0, 0, 0));
    network.run_until(1);
    network.run(19 * 6_000 - network.now);
    let refused = network.members[0].node.submit(create(1, 0));
    assert!(matches!(
        refused,
        Err(SubmitError::Invalid(
            InvalidTransaction::ContractsNotSupported
        ))
    ));
    network.run(6_100);
    for sender in 1..4 {
        network.submit(sender - 1, create(sender, 0));
    }
    network.run(20_000);
    let height = network.members[0].node.tip().height;
    assert!(height > 1);
    // The old program stops at the last block that it understands
    assert!(network.members[4].node.is_outdated());
    assert_eq!(network.members[4].node.tip().height, 1);
    network.restart(4, &new);
    network.connect(4, 1);
    // One that comes later runs all contracts itself
    network.join_as(load(&new, usize::MAX, Disk::new()), None);
    network.connect(5, 2);
    network.run(10_000);
    network.assert_agreement();

    let outcomes = |member: &Member| {
        let heights = 1..=height;
        let of = heights.map(|height| {
            let block = member.node.store().block(height).unwrap().unwrap();
            member.node.outcomes(&block).unwrap()
        });
        of.collect::<Vec<_>>()
    };
    let expected = outcomes(&network.members[0]);
    let created: Vec<_> = expected
        .iter()
        .flatten()
        .filter_map(|o| o.created)
        .collect();
    assert_eq!(created.len(), 3);
    for member in 0..network.members.len() {
        // Also after a restart, from what is on the disk
        network.restart(member, &new);
        assert_eq!(outcomes(&network.members[member]), expected);
        let ledger = network.members[member].node.ledger();
        assert_eq!(ledger.code(created[0]).unwrap(), Some(vec![0]));
        assert_ne!(ledger.storage(created[0], [0; 32]).unwrap(), [0; 32]);
    }
    // The watched account created one of them
    let own = network.members[0].node.store().own_transactions().unwrap();
    let own = own[0].outcome.as_ref().unwrap();
    assert!(
        own.created
            .is_some_and(|address| created.contains(&address))
    );
    assert!(mentions(&own.receipt.logs[0], account(1).address()));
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

/// The other side once refused every new connection for a minute, because it
/// believed that the old one was still there.
#[test]
fn a_node_can_come_back_although_the_other_missed_its_departure() {
    for (caller, other) in [(0, 1), (1, 0)] {
        let mut network = Network::new(2, 8);
        network.connect(caller, other);
        network.run(5_000);
        network.cut_one_side(caller, other);
        // The same pauses as a real node
        let mut attempts = 0;
        for pause in [1_000, 2_000, 4_000] {
            network.run(pause);
            if network.members[caller].engine.peer_count() == 0 {
                network.connect(caller, other);
                attempts += 1;
            }
        }
        network.run(1_000);
        // The other side does not wait until it has noticed
        assert_eq!(attempts, 1);
        for member in &network.members {
            assert_eq!((member.engine.peer_count(), member.links.len()), (1, 1));
        }
    }
}

/// Somebody who claims to be another node must not push that one out.
#[test]
fn a_second_connection_does_not_replace_a_living_one() {
    let mut network = Network::new(2, 8);
    network.connect(1, 0);
    network.run(2_000);
    let before: Vec<_> = network.members[0].links.keys().copied().collect();
    for _ in 0..5 {
        network.connect(1, 0);
        network.run(3_000);
    }
    let after: Vec<_> = network.members[0].links.keys().copied().collect();
    assert_eq!(before, after);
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
    // It asked again, for all of them
    assert_eq!(network.sent("BlockTransactions"), 1);
    assert_eq!(network.sent("Block"), 0);
}

/// An outline of a state so small that it needs only one part.
fn one_part(entries: &[Entry]) -> Outline {
    Outline::new(|first, last| {
        let some = entries
            .iter()
            .filter(|(key, _)| (first..=last).contains(&key));
        Ok(some.cloned().collect())
    })
    .unwrap()
}

/// A network with elected validators that has existed for a while. `extra` accounts make
/// its state larger.
fn grown_network(seed: u8, extra: u32) -> (Network, ChainSpec) {
    grown_with(seed, (0..extra).map(numbered_address))
}

fn numbered_address(number: u32) -> Address {
    let hash = sha3_256(&[b"extra", &number.to_le_bytes()]);
    Address::from_bytes(*hash.first_chunk().unwrap())
}

/// Like [`grown_network`], with these accounts.
fn grown_with(seed: u8, extra: impl Iterator<Item = Address>) -> (Network, ChainSpec) {
    let mut genesis = genesis(4);
    let extra = extra.map(|address| (address, Amount::from_units(1)));
    genesis.balances.extend(extra);
    let upgrade = spec_with_stakes(4).upgrades()[0].clone();
    let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
    let mut network = Network::with_spec(&spec, seed);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    while network.members[0].node.store().snapshots().unwrap().len() < 2 {
        network.pay(1, 1);
        network.pay(2, 2);
        network.run(20_000);
    }
    network.run(20_000);
    (network, spec)
}

fn newest_checkpoint(network: &Network, member: usize) -> Checkpoint {
    let header = network.members[member].node.newest_snapshot().unwrap();
    Checkpoint::from(&header.unwrap())
}

/// A new node that starts from a snapshot.
fn latecomer(spec: &ChainSpec, checkpoint: Checkpoint) -> Node<RecentStore> {
    let mut node = load(spec, usize::MAX, Disk::new());
    node.trust(checkpoint, true).unwrap();
    node.start_from_checkpoint();
    node
}

fn assert_same_state(network: &Network, a: usize, b: usize) {
    let [a, b] = [a, b].map(|member| &network.members[member].node);
    let entries = |node: &Node<RecentStore>| {
        let height = node.tip().height;
        node.store().entries(height, &[0; 32], &[0xff; 32]).unwrap()
    };
    assert_eq!(a.tip(), b.tip());
    assert!(entries(a) == entries(b), "the states are different");
}

#[test]
fn a_new_node_starts_from_a_snapshot() {
    let (mut network, spec) = grown_network(31, 0);
    let checkpoint = newest_checkpoint(&network, 0);
    assert!(checkpoint.height > 5, "{checkpoint}");
    let before = network.sent("Block");
    network.join_as(latecomer(&spec, checkpoint), None);
    assert_eq!(network.members[4].node.arrived(), Some(0.0));
    network.connect(4, 1);
    network.connect(4, 2);
    network.run(3_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 4);
    let node = &network.members[4].node;
    assert_eq!(node.arrived(), None);
    assert_eq!(node.store().first_block().unwrap(), checkpoint.height + 1);
    let missing = node.tip().height - checkpoint.height;
    assert_eq!(network.sent("Block") - before, missing as usize);
    assert_eq!(network.sent("SnapshotPart"), 1);

    // It is a full member from now on, also after a restart
    for round in 0..3 {
        network.pay(4, 3);
        network.pay(1, 1);
        network.run(20_000);
        network.assert_agreement();
        assert_same_state(&network, 0, 4);
        if round == 1 {
            network.restart(4, &spec);
            network.connect(4, 3);
        }
    }

    // And others can start from it
    network.join_as(latecomer(&spec, checkpoint), None);
    network.connect(5, 4);
    network.run(3_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 5);
    assert!(network.members.iter().all(|m| m.disconnects.is_empty()));
}

/// A browser forgets old blocks much sooner than the snapshots that it keeps.
#[test]
fn a_snapshot_outlives_its_block() {
    let (mut network, spec) = grown_network(31, 0);
    let few = load(&spec, 2, Disk::new());
    network.join_as(few, None);
    let member = network.members.len() - 1;
    network.connect(member, 0);
    network.run(60_000);
    for _ in 0..4 {
        network.pay(1, 1);
        network.run(20_000);
    }
    let checkpoint = newest_checkpoint(&network, 0);
    let store = network.members[member].node.store();
    assert!(store.first_block().unwrap() > checkpoint.height);
    assert!(store.block(checkpoint.height).unwrap().is_none());

    for again in [false, true] {
        if again {
            // From what it has written
            network.restart(member, &spec);
        }
        let slot = network.members[member].node.tip().slot;
        let hello = hello_of(&spec, slot, 0xee);
        introduce(&mut network, member, EVIL, hello);
        let mut ask = |block| {
            let output = tell(&mut network, member, EVIL, &Message::GetSnapshot(block));
            match &output[..] {
                [Output::Send(EVIL, Message::Snapshot { content, .. })] => content.clone(),
                _ => panic!("{output:?}"),
            }
        };
        assert_eq!(ask([7; 32]), None);
        let (header, _) = ask(checkpoint.id).expect("it has this one");
        assert_eq!(Checkpoint::from(&header), checkpoint);
        assert_eq!(newest_checkpoint(&network, member), checkpoint);
    }
}

#[test]
fn a_large_snapshot_survives_a_bad_connection() {
    let (mut network, spec) = grown_network(32, 12_000);
    let checkpoint = newest_checkpoint(&network, 0);
    network.join_as(latecomer(&spec, checkpoint), None);
    let mut seen = BTreeSet::new();
    let mut peer = 0;
    while let Some(arrived) = network.members[4].node.arrived() {
        seen.insert((arrived * 100.0) as u32);
        assert!(network.now < 10_000_000, "{seen:?}");
        // Never connected for long, and never to more than two
        network.connect(4, peer % 4);
        network.connect(4, (peer + 1) % 4);
        network.run(300);
        network.cut(4, peer % 4);
        peer += 1;
    }
    // Something of it has arrived in most of these moments, and was not lost again
    assert!(seen.len() > 3, "{seen:?}");
    network.connect(4, 0);
    network.run(10_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 4);
    let parts = network.sent("SnapshotPart");
    // Each one again at most a few times
    introduce(&mut network, 0, EVIL, hello_of(&spec, 1, 0xee));
    let output = tell(&mut network, 0, EVIL, &Message::GetSnapshot(checkpoint.id));
    let [Output::Send(EVIL, Message::Snapshot { content, .. })] = &output[..] else {
        panic!("{output:?}");
    };
    let needed = content.as_ref().unwrap().1.len() as usize;
    assert!((needed..5 * needed).contains(&parts), "{parts}");
}

/// Anybody can find accounts or storage slots whose keys start with the same bits. They
/// all end up in one part, which does not fit into one message then.
#[cfg(not(target_arch = "wasm32"))] // Needs several threads to find them quickly
#[test]
fn a_part_of_a_snapshot_can_be_larger_than_a_message() {
    let same_part = |address: &Address| {
        let key = tagged_hash("KISI-v1/state-key", &[&[0], address.as_bytes(), &[]]);
        key[0] == 0 && key[1] < 32
    };
    let crowded: Vec<Address> = std::thread::scope(|scope| {
        let found = [0u32, 1, 2, 3].map(|quarter| {
            let all = (quarter * 4_000_000..).take(4_000_000);
            scope.spawn(move || {
                all.map(numbered_address)
                    .filter(same_part)
                    .collect::<Vec<_>>()
            })
        });
        found
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    let (mut network, spec) = grown_with(39, crowded.iter().copied());
    let checkpoint = newest_checkpoint(&network, 0);
    let node = &network.members[0].node;
    let (first, mut last) = ([0; 32], [0xff; 32]);
    (last[0], last[1]) = (0, 31);
    let entries = node
        .store()
        .entries(checkpoint.height, &first, &last)
        .unwrap();
    let len = borsh::to_vec(&entries).unwrap().len();
    assert!(len > MAX_MESSAGE_LEN + 150_000, "{len}");

    network.join_as(latecomer(&spec, checkpoint), None);
    network.connect(4, 1);
    let start = network.now;
    while network.members[4].node.arrived().is_some() {
        assert!(network.now < start + 400_000);
        network.run(10_000);
    }
    network.run(10_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 4);
    assert!(network.members.iter().all(|m| m.disconnects.is_empty()));
}

/// Nodes that are too new or too old to have the snapshot must not keep anybody from
/// joining.
#[test]
fn without_a_snapshot_a_node_checks_all_blocks() {
    let (mut network, spec) = grown_network(33, 0);
    let tip = Checkpoint::from(network.members[0].node.tip());
    assert_ne!(tip, newest_checkpoint(&network, 0));
    network.join_as(latecomer(&spec, tip), None);
    // Without anybody to ask, it only waits
    network.run(60_000);
    assert!(network.members[4].node.arrived().is_some());
    network.connect(4, 0);
    network.connect(4, 1);
    network.run(10_000);
    assert!(network.members[4].node.arrived().is_some());
    network.run(20_000);
    network.assert_agreement();
    assert_eq!(network.members[4].node.store().first_block().unwrap(), 1);
    assert!(network.members[4].disconnects.is_empty());
}

/// Whoever could vote in the past may have nothing to lose anymore, and sell the key.
#[test]
fn old_validators_cannot_lead_a_new_node_astray() {
    let (mut network, spec) = grown_network(34, 0);
    // The same people, but another history. It is as valid as the real one, and longer
    let (mut other, _) = grown_network(35, 0);
    for _ in 0..30 {
        other.pay(3, 3);
        other.run(7_000);
    }
    // Otherwise some of its blocks would come from the future
    while network.now <= other.now {
        network.run(10_000);
    }
    let checkpoint = newest_checkpoint(&network, 0);
    assert!(other.members[0].node.tip().height > checkpoint.height);
    let false_disk = other.members[0].disk.clone();
    // Their nodes do not tell anybody that they are different
    let join_liar = |network: &mut Network| {
        network.join_as(load(&spec, usize::MAX, false_disk.clone()), None);
        network.members.len() - 1
    };
    network.has_liars = true;
    let liar = join_liar(&mut network);
    let join = |network: &mut Network, node| {
        network.join_as(node, None);
        network.members.len() - 1
    };

    // Without a checkpoint, there is no way to tell
    let naive = join(&mut network, load(&spec, usize::MAX, Disk::new()));
    network.connect(naive, liar);
    network.run(12_000);
    assert_eq!(
        network.members[naive].node.tip(),
        network.members[liar].node.tip()
    );

    // With one, it notices in time
    let mut node = load(&spec, usize::MAX, Disk::new());
    node.trust(checkpoint, true).unwrap();
    let careful = join(&mut network, node);
    network.connect(careful, liar);
    network.run(12_000);
    assert_eq!(network.sent("GetSnapshot"), 0);
    let node = &network.members[careful].node;
    assert_eq!(node.tip().height, checkpoint.height - 1);
    assert!(!node.is_anchored());
    assert!(
        network.members[careful]
            .disconnects
            .contains(&DisconnectReason::OtherBranch)
    );
    let is_behind = |network: &mut Network| {
        network.with(careful, |engine, chain, _| Ok(engine.is_behind(chain)))
    };
    assert!(is_behind(&mut network));

    // The honest ones have other blocks before that, so it has to start over
    for _ in 0..10 {
        network.connect(careful, 0);
        network.connect(careful, liar);
        network.run(20_000);
    }
    let node = &network.members[careful].node;
    assert!(node.is_anchored());
    assert_eq!(node.tip(), network.members[0].node.tip());
    assert!(!is_behind(&mut network));

    // The liar cannot deliver the snapshot either, and its data are of no use
    let cautious = join(&mut network, latecomer(&spec, checkpoint));
    network.connect(cautious, liar);
    network.run(10_000);
    assert_eq!(network.members[cautious].node.tip().height, 0);
    network.connect(cautious, 2);
    network.run(5_000);
    assert_eq!(
        network.members[cautious].node.tip(),
        network.members[0].node.tip()
    );
    let mut fooled = load(&spec, usize::MAX, false_disk);
    assert!(fooled.trust(checkpoint, true).is_err());
}

/// A machine with a copy of the wallet knows nothing about the votes of the first one.
#[test]
fn a_validator_with_a_snapshot_listens_first() {
    let (mut network, spec) = grown_network(36, 0);
    let checkpoint = newest_checkpoint(&network, 0);
    network.join_as(latecomer(&spec, checkpoint), Some(2));
    network.connect(4, 0);
    network.connect(4, 1);
    network.run(5_000);
    assert_eq!(network.members[4].node.tip(), network.members[0].node.tip());
    assert!(network.members[4].node.is_listening());
    // Also if it was stopped before it was sure
    network.restart(4, &spec);
    assert!(network.members[4].node.is_validator());
    network.connect(4, 0);
    network.connect(4, 1);
    network.run(5_000);
    network.pay(1, 1);
    network.run(10_000);
    assert!(network.members[4].node.is_listening());
    let cheated = network
        .faults
        .iter()
        .any(|fault| matches!(fault, Fault::DoubleVote { .. }));
    assert!(!cheated, "{:?}", network.faults);
}

/// A device that skips blocks cannot know who has voted with its key in the meantime.
#[test]
fn a_browser_forgets_its_claim_with_a_snapshot() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 37);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "150"));
    register(&mut network, 4);
    let join = |network: &mut Network| {
        network.join_with(load(&spec, usize::MAX, Disk::new()), Some(4), true);
        let member = network.members.len() - 1;
        (0..4).for_each(|other| network.connect(member, other));
        member
    };
    let first = join(&mut network);
    network.run_until_elected(&[0, 1, 2, 3, 4]);
    network.run(PERIOD * 6_000);
    assert!(duty(&network, first).votes);
    // It disappears, and another one takes over
    network.crash(first);
    let second = join(&mut network);
    for _ in 0..60 {
        network.pay(1, 1);
        network.run(12_000);
    }
    assert!(duty(&network, second).votes);
    let checkpoint = newest_checkpoint(&network, 0);
    network.restart(first, &spec);
    let member = &mut network.members[first];
    assert!(checkpoint.height > member.node.tip().height);
    member.node.trust(checkpoint, true).unwrap();
    member.node.start_from_checkpoint();
    (0..4).for_each(|other| network.connect(first, other));
    // Even before the next check-in tells that somebody else is there
    while network.members[first].node.arrived().is_some() {
        network.run(100);
    }
    assert!(!duty(&network, first).votes);
    for _ in 0..5 {
        network.pay(1, 1);
        network.run(6_000);
        assert!(!duty(&network, first).votes);
    }
    // Votes of both would have been noticed by the simulation
    assert_eq!(
        network.members[first].node.tip(),
        network.members[0].node.tip()
    );
    assert!(network.members[first].node.store().first_block().unwrap() > checkpoint.height);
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
        // Lets some slots pass, so that there is room for claims about higher blocks
        network.now += 60_000;
        let now = network.now;
        let mut attack = Self { network, now };
        attack.network.with(0, |engine, chain, now| {
            engine.connected(EVIL, false, chain, now)
        });
        attack
    }

    fn hello(&self) -> Hello {
        Hello {
            version: 3,
            genesis: spec(1).hash(),
            rules: spec(1).fingerprint(0),
            node: [0xee; 16],
            votes: false,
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
    fn next_block(&self) -> (Block, Certificate) {
        let mut other = new_node(usize::MAX);
        for height in 1..=3 {
            let block = self.network.members[0].node.store().block(height);
            other.import(&block.unwrap().unwrap(), None).unwrap();
        }
        other.vote_with(validator_key(0), [0; 32]).unwrap();
        other.submit(transfer(1, 0, 0)).unwrap();
        let slot = other.tip().slot + 1;
        other.tick(slot, true).unwrap();
        let block = other.store().block(4).unwrap().unwrap();
        (block, other.store().certificate(4).unwrap().unwrap())
    }

    fn announcement(&self) -> NewBlock {
        let (block, certificate) = self.next_block();
        NewBlock::new(&block, certificate)
    }
}

/// What the only validator would sign to make this block final.
fn precommit(height: u64, slot: u64, block: Hash, key: &SecretKey) -> Certificate {
    let ballot = Ballot {
        height,
        slot,
        block,
    };
    let network = spec(1).hash();
    let vote = Vote::sign(VoteKind::Precommit, ballot, &network, (0, key), &[0; 32]);
    Certificate {
        slot,
        signatures: vec![(0, vote.signature)],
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

/// Everything about a snapshot is checked, no matter who sends it.
#[test]
fn a_false_snapshot_is_refused() {
    let (network, spec) = grown_network(38, 0);
    let honest = &network.members[0].node;
    let checkpoint = newest_checkpoint(&network, 0);
    let block = checkpoint.id;
    let header = honest.store().header(checkpoint.height).unwrap().unwrap();
    let state = honest
        .store()
        .entries(checkpoint.height, &[0; 32], &[0xff; 32]);
    let entries = state.unwrap();
    let outline = one_part(&entries);
    assert_eq!(outline.root(), Some(header.state_root));

    // Speaks for itself, because the other helpers belong to another network
    let start = |version: u8| {
        let mut network = Network::new(0, 39);
        network.members.clear();
        network.now = 10_000_000;
        network.join_as(latecomer(&spec, checkpoint), None);
        let hello = Hello {
            version: 3,
            genesis: spec.hash(),
            rules: spec.fingerprint(1_000),
            node: [&[0xee; 12][..], b"kv0", &[version]]
                .concat()
                .try_into()
                .unwrap(),
            votes: false,
            tip: None,
            first_block: 1,
        };
        network.with(0, |engine, chain, now| {
            engine.connected(EVIL, false, chain, now)
        });
        let output = say(&mut network, &Message::Hello(hello));
        (network, output)
    };
    fn say(network: &mut Network, message: &Message) -> Vec<Output> {
        let bytes = message.encode();
        network.with(0, |engine, chain, now| {
            engine.received(EVIL, &bytes, chain, now)
        })
    }
    let asks = |output: &[Output], message| output.contains(&Output::Send(EVIL, message));
    let first = Message::GetSnapshotPart { block, number: 0 };
    let offer = |header: &Header, outline: &Outline| Message::Snapshot {
        block,
        content: Some((header.clone(), outline.clone())),
    };
    let part = |number, entries: &[Entry]| Message::SnapshotPart {
        block,
        number,
        entries: Some(entries.to_vec()),
    };

    // Programs from before do not know these messages, and would hang up
    let (_, output) = start(4);
    assert!(!is_disconnected(&output));
    assert!(!asks(&output, Message::GetSnapshot(block)));

    // The right one, for comparison. What was not requested is ignored
    let (mut network, output) = start(5);
    assert!(asks(&output, Message::GetSnapshot(block)));
    assert_eq!(say(&mut network, &part(0, &entries)), []);
    assert!(asks(
        &say(&mut network, &offer(&header, &outline)),
        first.clone()
    ));
    assert_eq!(say(&mut network, &offer(&header, &outline)), []);
    assert_eq!(say(&mut network, &part(1, &entries)), []);
    assert_eq!(network.members[0].node.tip().height, 0);
    say(&mut network, &part(0, &entries));
    assert_eq!(*network.members[0].node.tip(), header);
    assert_eq!(say(&mut network, &part(0, &entries)), []);

    // Another block with the same state, another state, or both
    let mut later = header.clone();
    later.slot += 1;
    let mut other = header.clone();
    other.state_root[0] ^= 1;
    let mut richer = entries.clone();
    richer[0].1[0] ^= 1;
    let rich = one_part(&richer);
    let mut consistent = header.clone();
    consistent.state_root = rich.root().unwrap();
    for lie in [
        offer(&later, &outline),
        offer(&other, &outline),
        offer(&header, &rich),
        offer(&consistent, &rich),
    ] {
        let (mut network, _) = start(5);
        assert!(misbehaved(&say(&mut network, &lie)));
        assert!(network.members[0].node.arrived().is_some());
    }
    for lie in [&richer[..], &entries[1..], &[]] {
        let (mut network, _) = start(5);
        say(&mut network, &offer(&header, &outline));
        assert!(misbehaved(&say(&mut network, &part(0, lie))));
        assert_eq!(network.members[0].node.tip().height, 0);
    }
    // Nobody can keep the others waiting
    let (mut network, _) = start(5);
    network.now += 31_000;
    let output = network.with(0, |engine, chain, now| engine.tick(chain, now));
    assert!(is_disconnected(&output));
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
    assert_eq!(reason(&|h| h.version = 2), DisconnectReason::OtherVersion);
    assert_eq!(reason(&|h| h.rules = [0; 32]), DisconnectReason::OtherRules);
    assert_eq!(
        reason(&|h| h.genesis = [0; 32]),
        DisconnectReason::OtherNetwork
    );
    // Connected to itself
    let itself = *b"\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01kv0\x06";
    assert_eq!(reason(&|h| h.node = itself), DisconnectReason::Duplicate);

    assert!(misbehaved(&Attack::new().send(&Message::GetWaiting)));
    assert!(misbehaved(&Attack::new().send_bytes(b"garbage")));
    assert!(misbehaved(&Attack::new().send_bytes(&[])));
    let mut silent = Attack::new();
    assert!(!is_disconnected(&silent.tick_after(9_000)));
    assert!(is_disconnected(&silent.tick_after(11_000)));
}

/// Nobody can check blocks of validators that were elected later. But then the
/// claim must not have any power either.
#[test]
fn a_claim_about_unknown_validators_is_only_a_hint() {
    let mut attack = Attack::new();
    let (mut block, certificate) = attack.next_block();
    block.header.validators_root = [7; 32];
    block.header.height = 8;
    let mut hello = attack.hello();
    hello.tip = Some((block.header.clone(), certificate.clone()));
    let output = attack.send(&Message::Hello(hello));
    let asks = |output: &[Output]| {
        let asked = Output::Send(EVIL, Message::GetBlocks { from: 4 });
        output.contains(&asked)
    };
    assert!(asks(&output));
    // The validator goes on as if nobody had said anything
    let member = &mut attack.network.members[0];
    member.node.submit(transfer(1, 0, 0)).unwrap();
    attack.tick_after(6_000);
    assert_eq!(attack.network.members[0].node.tip().height, 4);
    let mut announcement = NewBlock::new(&block, certificate.clone());
    announcement.header.height = 9;
    assert!(!is_disconnected(
        &attack.send(&Message::NewBlock(announcement))
    ));
    // It never shows any of its blocks
    assert!(!attack.is_behind());
    assert_eq!(attack.network.members[0].engine.best_height(), 0);
    assert!(is_disconnected(&attack.tick_after(30_000)));

    // Such blocks do not help either
    let mut attack = Attack::new();
    let mut hello = attack.hello();
    hello.tip = Some((block.header.clone(), certificate.clone()));
    assert!(asks(&attack.send(&Message::Hello(hello))));
    let headers = vec![block.header];
    let lie = Message::Headers {
        headers,
        certificate,
    };
    assert!(misbehaved(&attack.send(&lie)));
}

/// If a mere claim were enough, anyone could keep the validator waiting forever.
#[test]
fn nobody_can_fake_a_longer_chain() {
    let (real, certificate) = Attack::new().next_block();
    let mut header = real.header.clone();
    header.height = 8;
    let stranger = SecretKey::ml_dsa_44(&[1; 32]);
    let forged = precommit(header.height, header.slot, header.id(), &stranger);
    let empty = Certificate {
        slot: header.slot,
        signatures: vec![],
    };

    for certificate in [certificate.clone(), forged, empty] {
        let mut attack = Attack::new();
        let mut hello = attack.hello();
        hello.tip = Some((header.clone(), certificate.clone()));
        assert!(misbehaved(&attack.send(&Message::Hello(hello))));
        assert!(!attack.is_behind());

        let mut attack = Attack::new().introduce();
        let new = NewBlock {
            header: header.clone(),
            certificate,
            transactions: vec![],
        };
        assert!(misbehaved(&attack.send(&Message::NewBlock(new))));
        assert!(!attack.is_behind());
    }

    // Even the validator cannot announce a block from the future
    let mut attack = Attack::new().introduce();
    let mut future = NewBlock::new(&real, certificate);
    let header = &mut future.header;
    header.slot += 1_000;
    future.certificate = precommit(4, header.slot, header.id(), &validator_key(0));
    assert!(misbehaved(&attack.send(&Message::NewBlock(future))));
}

#[test]
fn a_peer_that_withholds_a_block_is_dropped() {
    let mut attack = Attack::new().introduce();
    let new = attack.announcement();
    let request = attack.send(&Message::NewBlock(new));
    let asks = matches!(
        request[..],
        [Output::Send(EVIL, Message::GetBlockTransactions { .. })]
    );
    assert!(asks, "{request:?}");
    assert!(attack.is_behind());
    assert!(is_disconnected(&attack.tick_after(11_000)));
    assert!(!attack.is_behind());
}

#[test]
fn a_block_with_other_transactions_is_not_accepted() {
    let answer = |attack: &Attack, transactions: &[Transaction]| Message::BlockTransactions {
        block: attack.next_block().0.header.id(),
        transactions: transactions.to_vec(),
    };
    let mut attack = Attack::new().introduce();
    let new = attack.announcement();
    attack.send(&Message::NewBlock(new.clone()));
    // Asks again, for all of them, in case the peer was honest
    let wrong = answer(&attack, &[transfer(2, 0, 0)]);
    let output = attack.send(&wrong);
    let asks = matches!(
        output[..],
        [Output::Send(EVIL, Message::GetBlockTransactions { .. })]
    );
    assert!(asks, "{output:?}");
    assert!(misbehaved(&attack.send(&wrong)));
    assert_eq!(attack.network.heights(), [3]);

    let mut attack = Attack::new().introduce();
    attack.send(&Message::NewBlock(new));
    let nothing = answer(&attack, &[]);
    // Could be the answer to an earlier request, which is no reason to blame anybody
    let transactions = attack.next_block().0.transactions;
    let twice = answer(&attack, &[&transactions[..], &transactions[..]].concat());
    assert_eq!(attack.send(&nothing), []);
    assert_eq!(attack.send(&twice), []);
    let right = answer(&attack, &transactions);
    assert!(!is_disconnected(&attack.send(&right)));
    assert_eq!(attack.network.heights(), [4]);
}

/// The list of ids has no signature of its own. So somebody who passes a message on could
/// replace it.
#[test]
fn an_announcement_with_other_ids_is_not_used() {
    let mut attack = Attack::new().introduce();
    let mut new = attack.announcement();
    new.transactions.push([7; 32]);
    assert!(misbehaved(&attack.send(&Message::NewBlock(new))));
    assert_eq!(attack.network.heights(), [3]);
}

#[test]
fn a_proposal_with_other_ids_leaves_room_for_the_right_one() {
    const OTHER: PeerId = 667;
    let (mut network, slot) = listener();
    introduce(&mut network, 0, OTHER, hello_of(&spec(1), 0, 0xdd));
    let (new, block) = propose(&network, slot, 0);
    let id = block.header.id();
    let mut lists = vec![vec![], vec![[7; 32]], vec![new.transactions[0]; 8_000]];
    lists.push([&new.transactions[..], &[[7; 32]]].concat());
    for transactions in lists {
        let wrong = NewProposal {
            transactions,
            ..new.clone()
        };
        let output = tell(&mut network, 0, EVIL, &Message::Proposal(wrong));
        assert_eq!(output, []);
    }
    tell(&mut network, 0, OTHER, &Message::Proposal(new.clone()));
    let answer = Message::BlockTransactions {
        block: id,
        transactions: block.transactions,
    };
    tell(&mut network, 0, OTHER, &answer);
    assert_eq!(network.members[0].node.round_block(), Some(id));
}

/// Whoever announces something first must not decide whether this node gets it.
#[test]
fn a_peer_that_keeps_transactions_back_is_not_waited_for() {
    const OTHER: PeerId = 667;
    let asks = |output: &[Output], peer| {
        let mut output = output.iter();
        output.any(|action| {
            matches!(action, Output::Send(id, Message::GetBlockTransactions { .. }) if *id == peer)
        })
    };
    let tick = |network: &mut Network, pause| {
        network.now += pause;
        network.with(0, |engine, chain, now| engine.tick(chain, now))
    };
    // The other one sends the proposal, only offers it, or is the only one left
    for case in 0..3 {
        let (mut network, slot) = listener();
        introduce(&mut network, 0, OTHER, hello_of(&spec(1), 0, 0xdd));
        let (new, block) = propose(&network, slot, 0);
        let proposal = Message::Proposal(new);
        let output = tell(&mut network, 0, EVIL, &proposal);
        assert!(asks(&output, EVIL), "{output:?}");
        let offer = Message::HaveVotes(vec![sha3_256(&[&proposal.encode()])]);
        let second = if case == 1 { &offer } else { &proposal };
        let output = tell(&mut network, 0, OTHER, second);
        assert_eq!(output, []);
        let output = if case == 2 {
            network.with(0, |engine, chain, now| {
                engine.disconnected(EVIL, chain, now)
            })
        } else {
            assert!(!asks(&tick(&mut network, 1_000), OTHER));
            tick(&mut network, 1_500)
        };
        assert!(asks(&output, OTHER), "case {case}: {output:?}");
        let answer = Message::BlockTransactions {
            block: block.header.id(),
            transactions: block.transactions,
        };
        tell(&mut network, 0, OTHER, &answer);
        let node = &network.members[0].node;
        assert_eq!(node.round_block(), Some(block.header.id()));
    }

    // The same for a final block, also if the first one sends wrong transactions
    for lies in [false, true] {
        let mut attack = Attack::new().introduce();
        let new = attack.announcement();
        let block = attack.next_block().0;
        let network = &mut attack.network;
        introduce(network, 0, OTHER, hello_of(&spec(1), 0, 0xdd));
        tell(network, 0, EVIL, &Message::NewBlock(new.clone()));
        tell(network, 0, OTHER, &Message::NewBlock(new));
        let answer = |transactions: &[Transaction]| Message::BlockTransactions {
            block: block.header.id(),
            transactions: transactions.to_vec(),
        };
        let output = if lies {
            let wrong = answer(&[transfer(2, 0, 0)]);
            tell(network, 0, EVIL, &wrong);
            let output = tell(network, 0, EVIL, &wrong);
            assert!(misbehaved(&output));
            output
        } else {
            tick(network, 2_500)
        };
        assert!(asks(&output, OTHER), "{output:?}");
        tell(network, 0, OTHER, &answer(&block.transactions));
        assert_eq!(network.heights(), [4]);
    }
}

/// Blocks that were asked for need the proof first.
#[test]
fn a_download_has_to_match_its_proof() {
    let (block, certificate) = Attack::new().next_block();
    let headers = |headers: Vec<_>| Message::Headers {
        headers,
        certificate: certificate.clone(),
    };
    // Claims to have block 4, without announcing it
    let start = || {
        let mut attack = Attack::new();
        let mut hello = attack.hello();
        hello.tip = Some((block.header.clone(), certificate.clone()));
        let output = attack.send(&Message::Hello(hello));
        let asks = |action: &Output| {
            let expected = Message::GetBlocks { from: 4 };
            *action == Output::Send(EVIL, expected)
        };
        assert!(output.iter().any(asks), "{output:?}");
        attack
    };
    let good = headers(vec![block.header.clone()]);

    let mut attack = start();
    assert!(!is_disconnected(&attack.send(&good)));
    assert!(!is_disconnected(
        &attack.send(&Message::Block(block.clone()))
    ));
    assert_eq!(attack.network.heights(), [4]);

    let mut attack = start();
    // Without the proof, a block is ignored
    assert_eq!(attack.send(&Message::Block(block.clone())), []);
    assert_eq!(attack.network.heights(), [3]);
    attack.send(&good);
    let mut fake = block.clone();
    fake.transactions = vec![transfer(2, 0, 0)];
    assert!(misbehaved(&attack.send(&Message::Block(fake))));

    let mut attack = start();
    attack.send(&good);
    let mut other = block.clone();
    other.header.gas_used += 1;
    assert!(misbehaved(&attack.send(&Message::Block(other))));

    // The proof is for block 4, but the header before it does not lead there
    let earlier = attack.network.members[0].node.store().header(2);
    let gap = vec![earlier.unwrap().unwrap(), block.header.clone()];
    assert!(misbehaved(&start().send(&headers(gap))));
    assert!(misbehaved(&start().send(&headers(vec![]))));
    let mut changed = block.header.clone();
    changed.gas_used += 1;
    assert!(misbehaved(&start().send(&headers(vec![changed]))));
}

/// Damages valid messages at random. The node may drop the peer, but it must
/// neither panic nor accept a block.
#[test]
fn damaged_messages_never_crash_a_node() {
    let mut attack = Attack::new().introduce();
    let (block, certificate) = attack.next_block();
    let id = block.header.id();
    let ballot = Ballot {
        height: 4,
        slot: block.header.slot,
        block: id,
    };
    let (key, chain) = (validator_key(0), spec(1).hash());
    let vote = |kind| Message::Vote(Vote::sign(kind, ballot, &chain, (0, &key), &[0; 32]));
    let polka = Certificate {
        slot: block.header.slot,
        signatures: precommit(4, 1, id, &key).signatures,
    };
    let propose = |polka| {
        let proposal = Proposal::sign(ballot, polka, &chain, &key, &[0; 32]);
        Message::Proposal(NewProposal::new(proposal, &block))
    };
    let tx = transfer(1, 0, 0);
    let mut hello = attack.hello();
    hello.tip = Some((block.header.clone(), certificate.clone()));
    let messages = [
        Message::Hello(hello),
        Message::GetBlocks { from: 1 },
        Message::Headers {
            headers: vec![block.header.clone()],
            certificate: certificate.clone(),
        },
        Message::Block(block.clone()),
        Message::NewBlock(NewBlock::new(&block, certificate)),
        propose(None),
        propose(Some(polka)),
        vote(VoteKind::Prevote),
        vote(VoteKind::Precommit),
        Message::GetBlockTransactions {
            block: id,
            positions: vec![0],
        },
        Message::BlockTransactions {
            block: id,
            transactions: vec![tx.clone()],
        },
        Message::GetWaiting,
        Message::HaveTransactions(vec![tx.body.id()]),
        Message::GetTransactions(vec![tx.body.id()]),
        Message::Private(vec![(tx.clone(), START + 100)]),
        Message::Transactions(vec![tx]),
        Message::GetSnapshot(id),
        Message::Snapshot {
            block: id,
            content: Some((block.header.clone(), one_part(&[(id, vec![1])]))),
        },
        Message::GetSnapshotPart {
            block: id,
            number: 0,
        },
        Message::SnapshotPart {
            block: id,
            number: 0,
            entries: Some(vec![(id, vec![1])]),
        },
    ]
    .map(|message| message.encode());
    for round in 0..FUZZ_ROUNDS {
        let mut bytes = messages[attack.network.random(messages.len() as u64) as usize].clone();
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
    // Everybody can build block 0, so it is never sent
    for height in [0, 4, u64::MAX] {
        assert_eq!(attack.send(&Message::GetBlocks { from: height }), []);
    }
    // The proof and three blocks
    assert_eq!(attack.send(&Message::GetBlocks { from: 1 }).len(), 4);
    let tip = attack.network.members[0].node.tip().id();
    let repeated = Message::GetBlockTransactions {
        block: tip,
        positions: vec![0; 50],
    };
    assert!(misbehaved(&attack.send(&repeated)));

    let mut attack = Attack::new().introduce();
    assert!(misbehaved(
        &attack.send(&Message::HaveTransactions(vec![[0; 32]; 1_001]))
    ));

    // Absurd numbers in votes are ignored, whoever signed them
    let mut attack = Attack::new().introduce();
    for (height, slot) in [(4, u64::MAX), (u64::MAX, 4), (u64::MAX, u64::MAX), (0, 0)] {
        let block = tip;
        let ballot = Ballot {
            height,
            slot,
            block,
        };
        let signer = (u16::MAX, &validator_key(5));
        let vote = Vote::sign(VoteKind::Precommit, ballot, &[0; 32], signer, &[0; 32]);
        assert_eq!(attack.send(&Message::Vote(vote)), []);
    }

    // A few invalid transactions are normal, a flood is not
    let mut attack = Attack::new().introduce();
    let mut forged = transfer(1, 0, 0);
    forged.signature = transfer(2, 0, 0).signature;
    let some = Message::Transactions(vec![forged; 60]);
    assert!(!is_disconnected(&attack.send(&some)));
    assert!(misbehaved(&attack.send(&some)));
}

/// Everything is there from slot 2 on, and nobody ever checks in, so a quiet network
/// makes no blocks of its own.
fn spec_with_services(validators: usize) -> ChainSpec {
    let upgrade = Upgrade {
        slot: 2,
        contracts: true,
        extended: true,
        services: true,
        rules: Some(Rules {
            gas_limit: 60_000_000,
            ..Rules::default()
        }),
        ..Upgrade::default()
    };
    ChainSpec::new(genesis(validators), vec![upgrade]).unwrap()
}

/// The same with elected validators, whose services start in `slot`.
fn spec_with_stakes_and_services(validators: usize, slot: u64) -> ChainSpec {
    let mut upgrades = spec_with_stakes(validators).upgrades().to_vec();
    if upgrades[0].services {
        return ChainSpec::new(genesis(validators), upgrades).unwrap();
    }
    if slot == upgrades[0].slot {
        upgrades[0].services = true;
    } else {
        upgrades.push(Upgrade {
            slot,
            services: true,
            ..Upgrade::default()
        });
    }
    ChainSpec::new(genesis(validators), upgrades).unwrap()
}

fn word(number: u64) -> [u8; 32] {
    let mut word = [0; 32];
    word[24..].copy_from_slice(&number.to_be_bytes());
    word
}

/// A transaction of one of the accounts to a contract of the system.
fn invoke(
    network: &Network,
    sender: usize,
    to: Address,
    value: &str,
    input: Vec<u8>,
) -> Transaction {
    let node = &network.members[0].node;
    let nonce = node.pending(account(sender).address()).unwrap().next_nonce;
    let mut body = transfer(sender, nonce, 0).body;
    body.gas_limit = 8_000_000;
    body.action = Action::Call {
        to,
        value: value.parse().unwrap(),
        input,
    };
    account(sender).sign(body, nonce == 0, &[0; 32])
}

/// Calls `account(8)` once, or every `interval` seconds `runs` times.
fn schedule(network: &Network, sender: usize, start: u64, interval: u64, runs: u64) -> Transaction {
    schedule_to(network, sender, 8, start, interval, runs)
}

/// The same with one unit for another account.
fn schedule_to(
    network: &Network,
    sender: usize,
    receiver: usize,
    start: u64,
    interval: u64,
    runs: u64,
) -> Transaction {
    let mut input =
        keccak(b"schedule(address,bytes,uint96,uint32,uint64,uint32,uint32)")[..4].to_vec();
    let mut target = [0; 32];
    target[12..].copy_from_slice(account(receiver).address().as_bytes());
    for part in [
        target,
        word(7 * 32),
        word(1),
        word(100_000),
        word(start),
        word(interval),
        word(runs),
        word(0),
    ] {
        input.extend(part);
    }
    invoke(network, sender, KISI_SCHEDULER, "1", input)
}

fn request(network: &Network, sender: usize, validators: u64) -> Transaction {
    let mut input = keccak(b"requestRandomWords(uint32,uint32,uint8)")[..4].to_vec();
    for part in [word(1), word(50_000), word(validators)] {
        input.extend(part);
    }
    invoke(network, sender, KISI_VRF, "1", input)
}

/// Blocks of the first member after `height` that have automatic calls.
fn automatic_after(network: &Network, height: u64) -> Vec<(Header, Automatic)> {
    let node = &network.members[0].node;
    (height + 1..=node.tip().height)
        .filter_map(|height| {
            let automatic = node.automatic(height).unwrap()?;
            Some((node.store().header(height).unwrap().unwrap(), automatic))
        })
        .collect()
}

#[test]
fn a_quiet_network_makes_the_blocks_that_are_due_and_no_others() {
    let spec = spec_with_services(4);
    let mut network = Network::with_spec(&spec, 41);
    network.run(3 * 6_000);
    network.submit(0, transfer(0, 0, 0));
    network.run_until(1);
    // Nothing waits and nothing is scheduled
    network.run(60_000);
    assert_eq!(network.members[0].node.tip().height, 1);

    // Three calls, one a minute, without a single transaction after the first
    let start = network.unix() + 60;
    network.submit(1, schedule(&network, 1, start, 60, 3));
    network.run(20_000);
    assert_eq!(network.members[0].node.tip().height, 2);
    network.run(400_000);
    network.assert_agreement();
    assert_eq!(network.members[0].node.tip().height, 5);
    let ran = automatic_after(&network, 2);
    assert_eq!(ran.len(), 3);
    for (place, (header, automatic)) in ran.iter().enumerate() {
        let planned = start + 60 * place as u64;
        let time = network.members[0].node.genesis().slot_time(header.slot);
        assert!((planned..planned + 24).contains(&time), "{time} {planned}");
        assert!(automatic.receipt.success);
        assert_eq!(automatic.receipt.gas_used, header.gas_used);
    }
    let paid = network.members[2].node.account(account(8).address());
    assert_eq!(paid.unwrap().balance, Amount::from_units(3));

    // A request is answered in the next block, which the network makes by itself
    network.submit(2, request(&network, 2, 2));
    network.run(60_000);
    network.assert_agreement();
    assert_eq!(network.members[0].node.tip().height, 7);
    assert_eq!(automatic_after(&network, 6).len(), 1);
    assert_eq!(network.faults, []);
}

/// Every node here watches `account(1)`. No transaction tells that a scheduled call
/// has paid it, and a payment of MultiSend announces nothing, so the node keeps both.
#[test]
fn a_node_keeps_who_has_paid_its_owner_without_a_transaction_to_them() {
    let spec = spec_with_services(1);
    let mut network = Network::with_spec(&spec, 46);
    // Forgets all but its newest blocks
    network.join_as(load(&spec, 2, Disk::new()), None);
    network.connect(1, 0);
    network.run(3 * 6_000);
    network.submit(0, transfer(0, 0, 0));
    network.run_until(1);
    let start = network.unix() + 60;
    network.submit(0, schedule_to(&network, 2, 1, start, 60, 3));
    // A job for somebody else is none of its business
    network.submit(0, schedule_to(&network, 3, 8, start, 60, 1));
    network.run(400_000);

    let paid = |network: &Network, member: usize| {
        let store = network.members[member].node.store();
        store.own_calls().unwrap()
    };
    let calls = paid(&network, 1);
    assert_eq!(calls.len(), 3);
    assert!(calls[0].height > calls[1].height, "newest first");
    for own in &calls {
        assert_eq!(own.payments, [(KISI_SCHEDULER, Amount::from_units(1))]);
        assert!(own.logs.is_empty());
    }
    assert_eq!(calls, paid(&network, 0));

    // Everybody pays everybody: only those that pay account 1 are kept
    let owner = account(1).address();
    for (sender, receiver) in [(2, 8), (3, 1)] {
        let mut input = keccak(b"disperseEther(address[],uint256[])")[..4].to_vec();
        let mut to = [0; 32];
        to[12..].copy_from_slice(account(receiver).address().as_bytes());
        for part in [word(64), word(128), word(1), to, word(1), word(1)] {
            input.extend(part);
        }
        let tx = invoke(&network, sender, MULTI_SEND, "0.000000000000000001", input);
        network.submit(0, tx);
    }
    network.run(60_000);
    let store = network.members[1].node.store();
    let own = store.own_transactions().unwrap();
    let from_many: Vec<_> = own
        .iter()
        .filter(|own| matches!(&own.body.action, Action::Call { to, .. } if *to == MULTI_SEND))
        .map(|own| own.body.sender)
        .collect();
    assert_eq!(from_many, [account(3).address()]);
    let balance = network.members[1].node.account(owner).unwrap().balance;
    assert_eq!(balance, "1000.000000000000000004".parse().unwrap());

    // The blocks are gone, and everything is read from the disk again
    for _ in 0..3 {
        network.pay(0, 0);
        network.run(12_000);
    }
    let newest = network.members[1].node.tip().height;
    assert!(network.members[1].node.store().first_block().unwrap() > calls[0].height);
    assert!(newest > calls[0].height);
    network.restart(1, &spec);
    let store = network.members[1].node.store();
    assert!(store.block(calls[2].height).unwrap().is_none());
    assert_eq!(store.own_calls().unwrap(), calls);

    // A snapshot replaces the chain, but not what belongs to the user
    let disk = network.members[1].disk.clone();
    let mut store = RecentStore::load(owner, 2, disk).unwrap();
    let node = &network.members[0].node;
    let (genesis, tip) = (node.store().header(0), node.tip().clone());
    let (genesis, validators) = (genesis.unwrap().unwrap(), node.validators().clone());
    let state = StateUpdate {
        version: tip.height,
        root: tip.state_root,
        nodes: Vec::new(),
        values: Vec::new(),
        stale_nodes: Vec::new(),
    };
    store.restore(&genesis, &tip, &validators, state).unwrap();
    assert_eq!(store.own_calls().unwrap(), calls);
}

/// A node with the old program stops, and agrees again after its update.
#[test]
fn services_start_while_the_network_runs_and_one_node_is_late() {
    if is_revised() {
        // They are there from the start
        return;
    }
    let slot = 45;
    let new = spec_with_stakes_and_services(4, slot);
    let old = spec_with_stakes(4);
    let mut network = Network::with_spec(&new, 43);
    network.join_as(load(&old, usize::MAX, Disk::new()), None);
    network.connect(4, 0);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    while network.now < (slot + 1) * 6_000 {
        network.pay(1, 1);
        network.run(6_000);
    }
    let node = &network.members[0].node;
    assert!(node.ledger().code(KISI_VRF).unwrap().is_none() || node.tip().slot >= slot);
    let start = network.unix() + 30;
    network.submit(0, schedule(&network, 2, start, 60, 0));
    network.submit(1, request(&network, 3, 2));
    network.run(150_000);
    assert!(network.members[4].node.is_outdated());
    let calls = automatic_after(&network, 0);
    assert!(calls.len() >= 3, "{}", calls.len());

    network.restart(4, &new);
    network.connect(4, 1);
    // One that comes later runs everything itself
    network.join_as(load(&new, usize::MAX, Disk::new()), None);
    network.connect(5, 2);
    network.run(30_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 4);
    assert_same_state(&network, 0, 5);
    let tip = network.members[0].node.tip().height;
    for height in 1..=tip {
        let automatic = |member: usize| network.members[member].node.automatic(height).unwrap();
        assert_eq!(automatic(0), automatic(4));
        assert_eq!(automatic(0), automatic(5));
    }
    // Also after a restart, from what is on the disk
    let expected: Vec<_> = automatic_after(&network, 0);
    network.restart(0, &new);
    assert_eq!(automatic_after(&network, 0), expected);
    assert!(network.faults.is_empty(), "{:?}", network.faults);
}

fn name_call(signature: &str, words: &[[u8; 32]]) -> Vec<u8> {
    let mut input = keccak(signature.as_bytes())[..4].to_vec();
    words.iter().for_each(|word| input.extend(word));
    input
}

/// The rules of KIP-20 start while the network runs. A validator and another node still have
/// the old program: both stop without doing anything wrong, and go on after their update.
#[test]
fn stricter_rules_start_while_the_network_runs_and_some_are_late() {
    if is_revised() {
        return;
    }
    let slot = 60;
    let upgrade = |slot| Upgrade {
        slot,
        rules: large_blocks(),
        ..Upgrade::default()
    };
    let mut upgrades = spec_with_stakes(4).upgrades().to_vec();
    upgrades.push(Upgrade {
        services: true,
        ..upgrade(2)
    });
    let old = ChainSpec::new(genesis(4), upgrades.clone()).unwrap();
    upgrades.push(Upgrade {
        revised: true,
        ..upgrade(slot)
    });
    let new = ChainSpec::new(genesis(4), upgrades).unwrap();

    let mut network = Network::with_spec(&new, 51);
    network.join_as(load(&old, usize::MAX, Disk::new()), None);
    network.restart(3, &old);
    (0..3).for_each(|other| network.connect(3, other));
    network.connect(4, 0);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    while network.now < (slot - 6) * 6_000 {
        network.pay(1, 1);
        network.run(6_000);
    }
    // They are the same until the upgrade, so all of them can work together
    network.assert_agreement();
    let mut name = [0; 32];
    name[..4].copy_from_slice(b"sari");
    let mut owner = [0; 32];
    owner[12..].copy_from_slice(account(2).address().as_bytes());
    let secret = [7; 32];
    let commitment = keccak(&[name, owner, secret].concat());
    let commit = name_call("commit(bytes32)", &[commitment]);
    network.submit(0, invoke(&network, 2, KISI_NAMES, "0", commit));
    network.run(12_000);
    let register = "register(bytes32,address,uint8,bytes32)";
    let register = name_call(register, &[name, owner, word(1), secret]);
    network.submit(0, invoke(&network, 2, KISI_NAMES, "100", register));
    network.run(6_000);
    let code = |network: &Network, at| network.members[0].node.ledger().code(at).unwrap();
    let before = [KISI_VRF, KISI_NAMES].map(|at| code(&network, at).unwrap());
    // Asked with the old rules, answered with the new ones
    while network.members[0].node.tip().slot < slot - 2 {
        network.pay(1, 1);
        network.run(3_000);
    }
    network.submit(1, request(&network, 3, 4));
    while network.now < (slot + 1) * 6_000 {
        network.run(6_000);
    }
    network.pay(1, 1);
    network.run(120_000);
    let tip = network.members[0].node.tip().clone();
    assert!(tip.slot > slot);
    let after = [KISI_VRF, KISI_NAMES].map(|at| code(&network, at).unwrap());
    assert!(before[0] != after[0] && before[1] != after[1]);

    for late in [3, 4] {
        let node = &network.members[late].node;
        assert!(node.is_outdated(), "member {late}");
        assert!(node.tip().slot < slot);
    }
    assert!(network.faults.is_empty(), "{:?}", network.faults);
    for late in [3, 4] {
        network.restart(late, &new);
        (0..3).for_each(|other| network.connect(late, other));
    }
    network.join_as(load(&new, usize::MAX, Disk::new()), None);
    network.connect(5, 2);
    for _ in 0..3 * PERIOD {
        network.pay(1, 1);
        network.run(6_000);
    }
    network.assert_agreement();
    for other in 3..6 {
        assert_same_state(&network, 0, other);
    }
    // The validator that was late builds blocks again
    let node = &network.members[0].node;
    let header = |height| node.store().header(height).unwrap().unwrap();
    let late = validator_address(3);
    let heights = tip.height + 1..=node.tip().height;
    assert!(
        heights
            .clone()
            .any(|height| header(height).proposer == late)
    );
    // Nothing waits anymore, and the name is still there
    assert_eq!(node.ledger().storage(KISI_VRF, [0; 32]).unwrap(), [0; 32]);
    let resolve = Simulation {
        sender: account(1).address(),
        to: Some(KISI_NAMES),
        value: Amount::ZERO,
        input: name_call("resolve(bytes32)", &[name]),
        steps: Vec::new(),
        gas_limit: 1_000_000,
        encoded_len: 0,
    };
    assert_eq!(node.simulate(&resolve).unwrap().output, owner);
    assert!(network.faults.is_empty(), "{:?}", network.faults);
}

/// A node asks for blocks, and votes bring them before the answer does. If there was an
/// election among them, it no longer knows who has signed the answer.
#[test]
fn a_late_answer_from_before_an_election_is_no_offence() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 53);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    network.pay(1, 1);
    network.run(12_000);
    let store = network.members[0].node.store();
    let blocks: Vec<Block> = (1..=network.members[0].node.tip().height)
        .map(|height| store.block(height).unwrap().unwrap())
        .collect();
    let appointed = blocks[0].header.validators_root;
    let old = blocks.iter().map(|block| block.header.clone());
    let old: Vec<Header> = old
        .take_while(|header| header.validators_root == appointed)
        .collect();
    assert!(old.len() < blocks.len() && old.len() <= 16);
    let last = old.last().unwrap().clone();
    let certificate = store.certificate(last.height).unwrap().unwrap();

    // Blocks that nobody has seen still need a proof
    let mut other = old.clone();
    other.last_mut().unwrap().slot += 1;
    for (member, headers, is_known) in [(4, old, true), (5, other, false)] {
        network.join_as(load(&spec, usize::MAX, Disk::new()), None);
        let mut hello = hello_of(&spec, last.slot, 0xee);
        hello.tip = Some((last.clone(), certificate.clone()));
        introduce(&mut network, member, EVIL, hello);
        for block in &blocks {
            network.members[member].node.import(block, None).unwrap();
        }
        assert!(network.members[member].node.validators().is_elected());
        let answer = Message::Headers {
            headers,
            certificate: certificate.clone(),
        };
        let output = tell(&mut network, member, EVIL, &answer);
        assert_eq!(is_disconnected(&output), !is_known, "{output:?}");
    }
}

/// Wallets and explorers see new stake at once, and which part of it earns nothing yet.
#[test]
fn new_stake_is_shown_before_it_earns() {
    let mut network = Network::with_spec(&spec_with_stakes(4), 52);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run(12_000);
    let total = |amounts: &[(Address, Amount)]| -> u128 {
        let units = amounts.iter().map(|(_, amount)| amount.units());
        units.sum::<u128>() / Amount::ONE_KISI.units()
    };
    let node = &network.members[0].node;
    let own = node.stakes_of(account(0).address()).unwrap();
    assert_eq!((own.delegations.len(), total(&own.delegations)), (4, 800));
    let waiting = if is_revised() { 800 } else { 0 };
    assert_eq!(total(&own.waiting), waiting);
    let shown = node.stakes().unwrap().unwrap().validators;
    assert!(shown.iter().all(|v| v.stake == "200".parse().unwrap()));
    network.run_until_elected(&[0, 1, 2, 3]);
    let node = &network.members[0].node;
    let own = node.stakes_of(account(0).address()).unwrap();
    assert_eq!((own.waiting.len(), own.delegations.len()), (0, 4));
}

/// The browser is as much of a validator as the servers, also for blocks without
/// transactions.
#[test]
fn a_browser_builds_blocks_that_are_due() {
    let spec = spec_with_stakes_and_services(4, 1);
    let mut network = Network::with_spec(&spec, 44);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    register(&mut network, 5);
    network.join_with(load(&spec, 200, Disk::new()), Some(5), true);
    network.connect(4, 0);
    network.connect(4, 2);
    network.connect(4, 1);
    network.connect(4, 3);
    network.run_until_elected(&[0, 1, 2, 3, 5]);
    let start = network.unix() + 30;
    network.submit(0, schedule(&network, 2, start, 60, 0));
    let height = network.members[0].node.tip().height;
    network.run(20 * 60_000);
    let browser = validator_address(5);
    let own = automatic_after(&network, height);
    let own = own.iter().filter(|(header, _)| header.proposer == browser);
    let quiet = own.filter(|(header, _)| {
        let node = &network.members[0].node;
        let block = node.store().block(header.height).unwrap().unwrap();
        block.transactions.is_empty()
    });
    assert!(quiet.count() > 0);
    assert_eq!(network.faults, []);
}

#[test]
fn a_new_node_starts_from_a_snapshot_with_services() {
    let spec = spec_with_stakes_and_services(4, 1);
    let mut network = Network::with_spec(&spec, 45);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    let start = network.unix() + 30;
    network.submit(0, schedule(&network, 2, start, 60, 0));
    while network.members[0].node.store().snapshots().unwrap().len() < 2 {
        network.pay(1, 1);
        network.run(20_000);
    }
    network.run(20_000);
    let checkpoint = newest_checkpoint(&network, 0);
    network.join_as(latecomer(&spec, checkpoint), None);
    network.connect(4, 1);
    network.run(3_000);
    network.submit(1, request(&network, 3, 2));
    network.run(200_000);
    network.assert_agreement();
    assert_same_state(&network, 0, 4);
    let node = &network.members[4].node;
    let tip = node.tip().height;
    let calls = (node.store().first_block().unwrap()..=tip).filter(|height| {
        let automatic = node.automatic(*height).unwrap();
        assert_eq!(
            automatic,
            network.members[0].node.automatic(*height).unwrap()
        );
        automatic.is_some()
    });
    assert!(calls.count() >= 3);
    assert_eq!(network.faults, []);
}

/// The link that `key` will show after `shown`, from its secrets alone.
fn next_link_of(key: &SecretKey, network: &Hash, shown: Hash) -> Option<Hash> {
    let next = |link: Hash| tagged_hash("KISI-v1/random-link", &[&link]);
    (0..100).find_map(|period| {
        let first = Links::new(key, network, period).reveal(1);
        let chain = std::iter::successors(Some(first), |link| Some(next(*link)));
        chain.take(1_024).find(|link| next(*link) == shown)
    })
}

/// Who builds two blocks in a row knows the second number while it still chooses what
/// goes into the first one (KIP-4). The answer to a request waits for the link of
/// somebody else, which it does not know.
#[test]
fn two_blocks_in_a_row_do_not_tell_the_answer_to_a_request() {
    let spec = spec_with_stakes_and_services(4, 1);
    let mut network = Network::with_spec(&spec, 46);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    // Two periods later everybody shows links
    for _ in 0..2 * PERIOD {
        network.pay(1, 1);
        network.run(6_000);
    }
    let first = network.members[0].node.tip().height;
    for round in 0..30 {
        network.submit(0, request(&network, 2, 2));
        network.pay(1, 1);
        network.run(6_000 * (1 + round % 3));
    }
    network.run(60_000);
    let node = &network.members[0].node;
    let header = |height| node.store().header(height).unwrap().unwrap();
    let number_of = |address| (0..4).find(|n| validator_address(*n) == address).unwrap();
    let mut predicted = 0;
    for height in first..node.tip().height {
        let (one, two) = (header(height), header(height + 1));
        if one.proposer != two.proposer || one.random.reveal == [0; 32] {
            continue;
        }
        // The builder of `one` knows its next link: the one before the link it shows
        let key = validator_key(number_of(one.proposer));
        let link = next_link_of(&key, &spec.hash(), one.random.reveal);
        let link = link.expect("the link is one of its own");
        if link != two.random.reveal {
            continue;
        }
        let parts: [&[u8]; 3] = [&one.random.mix, &link, &two.height.to_le_bytes()];
        assert_eq!(tagged_hash("KISI-v1/random-mix", &parts), two.random.mix);
        predicted += 1;
    }
    assert!(predicted > 0, "no validator built twice in a row");

    // No answer is given in a block of the builder of the request alone
    let topic = keccak(b"Fulfilled(uint256,uint256,bytes32,bool)");
    let asked = keccak(b"Requested(uint256,address,uint32,uint32,uint8,uint256)");
    let mut requests = BTreeMap::new();
    let mut answered = 0;
    for height in first..=node.tip().height {
        let block = node.store().block(height).unwrap().unwrap();
        for log in node
            .automatic(height)
            .unwrap()
            .iter()
            .flat_map(|a| &a.receipt.logs)
        {
            if log.topics[0] != topic {
                continue;
            }
            let since: u64 = requests[&log.topics[1]];
            let builders: BTreeSet<_> = (since + 1..=height).map(|h| header(h).proposer).collect();
            assert!(builders.len() >= 2, "answered with {builders:?}");
            answered += 1;
        }
        for outcome in node.outcomes(&block).unwrap() {
            for log in outcome.receipt.logs {
                if log.topics[0] == asked {
                    requests.insert(log.topics[1], height);
                }
            }
        }
    }
    assert!(answered >= 25, "{answered}");
}

/// Whoever leaves out a due call does not get votes: the network goes on with the next
/// proposer.
#[test]
fn a_block_that_leaves_out_a_due_call_is_refused() {
    let spec = spec_with_services(4);
    let mut network = Network::with_spec(&spec, 47);
    network.run(3 * 6_000);
    network.submit(0, transfer(0, 0, 0));
    network.run_until(1);
    let start = network.unix() + 60;
    network.submit(1, schedule(&network, 1, start, 0, 0));
    network.run(20_000);
    let height = network.members[0].node.tip().height;
    network.run(100_000);
    let node = &network.members[0].node;
    let block = node.store().block(height + 1).unwrap().unwrap();
    assert!(node.automatic(height + 1).unwrap().is_some());

    // What a program without the services would propose in the same slot
    let parent = node.store().header(height).unwrap().unwrap();
    let mut upgrades = spec.upgrades().to_vec();
    upgrades[0].services = false;
    let cheater = ChainSpec::new(spec.genesis().clone(), upgrades).unwrap();
    let slot = block.header.slot;
    let cheated = build_block_with(&cheater, &parent, node.store(), slot, None, []);
    let cheated = cheated.unwrap().block;
    assert_eq!(cheated.header.proposer, block.header.proposer);
    assert_ne!(cheated.header.state_root, block.header.state_root);
    let result = verify_block(&spec, &parent, node.store(), &cheated);
    assert!(matches!(result, Err(BlockError::WrongResult)));
}

/// Connects a peer whose messages are written by hand to a member, and introduces it.
fn introduce(network: &mut Network, member: usize, peer: PeerId, hello: Hello) {
    network.with(member, |engine, chain, now| {
        engine.connected(peer, false, chain, now)
    });
    tell(network, member, peer, &Message::Hello(hello));
}

fn tell(network: &mut Network, member: usize, peer: PeerId, message: &Message) -> Vec<Output> {
    let bytes = message.encode();
    network.with(member, |engine, chain, now| {
        engine.received(peer, &bytes, chain, now)
    })
}

/// Of a node that speaks version 5 and wants no votes.
fn hello_of(spec: &ChainSpec, slot: u64, node: u8) -> Hello {
    let node = [&[node; 12][..], b"kv0", &[5]].concat();
    Hello {
        version: 3,
        genesis: spec.hash(),
        rules: spec.fingerprint(slot),
        node: node.try_into().unwrap(),
        votes: false,
        tip: None,
        first_block: 1,
    }
}

/// Precommits of these validators for a block.
fn signed_by(
    spec: &ChainSpec,
    header: &Header,
    validators: impl IntoIterator<Item = u16>,
) -> Certificate {
    let ballot = Ballot {
        height: header.height,
        slot: header.slot,
        block: header.id(),
    };
    let signatures = validators.into_iter().map(|number| {
        let key = validator_key(number.into());
        let vote = Vote::sign(
            VoteKind::Precommit,
            ballot,
            &spec.hash(),
            (number, &key),
            &[0; 32],
        );
        (number, vote.signature)
    });
    Certificate {
        slot: header.slot,
        signatures: signatures.collect(),
    }
}

/// A peer may send whatever it likes under the header of a block that is final.
#[test]
fn a_false_copy_of_a_block_leaves_the_vote_on_it() {
    use kisi_net::Chain;
    let spec = spec(4);
    let mut network = Network::with_spec(&spec, 11);
    network.run(6_000);
    network.submit(0, transfer(1, 0, 0));
    // Until member 0 has checked the proposal, but the block is not final there
    let id = loop {
        network.run(100);
        let node = &network.members[0].node;
        assert_eq!(node.tip().height, 0, "too late, try another seed");
        if let Some(id) = node.round_block() {
            break id;
        }
    };
    let unix = network.unix();
    let block = ChainView::at(&mut network.members[0].node, unix)
        .block_with_id(&id)
        .unwrap()
        .expect("it has the proposed block");
    let certificate = signed_by(&spec, &block.header, 1..4);
    let mut hello = hello_of(&spec, 0, 0xee);
    hello.tip = Some((block.header.clone(), certificate.clone()));
    introduce(&mut network, 0, EVIL, hello);
    let headers = vec![block.header.clone()];
    let proof = Message::Headers {
        headers,
        certificate,
    };
    tell(&mut network, 0, EVIL, &proof);
    let mut copy = block.clone();
    copy.transactions.clear();
    assert!(misbehaved(&tell(
        &mut network,
        0,
        EVIL,
        &Message::Block(copy)
    )));
    assert_eq!(network.members[0].node.tip().height, 0);
    network.run(30_000);
    network.assert_agreement();
    assert_eq!(network.members[0].node.tip().height, 1);
}

/// A new node that waits for a snapshot with several parts, and the outline of it.
fn waiting_for_a_snapshot() -> (Network, ChainSpec, usize, Checkpoint, Header) {
    waiting_for(4_000)
}

fn waiting_for(extra: u32) -> (Network, ChainSpec, usize, Checkpoint, Header) {
    let (mut network, spec) = grown_network(38, extra);
    let checkpoint = newest_checkpoint(&network, 0);
    let store = network.members[0].node.store();
    let header = store.header(checkpoint.height).unwrap().unwrap();
    network.join_as(latecomer(&spec, checkpoint), None);
    let new = network.members.len() - 1;
    (network, spec, new, checkpoint, header)
}

/// The whole state as one part, which is as true as any other way to cut it.
fn uncut(header: &Header) -> Outline {
    let bytes = [&1u32.to_le_bytes()[..], &[2], &header.state_root].concat();
    borsh::from_slice(&bytes).unwrap()
}

/// Connects the new node again to whoever it has lost, until it has the snapshot.
fn stay_connected_until_restored(network: &mut Network, new: usize) {
    for _ in 0..120 {
        for other in 0..4 {
            if !network.members[new]
                .links
                .values()
                .any(|(m, _)| *m == other)
            {
                network.connect(new, other);
            }
        }
        network.run(1_000);
    }
}

/// An outline only says how its sender has cut the state. So nobody else is asked for
/// those parts, or blamed for having others.
#[test]
fn parts_of_a_snapshot_come_from_whoever_sent_the_outline() {
    // It leaves, stays and does not answer, or says that it has no parts after all
    for ending in 0..3 {
        let (mut network, spec, new, checkpoint, header) = waiting_for_a_snapshot();
        let block = checkpoint.id;
        introduce(&mut network, new, EVIL, hello_of(&spec, header.slot, 0xee));
        let content = Some((header.clone(), uncut(&header)));
        let snapshot = Message::Snapshot { block, content };
        let output = tell(&mut network, new, EVIL, &snapshot);
        let first = Message::GetSnapshotPart { block, number: 0 };
        assert!(output.contains(&Output::Send(EVIL, first)), "{output:?}");
        match ending {
            0 => {
                network.with(new, |engine, chain, now| {
                    engine.disconnected(EVIL, chain, now)
                });
            }
            1 => {}
            _ => {
                let none = Message::SnapshotPart {
                    block,
                    number: 0,
                    entries: None,
                };
                let output = tell(&mut network, new, EVIL, &none);
                assert!(!is_disconnected(&output));
            }
        }
        stay_connected_until_restored(&mut network, new);
        let member = &network.members[new];
        assert!(member.node.arrived().is_none(), "ending {ending}");
        assert!(member.node.tip().height >= checkpoint.height);
        assert!(member.node.store().first_block().unwrap() > checkpoint.height);
        // Nobody but the one that stayed silent was dropped, and only for that
        let dropped = &member.disconnects;
        let expected = usize::from(ending != 0);
        assert_eq!(dropped.len(), expected, "ending {ending}: {dropped:?}");
        assert!(dropped.iter().all(|r| *r == DisconnectReason::Timeout));
    }
}

/// One part now and then must not be enough to keep a new node from asking others.
#[test]
fn a_snapshot_has_to_arrive_fast_enough_as_a_whole() {
    let (mut network, spec, new, checkpoint, header) = waiting_for(12_000);
    let block = checkpoint.id;
    introduce(&mut network, 0, EVIL, hello_of(&spec, header.slot, 0xee));
    introduce(&mut network, new, EVIL, hello_of(&spec, header.slot, 0xee));
    let ask = |network: &mut Network, request: Message| {
        let mut output = tell(network, 0, EVIL, &request).into_iter();
        let answer = output.find_map(|action| match action {
            Output::Send(EVIL, answer) => Some(answer),
            _ => None,
        });
        answer.unwrap()
    };
    let outline = ask(&mut network, Message::GetSnapshot(block));
    tell(&mut network, new, EVIL, &outline);
    for number in 0..8 {
        network.now += 29_000;
        let output = network.with(new, |engine, chain, now| engine.tick(chain, now));
        if is_disconnected(&output) {
            assert!(number > 0);
            return;
        }
        let part = ask(&mut network, Message::GetSnapshotPart { block, number });
        tell(&mut network, new, EVIL, &part);
    }
    panic!("still waits for the same one");
}

/// Once every peer has said no, the node goes on with blocks, even if one of them had
/// sent an outline.
#[test]
fn a_snapshot_that_nobody_has_after_all_is_given_up() {
    let (mut network, spec, new, checkpoint, header) = waiting_for_a_snapshot();
    let block = checkpoint.id;
    introduce(&mut network, new, EVIL, hello_of(&spec, header.slot, 0xee));
    let content = Some((header.clone(), uncut(&header)));
    tell(
        &mut network,
        new,
        EVIL,
        &Message::Snapshot { block, content },
    );
    let none = Message::SnapshotPart {
        block,
        number: 0,
        entries: None,
    };
    let output = tell(&mut network, new, EVIL, &none);
    // Not asked again, although it stays
    let asks = |output: &[Output]| {
        output.iter().any(|action| {
            matches!(
                action,
                Output::Send(
                    EVIL,
                    Message::GetSnapshot(_) | Message::GetSnapshotPart { .. }
                )
            )
        })
    };
    assert!(!asks(&output), "{output:?}");
    for _ in 0..20 {
        network.now += 1_000;
        let output = network.with(new, |engine, chain, now| engine.tick(chain, now));
        assert!(!asks(&output), "{output:?}");
    }
    assert!(network.members[new].node.arrived().is_none());
    assert_eq!(network.members[new].node.tip().height, 0);
}

/// Blocks that contradict the checkpoint are no reason to throw away what belongs to it.
#[test]
fn nobody_can_interrupt_a_snapshot_with_other_blocks() {
    let (mut network, spec, new, _, header) = waiting_for(12_000);
    network.connect(new, 0);
    while network.members[new].node.arrived() == Some(0.0) {
        network.run(10);
    }
    let arrived = network.members[new].node.arrived();
    assert!(arrived.is_some(), "the snapshot is too small for this test");
    network.cut(new, 0);
    let attack = |network: &mut Network| {
        for number in 0..3 {
            let mut hello = hello_of(&spec, header.slot, 0xe0 + number);
            let mut other = header.clone();
            other.state_root = [number; 32];
            let certificate = Certificate {
                slot: other.slot,
                signatures: vec![],
            };
            hello.tip = Some((other, certificate));
            introduce(network, new, EVIL + u64::from(number), hello);
        }
    };
    attack(&mut network);
    assert_eq!(network.members[new].node.arrived(), arrived);

    // Nobody has it, so the node needs the blocks, whatever strangers say
    let (mut network, spec, new, checkpoint, header) = waiting_for_a_snapshot();
    introduce(&mut network, new, 999, hello_of(&spec, header.slot, 1));
    let none = Message::Snapshot {
        block: checkpoint.id,
        content: None,
    };
    tell(&mut network, new, 999, &none);
    for _ in 0..20 {
        network.now += 1_000;
        network.with(new, |engine, chain, now| engine.tick(chain, now));
    }
    assert!(network.members[new].node.arrived().is_none());
    attack(&mut network);
    assert!(network.members[new].node.arrived().is_none());
}

/// Parts that have arrived are worth keeping only if the next outline cuts the state
/// in the same way.
#[test]
fn parts_of_a_snapshot_survive_only_an_identical_outline() {
    let (mut network, spec, new, checkpoint, header) = waiting_for_a_snapshot();
    let block = checkpoint.id;
    let honest = network.members[0].node.store();
    let state = honest.entries(checkpoint.height, &[0; 32], &[0xff; 32]);
    let state: BTreeMap<Hash, Vec<u8>> = state.unwrap().into_iter().collect();
    let outline = Outline::new(|first, last| {
        let range = state.range::<Hash, _>(first..=last);
        Ok(range.map(|(k, v)| (*k, v.clone())).collect())
    })
    .unwrap();
    assert!(outline.len() > 1, "{}", outline.len());
    let share = 1.0 / f64::from(outline.len());
    let part = |state: &BTreeMap<Hash, Vec<u8>>, number| {
        let (first, last) = outline.range(number).unwrap();
        let range = state.range::<Hash, _>(first..=last);
        Message::SnapshotPart {
            block,
            number,
            entries: Some(range.map(|(k, v)| (*k, v.clone())).collect()),
        }
    };
    let offer = |outline: &Outline| Message::Snapshot {
        block,
        content: Some((header.clone(), outline.clone())),
    };
    let connect = |network: &mut Network, node: u8| {
        introduce(network, new, EVIL, hello_of(&spec, header.slot, node));
    };
    let leave = |network: &mut Network| {
        network.with(new, |engine, chain, now| {
            engine.disconnected(EVIL, chain, now)
        });
    };
    let arrived = |network: &Network| network.members[new].node.arrived().unwrap();

    connect(&mut network, 0xe1);
    tell(&mut network, new, EVIL, &offer(&outline));
    tell(&mut network, new, EVIL, &part(&state, 0));
    assert_eq!(arrived(&network), share);
    leave(&mut network);
    connect(&mut network, 0xe2);
    // Before its outline, nothing tells what a part of this peer should look like
    let nonsense = Message::SnapshotPart {
        block,
        number: 1,
        entries: Some(Vec::new()),
    };
    assert!(!is_disconnected(&tell(&mut network, new, EVIL, &nonsense)));
    tell(&mut network, new, EVIL, &offer(&outline));
    assert_eq!(arrived(&network), share);
    leave(&mut network);
    connect(&mut network, 0xe3);
    tell(&mut network, new, EVIL, &offer(&uncut(&header)));
    assert_eq!(arrived(&network), 0.0);
    // Parts of the other outline may have been asked for already. That this one has no
    // such part does not mean that the peer lacks the snapshot
    let none = Message::SnapshotPart {
        block,
        number: 1,
        entries: None,
    };
    tell(&mut network, new, EVIL, &none);
    // It is still the one that is asked, which shows once it sends something wrong
    let nonsense = Message::SnapshotPart {
        block,
        number: 0,
        entries: Some(Vec::new()),
    };
    assert!(misbehaved(&tell(&mut network, new, EVIL, &nonsense)));
}

/// An upgrade can replace the appointed validators. Those whom it has replaced decide
/// on nothing after that.
#[test]
fn replaced_validators_decide_on_nothing() {
    let keys: Vec<PublicKey> = (1..5).map(|n| validator_key(n).public_key()).collect();
    let upgrade = Upgrade {
        slot: 10,
        validators: Some(keys.clone()),
        ..Upgrade::default()
    };
    // Comes long after everything here
    let later = Upgrade {
        slot: 1_000_000,
        validators: Some(genesis(3).validators),
        ..Upgrade::default()
    };
    let spec = ChainSpec::new(genesis(4), vec![upgrade, later]).unwrap();
    let old = ValidatorSet::from(genesis(4).validators);
    let new = ValidatorSet::from(keys);
    let known = |slot, set: &ValidatorSet| spec.appointed_from_with_root(slot, &set.root());
    assert!(known(9, &old).is_some() && known(9, &new).is_some());
    assert!(known(10, &old).is_none() && known(10, &new).is_some());

    let mut network = Network::with_spec(&spec, 12);
    network.join_as(load(&spec, usize::MAX, Disk::new()), Some(4));
    (0..4).for_each(|other| network.connect(4, other));
    // Blocks before and after the upgrade
    network.submit(0, transfer(1, 0, 0));
    network.run_until(1);
    network.run(60_000);
    network.submit(1, transfer(1, 1, 0));
    network.run_until(2);
    network.submit(1, transfer(1, 2, 0));
    network.run_until(3);
    // Somebody who was not there catches up through it
    network.join_as(load(&spec, usize::MAX, Disk::new()), None);
    network.connect(5, 1);
    network.run(10_000);
    network.assert_agreement();

    // A block that nobody has signed, and a child that names the old validators
    let node = &network.members[5].node;
    let (tip, slot) = (node.tip().clone(), node.tip().slot + 1);
    let transactions = vec![transfer(1, 3, 0)];
    let block = build_block_with(&spec, &tip, node.store(), slot, None, transactions)
        .unwrap()
        .block;
    let mut child = block.header.clone();
    child.parent = block.header.id();
    child.height += 1;
    child.slot += 1;
    // Those of a later upgrade do not vouch for blocks of others either
    let last = ValidatorSet::from(genesis(3).validators);
    for (peer, set) in [(EVIL, &old), (EVIL + 1, &last)] {
        child.validators_root = set.root();
        let certificate = signed_by(&spec, &child, 0..3);
        let mut hello = hello_of(&spec, child.slot, peer as u8);
        hello.tip = Some((child.clone(), certificate.clone()));
        introduce(&mut network, 5, peer, hello);
        let headers = vec![block.header.clone(), child.clone()];
        let proof = Message::Headers {
            headers,
            certificate,
        };
        tell(&mut network, 5, peer, &proof);
        tell(&mut network, 5, peer, &Message::Block(block.clone()));
    }
    assert_eq!(*network.members[5].node.tip(), tip);
    assert!(!network.members[5].node.is_outdated());
}

/// A device can be told to validate before it knows the chain well enough. With the
/// snapshot it forgets what it has claimed, and claims again.
#[test]
fn a_browser_that_starts_before_its_snapshot_votes_later() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 37);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "150"));
    register(&mut network, 4);
    network.run_until_elected(&[0, 1, 2, 3]);
    while network.members[0].node.store().snapshots().unwrap().len() < 2 {
        network.pay(1, 1);
        network.run(12_000);
    }
    let checkpoint = newest_checkpoint(&network, 0);
    network.join_with(load(&spec, usize::MAX, Disk::new()), Some(4), true);
    let device = network.members.len() - 1;
    let node = &mut network.members[device].node;
    node.trust(checkpoint, true).unwrap();
    node.start_from_checkpoint();
    (0..4).for_each(|other| network.connect(device, other));
    while network.members[device].node.arrived().is_some() {
        network.run(100);
    }
    assert!(!duty(&network, device).votes);
    for _ in 0..80 {
        network.pay(1, 1);
        network.run(6_000);
    }
    assert!(network.members[device].node.store().first_block().unwrap() > 1);
    assert!(duty(&network, device).votes, "{:?}", duty(&network, device));
    network.assert_agreement();
}

/// Check-ins of another device that a snapshot's later blocks carry are history, if the
/// device has only just forgotten its claim.
#[test]
fn check_ins_from_before_a_snapshot_are_no_news() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 37);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "150"));
    register(&mut network, 4);
    network.run_until_elected(&[0, 1, 2, 3]);
    let join = |network: &mut Network| {
        network.join_with(load(&spec, usize::MAX, Disk::new()), Some(4), true);
        network.members.len() - 1
    };
    // Started, but not connected yet
    let late = join(&mut network);
    let first = join(&mut network);
    (0..4).for_each(|other| network.connect(first, other));
    while network.members[0].node.store().snapshots().unwrap().len() < 2 {
        network.pay(1, 1);
        network.run(12_000);
    }
    let checkpoint = newest_checkpoint(&network, 0);
    for _ in 0..20 {
        network.pay(1, 1);
        network.run(12_000);
    }
    network.crash(first);
    let node = &mut network.members[late].node;
    node.trust(checkpoint, true).unwrap();
    node.start_from_checkpoint();
    (0..4).for_each(|other| network.connect(late, other));
    network.run(30_000);
    assert!(network.members[late].node.arrived().is_none());
    assert_eq!(network.faults, []);
}

/// Nobody checks a vote for the block after the next one until its turn, so a peer
/// must not be able to take all the room for them.
#[test]
fn early_votes_of_one_peer_leave_room_for_others() {
    const OTHER: PeerId = 667;
    let spec = spec(1);
    let mut network = Network::new(1, 5);
    network.join_as(load(&spec, usize::MAX, Disk::new()), None);
    grow(&mut network, 1);
    introduce(&mut network, 1, EVIL, hello_of(&spec, 0, 0xee));
    introduce(&mut network, 1, OTHER, hello_of(&spec, 0, 0xef));
    // Signed by nobody who counts, which shows once it is looked at
    let slot = network.members[0].node.tip().slot + 2;
    let early = |number: u16| {
        let ballot = Ballot {
            height: 2,
            slot,
            block: [0; 32],
        };
        let key = validator_key(1);
        let vote = Vote::sign(
            VoteKind::Prevote,
            ballot,
            &spec.hash(),
            (number, &key),
            &[0; 32],
        );
        Message::Vote(vote)
    };
    for number in 0..300 {
        assert_eq!(tell(&mut network, 1, EVIL, &early(number)), []);
    }
    assert_eq!(tell(&mut network, 1, OTHER, &early(0)), []);
    // Then the block before arrives
    network.now = (slot - 1) * 6_000;
    let block = network.members[0].node.store().block(1).unwrap().unwrap();
    network.members[1].node.import(&block, None).unwrap();
    let output = network.with(1, |engine, chain, now| engine.tick(chain, now));
    let looked_at = |peer| {
        output
            .iter()
            .any(|o| matches!(o, Output::Disconnect(id, _) if *id == peer))
    };
    assert!(looked_at(EVIL) && looked_at(OTHER), "{output:?}");
}

/// A node without blocks that [`EVIL`] has introduced itself to, and the current slot.
fn listener() -> (Network, u64) {
    let mut network = Network::new(0, 5);
    network.members.clear();
    network.now = 60_000;
    network.join_as(load(&spec(1), usize::MAX, Disk::new()), None);
    introduce(&mut network, 0, EVIL, hello_of(&spec(1), 0, 0xee));
    network.run(100);
    let slot = (network.unix() - START) / 6;
    (network, slot)
}

/// What the only validator could propose to [`listener`].
fn propose(network: &Network, slot: u64, randomness: u8) -> (NewProposal, Block) {
    let (spec, node) = (spec(1), &network.members[0].node);
    let transactions = vec![transfer(1, 0, randomness)];
    let block = build_block_with(&spec, node.tip(), node.store(), slot, None, transactions)
        .unwrap()
        .block;
    let ballot = Ballot {
        height: 1,
        slot,
        block: block.header.id(),
    };
    let proposal = Proposal::sign(ballot, None, &spec.hash(), &validator_key(0), &[0; 32]);
    (NewProposal::new(proposal, &block), block)
}

/// The next proposer may be quick. The block of the current slot can still become final.
#[test]
fn a_proposal_for_the_next_slot_does_not_displace_the_current_one() {
    let (mut network, slot) = listener();
    let (current, block) = propose(&network, slot, 0);
    let (next, _) = propose(&network, slot + 1, 1);
    tell(&mut network, 0, EVIL, &Message::Proposal(current));
    tell(&mut network, 0, EVIL, &Message::Proposal(next));
    let id = block.header.id();
    let answer = Message::BlockTransactions {
        block: id,
        transactions: block.transactions,
    };
    tell(&mut network, 0, EVIL, &answer);
    assert_eq!(network.members[0].node.round_block(), Some(id));
}

/// Only whoever builds a block would notice them otherwise.
#[test]
fn transactions_that_a_block_has_made_impossible_leave() {
    let mut network = Network::new(2, 14);
    network.connect(0, 1);
    let spend = |sender: usize, nonce, action| {
        let mut body = transfer(sender, nonce, 0).body;
        body.action = action;
        account(sender).sign(body, nonce == 0, &[0; 32])
    };
    let send = |value: &str| Action::Call {
        to: account(8).address(),
        value: value.parse().unwrap(),
        input: Vec::new(),
    };
    network.cut(0, 1);
    let phrase = SeedPhrase::from_entropy(&[0; 32]);
    let next = Account::new(&phrase, 2, 1);
    let rotate = Action::RotateKey {
        new_key: next.public_key(),
    };
    // Member 1 hears of other ones than the validator
    let node = &mut network.members[1].node;
    for nonce in 0..3 {
        node.submit(spend(1, nonce, send("100"))).unwrap();
        node.submit(spend(2, nonce, send("1"))).unwrap();
        node.submit(spend(3, nonce, send("1"))).unwrap();
    }
    network.submit(0, spend(1, 0, send("850")));
    network.submit(0, spend(2, 0, rotate));
    network.submit(0, spend(3, 0, send("1")));
    network.connect(0, 1);
    network.run(20_000);
    let node = &network.members[1].node;
    assert_eq!(node.tip().height, 1);
    let waiting = |sender| node.pending(account(sender).address()).unwrap().next_nonce;
    // One more payment of 100 is possible, and none with the old key
    assert_eq!([1, 2, 3].map(waiting), [2, 1, 3]);

    // What others still pass on is not their fault
    let mut old = Vec::new();
    for randomness in 0..50 {
        let body = transfer(2, 1, 0).body;
        old.push(account(2).sign(body, false, &[randomness; 32]));
    }
    introduce(&mut network, 1, EVIL, hello_of(&spec(1), 0, 0xee));
    for _ in 0..3 {
        let output = tell(&mut network, 1, EVIL, &Message::Transactions(old.clone()));
        assert!(!is_disconnected(&output), "{output:?}");
    }
}

/// A report is free, but it still needs room among the transactions that wait.
#[test]
fn a_report_that_does_not_fit_is_sent_later() {
    let spec = spec_with_stakes(4);
    let mut network = Network::with_spec(&spec, 41);
    network.run(6_000);
    network.submit(0, delegate(0, 0, 4, "200"));
    network.run_until_elected(&[0, 1, 2, 3]);
    // Money for the first validator, so that it can fill its own queue
    let mut pay = transfer(1, 0, 0).body;
    pay.action = Action::Call {
        to: validator_address(0),
        value: "900".parse().unwrap(),
        input: Vec::new(),
    };
    network.submit(1, account(1).sign(pay, true, &[0; 32]));
    network.run(20_000);
    // No more blocks, so that the queue stays full
    (1..4).for_each(|member| network.crash(member));
    network.run(6_000);
    let node = &mut network.members[0].node;
    let key = validator_key(0);
    let mut nonce = node.pending(validator_address(0)).unwrap().next_nonce;
    loop {
        let mut body = transfer(1, nonce, 0).body;
        body.sender = validator_address(0);
        match node.submit(Transaction::sign(body, &key, false, &[0; 32])) {
            Ok(_) => nonce += 1,
            Err(SubmitError::Pool(_)) => break,
            Err(error) => panic!("{error}"),
        }
    }
    // The last validator votes for two blocks
    introduce(&mut network, 0, EVIL, hello_of(&spec, 10, 0xee));
    let node = &network.members[0].node;
    let number = node
        .validators()
        .number_of(&validator_key(3).public_key())
        .unwrap();
    for block in [[1; 32], [2; 32]] {
        let ballot = Ballot {
            height: node_height(&network) + 1,
            slot: (network.unix() - START) / 6,
            block,
        };
        let key = validator_key(3);
        let vote = Vote::sign(
            VoteKind::Prevote,
            ballot,
            &spec.hash(),
            (number, &key),
            &[0; 32],
        );
        tell(&mut network, 0, EVIL, &Message::Vote(vote));
    }
    network.run(13_000);
    assert!(matches!(network.faults[..], [Fault::DoubleVote { .. }]));
    network.restart(1, &spec);
    network.restart(2, &spec);
    network.connect_all(3);
    network.run(60_000);
    let ledger = network.members[1].node.ledger();
    let cheater = ledger.validator(validator_address(3)).unwrap().unwrap();
    assert!(cheater.banned);
}

fn node_height(network: &Network) -> u64 {
    network.members[0].node.tip().height
}

/// A peer that no member stands for, with what it is sent.
const STRANGER: PeerId = 0;

fn add_peer(network: &mut Network, member: usize, id: PeerId, outgoing: bool, hello: Hello) {
    network.with(member, |engine, chain, now| {
        engine.connected(id, outgoing, chain, now)
    });
    say_to(network, member, id, &Message::Hello(hello));
}

fn say_to(network: &mut Network, member: usize, id: PeerId, message: &Message) -> Vec<Output> {
    let output = network.with(member, |engine, chain, now| {
        engine.received(id, &message.encode(), chain, now)
    });
    // What goes to the other members still arrives
    network.carry_out(member, output.clone());
    output
}

fn requests(output: &[Output], from: PeerId) -> Option<Message> {
    output.iter().find_map(|action| match action {
        Output::Send(id, message) if *id == from => Some(message.clone()),
        _ => None,
    })
}

/// The newest block of a member, as it introduces itself.
fn hello_from(network: &Network, member: usize, node: u8) -> Hello {
    let tip = network.members[member].node.certified_tip().unwrap();
    Hello {
        node: [node; 16],
        tip,
        ..Attack::new().hello()
    }
}

#[test]
fn a_request_for_transactions_names_each_once_in_the_order_of_the_block() {
    let ask = |positions: &[u16]| {
        let mut attack = Attack::new().introduce();
        let node = &mut attack.network.members[0].node;
        node.submit(transfer(1, 0, 0)).unwrap();
        node.submit(transfer(2, 0, 0)).unwrap();
        attack.tick_after(6_000);
        let node = &attack.network.members[0].node;
        assert_eq!(node.tip().height, 4);
        let block = node.tip().id();
        attack.send(&Message::GetBlockTransactions {
            block,
            positions: positions.to_vec(),
        })
    };
    for fine in [&[][..], &[0], &[1], &[0, 1]] {
        assert!(!is_disconnected(&ask(fine)), "{fine:?}");
    }
    for wrong in [&[0, 0][..], &[1, 0], &[2], &[0, 1, 1]] {
        assert!(misbehaved(&ask(wrong)), "{wrong:?}");
    }
}

#[test]
fn an_answer_has_each_transaction_once_and_a_limited_size() {
    let spec = spec_with_contracts(1, 1);
    let mut network = Network::with_spec(&spec, 28);
    network.run(12_000);
    let mut ids = Vec::new();
    // About 4 MB in total
    let node = &mut network.members[0].node;
    for sender in [1, 2] {
        for nonce in 0..40 {
            let mut body = transfer(sender, nonce, 0).body;
            body.action = Action::Create {
                value: Amount::ZERO,
                init_code: vec![0; 48_000],
            };
            body.gas_limit = 16_000_000;
            let tx = account(sender).sign(body, nonce == 0, &[0; 32]);
            ids.push(tx.body.id());
            node.submit(tx).unwrap();
        }
    }
    let mut hello = Attack::new().hello();
    hello.rules = spec.fingerprint(2);
    add_peer(&mut network, 0, STRANGER, false, hello);
    let mut ask = |ids: Vec<Hash>| {
        let output = say_to(&mut network, 0, STRANGER, &Message::GetTransactions(ids));
        let (mut count, mut bytes) = (0, 0);
        for action in output {
            if let Output::Send(STRANGER, Message::Transactions(some)) = action {
                count += some.len();
                bytes += some.iter().map(|tx| tx.encode().len()).sum::<usize>();
            }
        }
        (count, bytes)
    };
    assert_eq!(ask(vec![ids[0]; 500]).0, 1);
    let (count, bytes) = ask(ids);
    assert!(count > 10, "{count}");
    assert!(bytes <= 3_000_000, "{bytes}");
}

/// A new node that asks a peer which keeps it busy first, and an honest one next.
fn download_beside(answer: impl Fn(&Network) -> Message) {
    let mut network = Network::new(1, 21);
    grow(&mut network, 40);
    network.join();
    let hello = hello_from(&network, 0, 0xee);
    add_peer(&mut network, 1, STRANGER, false, hello);
    network.connect(1, 0);
    for _ in 0..12 {
        network.run(5_000);
        let message = answer(&network);
        say_to(&mut network, 1, STRANGER, &message);
    }
    assert_eq!(network.heights(), [40, 40]);
}

#[test]
fn only_the_expected_block_buys_a_download_more_time() {
    download_beside(|network| {
        let block = network.members[0].node.store().block(1);
        Message::Block(block.unwrap().unwrap())
    });
}

#[test]
fn a_download_has_to_be_fast_enough_as_a_whole() {
    let mut network = Network::new(1, 22);
    grow(&mut network, 16);
    network.join();
    let store = network.members[0].node.store();
    let blocks: Vec<Block> = (1..=16).map(|h| store.block(h).unwrap().unwrap()).collect();
    let certificate = store.certificate(16).unwrap().unwrap();
    let hello = hello_from(&network, 0, 0xee);
    add_peer(&mut network, 1, STRANGER, false, hello);
    let headers = blocks.iter().map(|block| block.header.clone()).collect();
    let proof = Message::Headers {
        headers,
        certificate,
    };
    say_to(&mut network, 1, STRANGER, &proof);
    // Each block comes just in time, but all of them take far too long
    let mut sent = 0;
    for block in blocks {
        network.run(9_000);
        if !network.members[1].disconnects.is_empty() {
            break;
        }
        say_to(&mut network, 1, STRANGER, &Message::Block(block));
        sent += 1;
    }
    assert_eq!(network.members[1].disconnects, [DisconnectReason::Timeout]);
    assert!((5..12).contains(&sent), "{sent}");
}

#[test]
fn downloads_take_turns() {
    let mut network = Network::new(1, 23);
    grow(&mut network, 40);
    network.join();
    let store = network.members[0].node.store();
    let blocks: Vec<Block> = (1..=16).map(|h| store.block(h).unwrap().unwrap()).collect();
    let certificate = store.certificate(16).unwrap().unwrap();
    for (id, node) in [(1, 0xe1), (2, 0xe2)] {
        let hello = hello_from(&network, 0, node);
        add_peer(&mut network, 1, id, false, hello);
    }
    let headers = blocks.iter().map(|block| block.header.clone()).collect();
    let proof = Message::Headers {
        headers,
        certificate,
    };
    say_to(&mut network, 1, 1, &proof);
    let mut output = Vec::new();
    for block in blocks {
        output = say_to(&mut network, 1, 1, &Message::Block(block));
    }
    // The first one has just had its turn
    let next = Message::GetBlocks { from: 17 };
    assert_eq!(requests(&output, 2), Some(next), "{output:?}");
    assert_eq!(requests(&output, 1), None);
}

/// Claims cost nothing, so they must not slow down whoever has proven to have the blocks.
#[test]
fn proven_blocks_come_before_mere_claims() {
    let mut network = Network::new(1, 23);
    grow(&mut network, 40);
    network.join();
    let hello = hello_from(&network, 0, 0xe1);
    add_peer(&mut network, 1, 1, false, hello.clone());
    for (id, node) in [(2, 0xe2), (3, 0xe3)] {
        let mut claim = hello.clone();
        claim.node = hello_from(&network, 0, node).node;
        let (header, _) = claim.tip.as_mut().unwrap();
        header.validators_root = [7; 32];
        add_peer(&mut network, 1, id, false, claim);
    }
    let store = network.members[0].node.store();
    let blocks: Vec<Block> = (1..=16).map(|h| store.block(h).unwrap().unwrap()).collect();
    let proof = Message::Headers {
        headers: blocks.iter().map(|block| block.header.clone()).collect(),
        certificate: store.certificate(16).unwrap().unwrap(),
    };
    say_to(&mut network, 1, 1, &proof);
    let mut output = Vec::new();
    for block in blocks {
        output = say_to(&mut network, 1, 1, &Message::Block(block));
    }
    let next = Message::GetBlocks { from: 17 };
    assert_eq!(requests(&output, 1), Some(next), "{output:?}");
    // But if it is slow, the others get a chance
    network.now += 11_000;
    let output = network.with(1, |engine, chain, now| engine.tick(chain, now));
    assert!(requests(&output, 2).is_some(), "{output:?}");
}

/// Every node tells its id to everybody, so somebody else may be first to use it.
#[test]
fn nobody_can_keep_a_node_away_with_its_id() {
    const VICTIM: PeerId = 667;
    let mut attack = Attack::new().introduce();
    let hello = attack.hello();
    let network = &mut attack.network;
    let output = network.with(0, |engine, chain, now| {
        engine.connected(VICTIM, false, chain, now)
    });
    assert!(!output.is_empty());
    let output = tell(network, 0, VICTIM, &Message::Hello(hello));
    let closed = |output: &[Output]| {
        let mut output = output.iter();
        output.any(|action| matches!(action, Output::Disconnect(..)))
    };
    assert!(!closed(&output), "{output:?}");
    // The first one may be the same node on a dead connection
    assert!(output.contains(&Output::Send(EVIL, Message::Ping)));
    tell(network, 0, VICTIM, &Message::Ping);
    network.now += 5_500;
    let output = network.with(0, |engine, chain, now| engine.tick(chain, now));
    assert!(is_disconnected(&output));
    assert_eq!(network.members[0].engine.peer_count(), 1);
}

#[test]
fn a_connection_that_a_node_has_opened_is_not_closed_by_a_call() {
    // The ids are in either order
    for (own, other) in [(0, 1), (1, 0)] {
        let mut network = Network::new(2, 24);
        network.connect(own, other);
        network.run(2_000);
        let link = *network.members[own].links.keys().next().unwrap();
        // Somebody who says that it is the other node
        let mut hello = Attack::new().hello();
        hello.node = *b"\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01kv0\x06";
        hello.node[..12].fill(other as u8 + 1);
        hello.votes = true;
        add_peer(&mut network, own, STRANGER, false, hello);
        network.news.clear();
        network.submit(own, transfer(1, 0, 0));
        network.run(15_000);
        assert!(network.members[own].disconnects.is_empty());
        assert!(network.members[own].links.contains_key(&link));
        assert_eq!(network.members[own].engine.peer_count(), 1);
        assert!(!network.news.contains(&(own, STRANGER)));
        assert_eq!(network.heights(), [1, 1]);
    }
}

#[test]
fn two_nodes_that_call_each_other_send_news_over_their_own_connection() {
    for (first, second) in [(0, 1), (1, 0)] {
        let mut network = Network::of_validators(2, 25);
        // `of_validators` has connected 1 to 0 already. Start over, in this order
        network.cut(1, 0);
        network.run(1_000);
        network.news.clear();
        network.connect(first, second);
        let opened: Vec<PeerId> = network.members[first].links.keys().copied().collect();
        network.connect(second, first);
        network.run(2_000);
        let own = |member: usize, network: &Network| {
            let links = &network.members[member].links;
            let new = links.keys().filter(|id| !opened.contains(id));
            if member == first {
                opened[0]
            } else {
                *new.max().unwrap()
            }
        };
        let (a, b) = (own(first, &network), own(second, &network));
        network.news.clear();
        network.submit(0, transfer(1, 0, 0));
        network.submit(1, transfer(2, 0, 0));
        network.run(20_000);
        network.assert_agreement();
        assert!(network.members[0].node.tip().height > 0);
        assert_eq!(network.news, [(first, a), (second, b)].into());
        for member in &network.members {
            assert_eq!((member.engine.peer_count(), member.links.len()), (1, 2));
            assert!(member.disconnects.is_empty());
            assert_eq!(member.engine.latencies().count(), 1);
        }
    }
}

/// Programs from before close one of the two connections. Whichever it is, the other
/// one has to carry everything.
#[test]
fn one_of_two_connections_is_enough() {
    for keep in [0, 1] {
        let mut network = Network::new(2, 26);
        network.connect(0, 1);
        let first: Vec<PeerId> = network.members[0].links.keys().copied().collect();
        network.connect(1, 0);
        network.run(2_000);
        let links = &mut network.members[0].links;
        let drop = links
            .keys()
            .copied()
            .find(|id| first.contains(id) != (keep == 0));
        let drop = drop.unwrap();
        network.close(0, drop);
        network.deliver(0, Event::Closed(drop));
        network.run(1_000);
        grow(&mut network, 3);
        network.run(2_000);
        assert_eq!(network.heights(), [3, 3]);
    }
}

#[test]
fn nobody_can_use_up_what_another_peer_may_offer() {
    let mut attack = Attack::new();
    for (id, node) in [(1, 0xe1), (2, 0xe2), (3, 0xe3)] {
        let mut hello = attack.hello();
        (hello.node, hello.votes) = ([node; 16], true);
        add_peer(&mut attack.network, 0, id, false, hello);
    }
    let junk = |from: u32| {
        let keys = from..from + 1_000;
        keys.map(|i| sha3_256(&[&i.to_le_bytes()]))
            .collect::<Vec<Hash>>()
    };
    let asked = |output: &[Output], from| {
        let mut all = Vec::new();
        for action in output {
            if let Output::Send(id, Message::GetVotes(keys) | Message::GetTransactions(keys)) =
                action
                && *id == from
            {
                all.extend(keys.iter().copied());
            }
        }
        all
    };
    let vote = sha3_256(&[b"a vote"]);
    for (offer, most) in [
        (Message::HaveVotes as fn(Vec<Hash>) -> Message, 256),
        (Message::HaveTransactions, 2_000),
    ] {
        let first = say_to(&mut attack.network, 0, 1, &offer(junk(0)));
        let more = say_to(&mut attack.network, 0, 1, &offer(junk(1_000)));
        let last = say_to(&mut attack.network, 0, 1, &offer(junk(2_000)));
        let total = asked(&first, 1).len() + asked(&more, 1).len() + asked(&last, 1).len();
        assert_eq!(total, most);
        let honest = say_to(&mut attack.network, 0, 2, &offer(vec![vote]));
        assert_eq!(asked(&honest, 2), [vote]);
    }
    // The one who was asked does not answer, so the next one is asked
    say_to(&mut attack.network, 0, 3, &Message::HaveVotes(vec![vote]));
    let output = attack.tick_after(1_100);
    assert_eq!(asked(&output, 3), [vote]);
}

/// Else it could offer a transaction again and again, always first, and keep it away.
#[test]
fn whoever_does_not_send_a_transaction_is_not_asked_again_before_others() {
    let mut attack = Attack::new();
    for (id, node) in [(1, 0xe1), (2, 0xe2)] {
        let mut hello = attack.hello();
        hello.node = [node; 16];
        add_peer(&mut attack.network, 0, id, false, hello);
    }
    let wanted = sha3_256(&[b"a transaction"]);
    let offer = Message::HaveTransactions(vec![wanted]);
    let asks = |output: &[Output], from| {
        let request = Message::GetTransactions(vec![wanted]);
        output.contains(&Output::Send(from, request))
    };
    assert!(asks(&say_to(&mut attack.network, 0, 1, &offer), 1));
    for _ in 0..3 {
        // Each time, both offer it, and the first one is faster
        assert_eq!(say_to(&mut attack.network, 0, 1, &offer), []);
        assert_eq!(say_to(&mut attack.network, 0, 2, &offer), []);
    }
    let output = attack.tick_after(5_100);
    assert!(asks(&output, 2) && !asks(&output, 1), "{output:?}");
}

#[test]
fn a_transaction_that_rests_on_waiting_ones_is_not_held_against_anybody() {
    let forged = |nonce: u64| {
        let mut tx = transfer(1, nonce, 0);
        tx.signature = transfer(2, nonce, 0).signature;
        tx
    };
    let mut attack = Attack::new().introduce();
    let node = &mut attack.network.members[0].node;
    node.submit(transfer(1, 0, 0)).unwrap();
    // The peer may hold another transaction with the number before, with another key
    // More than anybody may send of what is surely wrong, which is 100
    let mut send = |nonce| {
        let message = Message::Transactions(vec![forged(nonce); 50]);
        [0; 3].map(|_| attack.send(&message)).concat()
    };
    assert!(!is_disconnected(&send(1)));
    // Nothing waits before this one, so every node judges it the same way
    assert!(misbehaved(&send(0)));
}

#[test]
fn a_block_that_cannot_exist_yet_is_refused() {
    let attack = Attack::new();
    let (block, certificate) = attack.next_block();
    let mut header = block.header;
    header.validators_root = [7; 32];
    for height in [1_000, u64::MAX] {
        header.height = height;
        let mut attack = Attack::new();
        let mut hello = attack.hello();
        hello.tip = Some((header.clone(), certificate.clone()));
        assert!(misbehaved(&attack.send(&Message::Hello(hello))));
        let mut attack = Attack::new().introduce();
        let new = NewBlock {
            header: header.clone(),
            certificate: certificate.clone(),
            transactions: vec![],
        };
        assert!(misbehaved(&attack.send(&Message::NewBlock(new))));
    }
}

#[test]
fn a_claim_is_dropped_once_it_brings_nothing() {
    let mut attack = Attack::new();
    let (mut block, certificate) = attack.next_block();
    block.header.validators_root = [7; 32];
    block.header.height = 8;
    let mut hello = attack.hello();
    hello.tip = Some((block.header, certificate));
    attack.send(&Message::Hello(hello));
    let store = attack.network.members[0].node.store();
    let old = Message::Headers {
        headers: vec![store.header(3).unwrap().unwrap()],
        certificate: store.certificate(3).unwrap().unwrap(),
    };
    // No new request after that, or it would go on forever
    assert_eq!(attack.send(&old), []);
}

#[test]
fn a_few_liars_do_not_keep_people_waiting() {
    let mut network = Network::new(1, 27);
    grow(&mut network, 16);
    let honest = |n| hello_from(&network, 0, n);
    let mut lie = honest(0xe0);
    let (header, _) = lie.tip.as_mut().unwrap();
    header.validators_root = [7; 32];
    header.height = 17;
    let friends = [honest(0xa1), honest(0xa2), honest(0xa3)];
    let claimed = |network: &Network| network.members[0].engine.claimed_height(16);
    assert_eq!(claimed(&network), None);
    add_peer(&mut network, 0, STRANGER, false, lie.clone());
    assert_eq!(claimed(&network), Some(17));
    for (id, friend) in (100..).zip(friends) {
        add_peer(&mut network, 0, id, true, friend);
    }
    assert_eq!(claimed(&network), None);
    lie.node = [0xe1; 16];
    add_peer(&mut network, 0, 200, false, lie.clone());
    assert_eq!(claimed(&network), None);
    // Half of them, and this node may really be behind
    lie.node = [0xe2; 16];
    add_peer(&mut network, 0, 201, false, lie);
    assert_eq!(network.members[0].engine.peer_count(), 6);
    assert_eq!(claimed(&network), Some(17));
    // Nothing that a node does depends on them
    assert_eq!(network.members[0].engine.best_height(), 16);
}

#[test]
fn a_peer_with_proven_blocks_counts_as_ahead() {
    let mut network = Network::new(1, 27);
    grow(&mut network, 16);
    network.join();
    let mut hello = hello_from(&network, 0, 0xee);
    // Validators that the new node does not know of, as far as the introduction goes
    let (header, _) = hello.tip.as_mut().unwrap();
    header.validators_root = [7; 32];
    add_peer(&mut network, 1, STRANGER, false, hello);
    let behind =
        |network: &mut Network| network.with(1, |engine, chain, _| Ok(engine.is_behind(chain)));
    assert!(!behind(&mut network));
    // People already see that there is more to come
    assert_eq!(network.members[1].engine.claimed_height(0), Some(16));
    let store = network.members[0].node.store();
    let proof = Message::Headers {
        headers: (1..=16)
            .map(|h| store.header(h).unwrap().unwrap())
            .collect(),
        certificate: store.certificate(16).unwrap().unwrap(),
    };
    say_to(&mut network, 1, STRANGER, &proof);
    assert!(behind(&mut network));
    assert_eq!(network.members[1].engine.best_height(), 16);
}

/// Four validators, a server that takes transactions (4) and calls them, and a spy (5) that
/// says it is a validator, and calls everybody.
fn network_with_spy(seed: u8) -> Network {
    let mut network = Network::of_validators(4, seed);
    for _ in 0..2 {
        network.join_as(load(&spec(4), usize::MAX, Disk::new()), None);
    }
    let unix = network.unix();
    for member in [4, 5] {
        let Member { node, engine, .. } = &mut network.members[member];
        *engine = Engine::new([member as u8 + 1; 16], true, &ChainView::at(node, unix));
    }
    (0..4).for_each(|validator| network.connect(4, validator));
    (0..5).for_each(|other| network.connect(5, other));
    network.run(2_000);
    network
}

impl Network {
    fn submit_private(&mut self, member: usize, tx: Transaction) -> u64 {
        let until = self.unix() + MAX_PRIVATE_SECONDS;
        let node = &mut self.members[member].node;
        node.submit_private(tx, until, true).unwrap();
        until
    }

    fn holds_private(&self, member: usize, id: &Hash) -> bool {
        self.members[member].node.private_until(id).is_some()
    }
}

#[test]
fn a_private_transaction_reaches_the_validators_and_nobody_else() {
    let mut network = network_with_spy(61);
    let (first, second) = (transfer(0, 0, 0), transfer(0, 1, 0));
    // The public one behind it would tell that there is something before it
    let (id, next) = (first.body.id(), second.body.id());
    network.submit_private(4, first);
    network.submit(4, second);
    let mut was_held = false;
    while network.members[5].node.tip().height < 1 {
        network.run(100);
        assert!(network.now < 60_000);
        let spy = &network.members[5].node;
        assert!(!network.holds_private(5, &id));
        // Once a validator has the block, the next one is no secret anymore
        if network.heights().iter().all(|height| *height == 0) {
            assert_eq!((spy.waiting(), network.sent("HaveTransactions")), (0, 0));
            for member in &network.members {
                let node = &member.node;
                let sender = account(0).address();
                assert!(node.waiting_transaction(&id).is_none() && node.waiting_ids().is_empty());
                assert_eq!(node.public_pending(sender).unwrap().next_nonce, 0);
            }
            was_held |= (0..4).all(|validator| network.holds_private(validator, &id));
        }
    }
    assert!(was_held);
    network.run(30_000);
    network.assert_agreement();
    for member in &network.members {
        let sender = member.node.account(account(0).address()).unwrap();
        assert_eq!((sender.nonce, member.node.waiting()), (2, 0));
        assert!(member.node.private_until(&id).is_none());
        assert!(member.node.waiting_transaction(&next).is_none());
        assert!(member.disconnects.is_empty());
    }
}

#[test]
fn a_private_transaction_is_dropped_after_its_time() {
    let mut network = network_with_spy(62);
    // Nothing can be decided with two
    network.crash(0);
    network.crash(1);
    let tx = transfer(0, 0, 0);
    let id = tx.body.id();
    let until = network.submit_private(4, tx.clone());
    network.run(5_000);
    assert!((2..5).all(|member| network.holds_private(member, &id)));
    while network.unix() + 1 < until {
        network.run(1_000);
    }
    assert!((2..5).all(|member| network.holds_private(member, &id)));
    network.run(2_000);
    assert!((2..6).all(|member| !network.holds_private(member, &id)));
    assert_eq!(network.sent("HaveTransactions"), 0);
    // The number is free again
    network.submit(4, tx);
    let spec = spec(4);
    network.restart(0, &spec);
    (1..5).for_each(|other| network.connect(0, other));
    network.run_until_height(1, &[0, 2, 3, 4, 5]);
}

impl Network {
    fn run_until_height(&mut self, height: u64, members: &[usize]) {
        let start = self.now;
        while !(members.iter()).all(|member| self.members[*member].node.tip().height >= height) {
            assert!(self.now < start + 120_000, "{:?}", self.heights());
            self.run(100);
        }
    }
}

/// A validator that starts again has forgotten it, and nobody else may tell it.
#[test]
fn a_validator_gets_a_private_transaction_again_after_a_restart() {
    let mut network = network_with_spy(63);
    network.crash(0);
    network.crash(1);
    let tx = transfer(0, 0, 0);
    let id = tx.body.id();
    network.submit_private(4, tx);
    network.run(3_000);
    let spec = spec(4);
    for validator in [0, 1] {
        network.restart(validator, &spec);
    }
    network.connect(0, 1);
    for validator in [0, 1] {
        (2..4).for_each(|other| network.connect(validator, other));
        network.connect(4, validator);
    }
    network.run_until(1);
    let included = network.members[0].node.store().block(1).unwrap().unwrap();
    assert_eq!(included.transactions[0].body.id(), id);
    assert_eq!(network.sent("HaveTransactions"), 0);

    // Nor does it matter if it loses one without anybody noticing
    let tx = transfer(0, 1, 0);
    let id = tx.body.id();
    network.crash(2);
    network.crash(3);
    network.submit_private(4, tx.clone());
    network.run(3_000);
    assert!(network.holds_private(0, &id));
    let mut lost = load(&spec, usize::MAX, network.members[0].disk.clone());
    std::mem::swap(&mut network.members[0].node, &mut lost);
    let seed = sha3_256(&[b"again"]);
    network.members[0]
        .node
        .vote_with(validator_key(0), seed)
        .unwrap();
    assert!(!network.holds_private(0, &id));
    network.run(20_000);
    assert!(network.holds_private(0, &id));
}

/// Whoever has the signed transaction may show it, for example because it takes too long.
#[test]
fn a_private_transaction_can_be_made_public() {
    let mut network = network_with_spy(64);
    network.crash(0);
    network.crash(1);
    let tx = transfer(0, 0, 0);
    let id = tx.body.id();
    network.submit_private(4, tx.clone());
    network.run(3_000);
    assert_eq!(network.members[5].node.waiting(), 0);
    network.submit(4, tx.clone());
    network.run(3_000);
    for member in &mut network.members[2..6] {
        let node = &mut member.node;
        assert!(node.waiting_transaction(&id).is_some() && node.private_until(&id).is_none());
        // And not the other way round
        let again = node.submit_private(tx.clone(), u64::MAX, true);
        let Err(SubmitError::Pool(PoolError::AlreadyKnown)) = again else {
            panic!("{again:?}");
        };
    }
}

#[test]
fn only_new_nodes_that_were_called_get_private_transactions() {
    let mut node = new_node(usize::MAX);
    let mut chain = ChainView::at(&mut node, START);
    let hello = |version: u8, votes: bool, number: u8| {
        let mut id = [number; 16];
        id[12..].copy_from_slice(&[b'k', b'v', b'0', version]);
        let hello = Hello {
            version: 3,
            genesis: spec(1).hash(),
            rules: spec(1).fingerprint(0),
            node: id,
            votes,
            tip: None,
            first_block: 0,
        };
        Message::Hello(hello).encode()
    };
    for (outgoing, version, votes, expected) in [
        (true, 6, true, 1),
        // It would take the message for nonsense, and ban this node
        (true, 5, true, 0),
        (true, 6, false, 0),
        // Anybody can call and say this
        (false, 6, true, 0),
    ] {
        let mut engine = Engine::new([9; 16], true, &chain);
        engine.connected(1, outgoing, &chain, 0).unwrap();
        assert_eq!(engine.private_peers(), 0);
        let hello = hello(version, votes, 1);
        engine.received(1, &hello, &mut chain, 0).unwrap();
        assert_eq!(
            engine.private_peers(),
            expected,
            "{outgoing} {version} {votes}"
        );
    }
}

#[test]
fn a_private_transaction_needs_a_price_and_a_limit_of_time() {
    let mut network = network_with_spy(65);
    let now = network.unix();
    let tx = transfer(0, 0, 0);
    let mut cheap = tx.body.clone();
    cheap.max_fee_per_gas = Amount::from_units(1);
    let cheap = account(0).sign(cheap, true, &[0; 32]);
    let node = &mut network.members[4].node;
    let refused = node.submit_private(cheap, now + 10, true);
    let Err(SubmitError::Invalid(InvalidTransaction::FeeTooLow)) = refused else {
        panic!("{refused:?}");
    };
    // Validators do not believe that one may wait for longer
    for (until, expected) in [
        (now + MAX_PRIVATE_SECONDS + 60, false),
        (now, false),
        (now + 60, true),
    ] {
        let mut chain = ChainView::at(&mut network.members[0].node, now);
        kisi_net::Chain::submit_private(&mut chain, tx.clone(), until).unwrap();
        assert_eq!(network.holds_private(0, &tx.body.id()), expected);
    }
    // And nobody else keeps one that was sent to them
    let mut chain = ChainView::at(&mut network.members[5].node, now);
    kisi_net::Chain::submit_private(&mut chain, tx.clone(), now + 60).unwrap();
    assert!(!network.holds_private(5, &tx.body.id()));
}
