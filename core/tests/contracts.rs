//! Runs natively and on wasm32.

use std::sync::OnceLock;

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, Rules, Transaction, TransactionBody, Upgrade,
    block::{Block, Header},
    crypto::{Domain, Hash, MlDsa44, SecretKey, SignatureScheme, sha3_256},
    evm::{MAX_CALL_GAS, ML_DSA_44_GAS, Outcome, keccak},
    ledger::{
        InvalidTransaction, Ledger, Simulation, build_block, genesis_block, intrinsic_gas,
        next_base_fee, verify_block,
    },
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_474;
const START: u64 = 1_800_000_000;
const POOL: Address = Address::from_bytes([0xcc; 20]);
/// Contracts exist from this slot on.
const ACTIVE: u64 = 10;

fn kisi(text: &str) -> Amount {
    text.parse().unwrap()
}

fn account(index: usize) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let accounts = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[0; 32]);
        (0..4).map(|i| Account::new(&phrase, i, 0)).collect()
    });
    &accounts[index]
}

fn proposer() -> Address {
    Address::from_first_key(&SecretKey::ml_dsa_44(&[0xaa; 32]).public_key())
}

fn code(json: &str) -> Vec<u8> {
    let artifact: serde_json::Value = serde_json::from_str(json).unwrap();
    let hex = &artifact["bytecode"].as_str().unwrap()[2..];
    let bytes = (0..hex.len()).step_by(2);
    bytes
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn probe_code() -> Vec<u8> {
    code(include_str!("../../contracts/build/Probe.json"))
}

fn word(number: u128) -> Hash {
    let mut word = [0; 32];
    word[16..].copy_from_slice(&number.to_be_bytes());
    word
}

fn address_word(address: Address) -> Hash {
    let mut word = [0; 32];
    word[12..].copy_from_slice(address.as_bytes());
    word
}

fn number(word: &[u8]) -> u128 {
    assert_eq!(word[..16], [0; 16]);
    u128::from_be_bytes(word[16..32].try_into().unwrap())
}

/// Encodes a call of a function whose arguments all have a fixed size.
fn call(signature: &str, arguments: &[Hash]) -> Vec<u8> {
    let mut input = keccak(signature.as_bytes())[..4].to_vec();
    arguments.iter().for_each(|word| input.extend(word));
    input
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
}

impl Chain {
    fn new(contracts: bool) -> Self {
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: START,
            rules: Rules::default(),
            community_pool: POOL,
            validators: vec![SecretKey::ml_dsa_44(&[0xaa; 32]).public_key()],
            balances: (0..4)
                .map(|i| (account(i).address(), kisi("1000")))
                .collect(),
            nonces: vec![],
        };
        let upgrade = Upgrade {
            slot: ACTIVE,
            rules: None,
            validators: None,
            contracts,
            staking: None,
            extended: false,
            services: false,
            revised: false,
        };
        let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        Self { spec, store, tip }
    }

    /// With contracts, and one of them deployed by account 0.
    fn with_probe() -> (Self, Address) {
        let mut chain = Self::new(true);
        let create = chain.create(0, probe_code());
        let (_, outcomes) = chain.add_in(ACTIVE, vec![create]);
        let probe = outcomes[0].created.expect("the contract was created");
        (chain, probe)
    }

    fn sign(&self, sender: usize, nonce: u64, gas_limit: u64, action: Action) -> Transaction {
        let sender = account(sender);
        let body = TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: sender.address(),
            gas_limit,
            max_fee_per_gas: Amount::from_units(20_000_000_000),
            max_tip_per_gas: Amount::from_units(500_000_000),
            action,
        };
        sender.sign(body, nonce == 0, &[0; 32])
    }

    fn nonce(&self, sender: usize) -> u64 {
        let ledger = self.ledger();
        ledger.account(account(sender).address()).unwrap().nonce
    }

    fn create(&self, sender: usize, init_code: Vec<u8>) -> Transaction {
        let value = Amount::ZERO;
        let action = Action::Create { value, init_code };
        self.sign(sender, self.nonce(sender), 10_000_000, action)
    }

    fn call(&self, sender: usize, to: Address, value: Amount, input: Vec<u8>) -> Transaction {
        let action = Action::Call { to, value, input };
        self.sign(sender, self.nonce(sender), 10_000_000, action)
    }

    /// Adds a block after it was checked like one from another node.
    fn add_in(&mut self, slot: u64, txs: Vec<Transaction>) -> (Block, Vec<Outcome>) {
        let new = build_block(&self.spec, &self.tip, &self.store, slot, txs.clone()).unwrap();
        assert_eq!(new.rejected, []);
        assert_eq!(new.block.transactions.len(), txs.len());
        let block = new.block;
        let result = verify_block(&self.spec, &self.tip, &self.store, &block).unwrap();
        assert_eq!(result.outcomes, new.result.outcomes);
        self.store.write(result.update);
        self.tip = block.header.clone();
        (block, result.outcomes)
    }

    fn add(&mut self, tx: Transaction) -> Outcome {
        self.add_in(self.tip.slot + 1, vec![tx]).1.remove(0)
    }

    fn reject(&self, tx: Transaction) -> InvalidTransaction {
        let slot = self.tip.slot + 1;
        let new = build_block(&self.spec, &self.tip, &self.store, slot, [tx]).unwrap();
        new.rejected[0].1
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn balance(&self, address: Address) -> Amount {
        self.ledger().account(address).unwrap().balance
    }

    fn simulation(&self, to: Address, input: Vec<u8>) -> Simulation {
        Simulation {
            sender: account(1).address(),
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: vec![],
            gas_limit: MAX_CALL_GAS,
            encoded_len: 0,
        }
    }

    /// Asks a contract something, without a transaction.
    fn read(&self, to: Address, input: Vec<u8>) -> Vec<u8> {
        let call = self.simulation(to, input);
        let outcome = call
            .run(&self.spec, &self.tip, &self.store, self.tip.slot + 1)
            .unwrap();
        assert!(outcome.receipt.success);
        outcome.output
    }

    fn slot(&self, probe: Address, key: u128) -> u128 {
        number(&self.read(probe, call("slots(uint256)", &[word(key)])))
    }
}

#[test]
fn contracts_exist_only_after_their_upgrade() {
    let mut chain = Chain::new(true);
    let to = account(1).address();
    let input = vec![1];
    let unsupported = InvalidTransaction::ContractsNotSupported;
    assert_eq!(chain.reject(chain.create(0, probe_code())), unsupported);
    assert_eq!(
        chain.reject(chain.call(0, to, Amount::ZERO, input)),
        unsupported
    );
    // Until then, the results are not part of the block
    let transfer = chain.call(1, POOL, kisi("1"), vec![]);
    let (block, _) = chain.add_in(1, vec![transfer]);
    assert_eq!(
        (block.header.version, block.header.results_root),
        (1, [0; 32])
    );

    let create = chain.create(0, probe_code());
    let (block, outcomes) = chain.add_in(ACTIVE, vec![create]);
    assert_eq!(block.header.version, 2);
    assert_ne!(block.header.results_root, [0; 32]);
    let probe = outcomes[0].created.unwrap();
    // The same address that every Ethereum tool computes: keccak(rlp([sender, 0]))
    let mut rlp = vec![0xd6, 0x94];
    rlp.extend(account(0).address().as_bytes());
    rlp.push(0x80);
    assert_eq!(probe.as_bytes()[..], keccak(&rlp)[12..]);
    let ledger = chain.ledger();
    let stored = ledger.code(probe).unwrap().unwrap();
    assert!(stored.len() > 1_000 && stored.len() < probe_code().len());
    assert_eq!(ledger.account(probe).unwrap().nonce, 1);
    assert_eq!(ledger.code(account(0).address()).unwrap(), None);
}

#[test]
fn a_call_changes_the_state_and_leaves_a_log() {
    let (mut chain, probe) = Chain::with_probe();
    let store = call("store(uint256,uint256)", &[word(7), word(42)]);
    let outcome = chain.add(chain.call(1, probe, Amount::ZERO, store));
    assert!(outcome.receipt.success);
    assert_eq!(chain.slot(probe, 7), 42);
    let [log] = &outcome.receipt.logs[..] else {
        panic!("{outcome:?}")
    };
    assert_eq!(log.address, probe);
    let event = keccak(b"Stored(address,uint256,uint256)");
    let topics = [event, address_word(account(1).address()), word(7)];
    assert_eq!(log.topics, topics);
    assert_eq!(log.data, word(42));

    // Emptied slots disappear
    let fill = call("fill(uint256,uint256)", &[word(500), word(20)]);
    chain.add(chain.call(1, probe, Amount::ZERO, fill));
    assert_eq!(chain.slot(probe, 519), 520);
    let clear = call("clear(uint256,uint256)", &[word(500), word(20)]);
    chain.add(chain.call(1, probe, Amount::ZERO, clear));
    assert_eq!(chain.slot(probe, 519), 0);
}

#[test]
fn a_failed_call_only_costs_gas() {
    let (mut chain, probe) = Chain::with_probe();
    let sender = account(1).address();
    let before = chain.balance(sender);
    let fail = call("fail(uint256)", &[word(3)]);
    let outcome = chain.add(chain.call(1, probe, Amount::ZERO, fail));
    assert!(!outcome.receipt.success);
    assert_eq!(outcome.receipt.logs, []);
    // Tools turn this into a readable error
    let error = call("TooLow(uint256,uint256)", &[word(5), word(3)]);
    assert_eq!(outcome.output, error);
    assert_eq!(chain.slot(probe, 1), 0);
    assert_eq!(chain.nonce(1), 1);
    let price = Amount::from_units(chain.tip.base_fee.units() + 500_000_000);
    let fee = price.checked_mul(outcome.receipt.gas_used).unwrap();
    assert_eq!(chain.balance(sender), before.checked_sub(fee).unwrap());

    // An endless loop uses up its limit, but no more
    let burn = call("burn(uint256)", &[word(u128::MAX)]);
    let outcome = chain.add(chain.call(1, probe, Amount::ZERO, burn));
    assert!(!outcome.receipt.success);
    assert_eq!(outcome.receipt.gas_used, 10_000_000);
    // Money sent along with a failed call stays with the sender
    let half = chain.call(1, probe, kisi("0.5"), call("deposit()", &[]));
    assert!(!chain.add(half).receipt.success);
    assert_eq!(chain.balance(probe), Amount::ZERO);
}

#[test]
fn one_ether_in_solidity_is_one_kisi() {
    let (mut chain, probe) = Chain::with_probe();
    let deposit = chain.call(2, probe, Amount::ONE_KISI, call("deposit()", &[]));
    assert!(chain.add(deposit).receipt.success);
    assert_eq!(chain.balance(probe), Amount::ONE_KISI);
    // A contract can pay out to an address that nobody has used before
    let new = Address::from_bytes([0x77; 20]);
    let pay = call("pay(address)", &[address_word(new)]);
    let pay = chain.call(2, probe, kisi("2.5"), pay);
    assert!(chain.add(pay).receipt.success);
    assert_eq!(chain.balance(new), kisi("2.5"));
}

#[test]
fn a_contract_can_check_a_post_quantum_signature() {
    let (mut chain, probe) = Chain::with_probe();
    let key = MlDsa44::secret_key_from_seed(&[5; 32]);
    let message = [7; 32];
    let signature = MlDsa44::sign(&key, Domain::Contract, &message, &[0; 32]);
    let valid = [&message[..], &signature, &MlDsa44::public_key_bytes(&key)].concat();
    let transaction = MlDsa44::sign(&key, Domain::Transaction, &message, &[0; 32]);
    let mut replayed = valid.clone();
    replayed[32..32 + MlDsa44::SIGNATURE_LEN].copy_from_slice(&transaction);
    let mut forged = valid.clone();
    forged[0] ^= 1;

    let verify = |input: &[u8]| {
        // One argument of variable length: its position, its length, and the data
        let mut data = call("verify(bytes)", &[word(32), word(input.len() as u128)]);
        data.extend(input);
        data.resize(4 + 64 + input.len().next_multiple_of(32), 0);
        data
    };
    let checks = |input: &[u8]| number(&chain.read(probe, verify(input))) == 1;
    assert!(checks(&valid));
    assert!(!checks(&forged));
    assert!(!checks(&valid[1..]));
    assert!(!checks(&[]));
    // Signed for something else, so a contract cannot be fooled with it
    assert!(!checks(&replayed));
    let outcome = chain.add(chain.call(1, probe, Amount::ZERO, verify(&valid)));
    assert!(outcome.receipt.gas_used > ML_DSA_44_GAS);
}

fn unhex(text: &str) -> Vec<u8> {
    let text: String = text.split_whitespace().collect();
    let bytes = (0..text.len()).step_by(2);
    bytes
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// Generators of the two groups of BN254, and the first one with a minus.
fn bn254_points() -> [Vec<u8>; 3] {
    let one = [word(1), word(2)].concat();
    let two = unhex(
        "198e9393920d483a7260bfb731fb5d25f1aa493335a9e71297e485b7aef312c2
         1800deef121f1e76426a00665e5c4479674322d4f75edadd46debd5cd992f6ed
         090689d0585ff075ec9e99ad690c3395bc4b313370b38ef355acdadcd122975b
         12c85ea5db8c6deb4aab71808dcb408fe3d1e7690c43d37b4ce6cc0166fa7daa",
    );
    let y = unhex("30644e72e131a029b85045b68181585d97816a916871ca8d3c208c16d87cfd45");
    [one, two, [word(1).to_vec(), y].concat()]
}

/// A signature of Ethereum, and the address that made it.
fn ethereum_signature() -> (Vec<u8>, Address) {
    let input = unhex(
        "456e9aea5e197a1f1af7a3e85a3212fa4049a3ba34c2289b4c860fc0b0c64ef3
         000000000000000000000000000000000000000000000000000000000000001c
         9242685bf161793cc25603c231bc2f568eb630ea16aa137d2664ac8038825608
         4f8ae3bd7535248d0bd448298cc2e2071e56992d0774dc340c368ae950852ada",
    );
    let signer = unhex("7156526fbd7a3c72969b54f64e42c10fbb768c8a");
    (input, Address::from_bytes(signer.try_into().unwrap()))
}

fn built_in(number: u16) -> Address {
    let mut bytes = [0; 20];
    bytes[18..].copy_from_slice(&number.to_be_bytes());
    Address::from_bytes(bytes)
}

#[test]
fn built_in_functions_answer_like_on_ethereum_for_another_price() {
    let chain = Chain::new(true);
    let ask = |number, input: &[u8]| {
        let call = chain.simulation(built_in(number), input.to_vec());
        let outcome = call.run(&chain.spec, &chain.tip, &chain.store, ACTIVE);
        let outcome = outcome.unwrap();
        assert!(outcome.receipt.success, "{number:#x}");
        (outcome.output, outcome.receipt.gas_used - 21_000)
    };
    let (signature, signer) = ethereum_signature();
    let signer = address_word(signer).to_vec();
    assert_eq!(ask(0x01, &signature), (signer, 60_000));
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(ask(0x02, &[]), (unhex(empty), 60));
    let empty = "0000000000000000000000009c1185a5c5e9fc54612808977ee8f548b2258d31";
    assert_eq!(ask(0x03, &[]), (unhex(empty), 600));
    assert_eq!(ask(0x04, b"kisi"), (b"kisi".to_vec(), 18));
    let power = [&[word(1), word(1), word(1)].concat()[..], &[3, 5, 7]].concat();
    assert_eq!(ask(0x05, &power), (vec![5], 500));

    let [one, two, minus] = bn254_points();
    let double = unhex(
        "030644e72e131a029b85045b68181585d97816a916871ca8d3c208c16d87cfd3
         15ed738c0e0a7c92e7845f96b2ae9c0a68a6a449e3538fc7ff3ebf7a5a18a2c4",
    );
    let twice = [&one[..], &one].concat();
    assert_eq!(ask(0x06, &twice), (double.clone(), 1_000));
    let twice = [&one[..], &word(2)].concat();
    assert_eq!(ask(0x07, &twice), (double, 30_000));
    let equal = [&one[..], &two, &minus, &two].concat();
    assert_eq!(ask(0x08, &equal), (word(1).to_vec(), 480_000));
    let different = [&one[..], &two, &one, &two].concat();
    assert_eq!(ask(0x08, &different), (word(0).to_vec(), 480_000));
    // Slow and not safe from quantum computers. Nobody lives there
    for missing in (0x0a..=0x12).chain([0x100]) {
        assert_eq!(ask(missing, &signature), (vec![], 0), "{missing:#x}");
    }
}

/// Has to be repeated after every update of `revm` or of a crate that computes
/// with curves. See `core/src/evm/built_in.rs`.
#[test]
#[ignore = "measures time, so it needs a release build and a quiet computer"]
#[cfg(not(target_arch = "wasm32"))]
fn no_block_takes_long() {
    let chain = Chain::new(true);
    let [one, two, _] = bn254_points();
    let power = |base: usize, exponent: usize, modulus: usize| {
        let lengths = [base, exponent, modulus].map(|len| word(len as u128));
        let numbers = [vec![0xfd; base], vec![0xff; exponent], vec![0xfb; modulus]];
        [lengths.concat(), numbers.concat()].concat()
    };
    let rounds = [&1_000_000u32.to_be_bytes()[..], &[7; 208], &[1]].concat();
    let message = [7; 32];
    let key = MlDsa44::secret_key_from_seed(&[5; 32]);
    let signature = MlDsa44::sign(&key, Domain::Contract, &message, &[0; 32]);
    let ml_dsa = [&message[..], &signature, &MlDsa44::public_key_bytes(&key)].concat();
    let pair = [&one[..], &two].concat();
    for (name, number, input) in [
        ("ecrecover", 1, ethereum_signature().0),
        ("SHA-256", 2, vec![7; 10_000]),
        ("RIPEMD-160", 3, vec![7; 10_000]),
        ("copy", 4, vec![7; 10_000]),
        ("power, 32 bytes", 5, power(32, 32, 32)),
        ("power, 256 bytes", 5, power(256, 32, 256)),
        ("power, 1024 bytes", 5, power(1_024, 1, 1_024)),
        ("BN254 add", 6, one.repeat(2)),
        ("BN254 multiply", 7, [&one[..], &[0x5a; 32]].concat()),
        ("BN254 pairing", 8, pair.clone()),
        ("BN254 pairing of 8", 8, pair.repeat(8)),
        ("BLAKE2", 9, rounds),
        ("ML-DSA-44", 0x4b01, ml_dsa),
    ] {
        let call = chain.simulation(built_in(number), input);
        let started = std::time::Instant::now();
        let (mut fastest, mut gas) = (f64::MAX, 0);
        while started.elapsed().as_millis() < 500 {
            let started = std::time::Instant::now();
            let outcome = call.run(&chain.spec, &chain.tip, &chain.store, ACTIVE);
            // Other programs can only make it slower
            fastest = fastest.min(started.elapsed().as_secs_f64());
            gas = outcome.unwrap().receipt.gas_used - 21_000;
        }
        // Cheap ones are measured together with the call around them
        let block = fastest * 1_000.0 * 30e6 / gas as f64;
        println!("{name:20} {gas:>9} gas   full block {block:>5.0} ms");
        if gas > 5_000 {
            assert!(block < 500.0, "{name}");
        }
    }
}

#[test]
fn contracts_see_the_block_they_are_in() {
    let (mut chain, probe) = Chain::with_probe();
    let parent = chain.tip.id();
    let output = chain.read(probe, call("surroundings()", &[]));
    let words: Vec<Hash> = output.chunks(32).map(|w| w.try_into().unwrap()).collect();
    let height = u128::from(chain.tip.height) + 1;
    let time = u128::from(START + 6 * (chain.tip.slot + 1));
    assert_eq!(words[0], word(u128::from(CHAIN_ID)));
    assert_eq!(words[1..3], [word(height), word(time)]);
    assert_eq!(words[3], address_word(proposer()));
    assert_eq!(words[6], word(30_000_000));
    // Only the last block has a known hash
    assert_eq!(words[7..10], [parent, [0; 32], parent]);
    let sender = address_word(account(1).address());
    assert_eq!(words[10..12], [sender, sender]);

    let remember = chain.call(1, probe, Amount::ZERO, call("remember()", &[]));
    assert!(chain.add(remember).receipt.success);
    let base_fee = chain.tip.base_fee.units();
    assert_eq!(chain.slot(probe, 100), base_fee + 500_000_000);
    assert_eq!(chain.slot(probe, 101), base_fee);
    assert_eq!(chain.slot(probe, 103), time);
}

#[test]
fn a_contract_that_lives_for_one_transaction_leaves_no_trace() {
    let (mut chain, probe) = Chain::with_probe();
    let sender = account(1).address();
    let before = chain.balance(sender);
    let flash = chain.call(1, probe, kisi("3"), call("flash()", &[]));
    let outcome = chain.add(flash);
    assert!(outcome.receipt.success);
    let price = Amount::from_units(chain.tip.base_fee.units() + 500_000_000);
    let fee = price.checked_mul(outcome.receipt.gas_used).unwrap();
    assert_eq!(chain.balance(sender), before.checked_sub(fee).unwrap());
    // The first contract that another one creates has nonce 1
    let mut rlp = vec![0xd6, 0x94];
    rlp.extend(probe.as_bytes());
    rlp.push(1);
    let child = Address::from_bytes(keccak(&rlp)[12..].try_into().unwrap());
    assert_eq!(chain.ledger().code(child).unwrap(), None);
    assert_eq!(chain.ledger().account(child).unwrap(), Default::default());

    // One that stays is there in the next block
    let spawn = chain.call(1, probe, Amount::ZERO, call("spawn(bytes32)", &[word(1)]));
    let outcome = chain.add(spawn);
    let child = Address::from_bytes(outcome.output[12..32].try_into().unwrap());
    assert!(chain.ledger().code(child).unwrap().is_some());
    let born = number(&chain.read(child, call("born()", &[])));
    assert_eq!(born, u128::from(chain.tip.height));
}

/// Plain transfers skip the EVM. That must not make any difference.
#[test]
fn transfers_do_not_notice_the_upgrade() {
    let [mut old, mut new] = [false, true].map(Chain::new);
    for chain in [&mut old, &mut new] {
        for (sender, value) in [(0, "1"), (1, "0"), (2, "999")] {
            let to = [POOL, account(3).address(), account(2).address()][sender];
            chain.add_in(
                chain.tip.slot.max(ACTIVE - 1) + 1,
                vec![chain.call(sender, to, kisi(value), vec![])],
            );
        }
    }
    assert_eq!(old.tip.state_root, new.tip.state_root);
    assert_eq!(old.tip.gas_used, new.tip.gas_used);
    assert_ne!(old.tip.results_root, new.tip.results_root);
}

#[test]
fn limits_are_checked_before_a_contract_runs() {
    let (chain, probe) = Chain::with_probe();
    let nonce = chain.nonce(1);
    let call_with = |gas_limit| {
        let action = Action::Call {
            to: probe,
            value: Amount::ZERO,
            input: call("remember()", &[]),
        };
        chain.sign(1, nonce, gas_limit, action)
    };
    let too_high = InvalidTransaction::GasLimitTooHigh;
    assert_eq!(chain.reject(call_with(MAX_CALL_GAS + 1)), too_high);
    let required = intrinsic_gas(&Rules::default(), call_with(0).encode().len());
    assert_eq!(
        chain.reject(call_with(required - 1)),
        InvalidTransaction::GasLimitTooLow { required }
    );
    // Creating a contract has a price of its own
    let create = Action::Create {
        value: Amount::ZERO,
        init_code: vec![0; 33],
    };
    let create = chain.sign(1, nonce, 1, create);
    let required = intrinsic_gas(&Rules::default(), create.encode().len()) + 32_000 + 2 * 2;
    assert_eq!(
        chain.reject(create),
        InvalidTransaction::GasLimitTooLow { required }
    );
    let large = chain.sign(
        1,
        nonce,
        MAX_CALL_GAS,
        Action::Create {
            value: Amount::ZERO,
            init_code: vec![0; 49_153],
        },
    );
    assert_eq!(chain.reject(large), InvalidTransaction::CodeTooLarge);

    // A block holds two calls that may use up to 15 million gas, not three
    let slot = chain.tip.slot + 1;
    let calls = (0..3).map(|i| {
        let action = Action::Call {
            to: probe,
            value: Amount::ZERO,
            input: call("remember()", &[]),
        };
        chain.sign(i, chain.nonce(i), 14_000_000, action)
    });
    let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, calls).unwrap();
    assert_eq!(new.rejected, []);
    // They use much less in the end, which leaves room for the third
    assert_eq!(new.block.transactions.len(), 3);
    let calls = (0..3).map(|i| {
        let action = Action::Call {
            to: probe,
            value: Amount::ZERO,
            input: call("burn(uint256)", &[word(u128::MAX)]),
        };
        chain.sign(i, chain.nonce(i), 14_000_000, action)
    });
    let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, calls).unwrap();
    assert_eq!(new.block.transactions.len(), 2);
    assert_eq!(new.block.header.gas_used, 28_000_000);

    // What a sender adds after one that does not fit has to wait for it. It is not
    // wrong, so nobody may drop it
    let burn = |sender: usize, nonce| {
        let action = Action::Call {
            to: probe,
            value: Amount::ZERO,
            input: call("burn(uint256)", &[word(u128::MAX)]),
        };
        chain.sign(sender, nonce, 14_000_000, action)
    };
    let transfer = Action::Call {
        to: POOL,
        value: Amount::ONE_KISI,
        input: vec![],
    };
    let calls = [
        burn(1, 0),
        burn(2, 0),
        burn(3, 0),
        chain.sign(3, 1, 1_000_000, transfer),
    ];
    let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, calls).unwrap();
    assert_eq!(new.block.transactions.len(), 2);
    assert_eq!(new.rejected, []);
}

#[test]
fn an_estimate_is_just_enough() {
    let (mut chain, probe) = Chain::with_probe();
    let input = call("spawn(bytes32)", &[word(9)]);
    let tx = chain.call(1, probe, Amount::ZERO, input.clone());
    let simulation = Simulation {
        encoded_len: tx.encode().len(),
        ..chain.simulation(probe, input.clone())
    };
    let estimate =
        simulation.estimate_gas(&chain.spec, &chain.tip, &chain.store, chain.tip.slot + 1);
    let limit = estimate.unwrap().unwrap();
    let action = |input: &Vec<u8>| Action::Call {
        to: probe,
        value: Amount::ZERO,
        input: input.clone(),
    };
    let nonce = chain.nonce(1);
    // At most 1% too high
    let less = chain.sign(1, nonce, limit - limit / 100, action(&input));
    assert!(!chain.add(less).receipt.success);
    let enough = chain.sign(1, nonce + 1, limit, action(&input));
    assert!(chain.add(enough).receipt.success);

    let fail = chain.simulation(probe, call("fail(uint256)", &[word(1)]));
    let reason = fail.estimate_gas(&chain.spec, &chain.tip, &chain.store, chain.tip.slot + 1);
    let reason = reason.unwrap().unwrap_err();
    assert_eq!(reason.output[..4], keccak(b"TooLow(uint256,uint256)")[..4]);
}

/// Follows every balance in a model, across calls, failures and new contracts.
#[test]
fn contracts_neither_create_nor_destroy_money() {
    let (mut chain, probe) = Chain::with_probe();
    let everyone = |chain: &Chain| {
        let people = (0..4).map(|i| account(i).address());
        let all = people.chain([POOL, proposer(), probe, Address::from_bytes([0x77; 20])]);
        all.map(|address| chain.balance(address).units())
            .sum::<u128>()
    };
    assert_eq!(everyone(&chain), kisi("4000").units());
    for round in 0..20u8 {
        let random = sha3_256(&[&[round]]);
        let to = [address_word(Address::from_bytes([0x77; 20]))];
        let input = match random[0] % 6 {
            0 => call("deposit()", &[]),
            1 => call("pay(address)", &to),
            2 => call("flash()", &[]),
            3 => call("fail(uint256)", &[word(1)]),
            4 => call("burn(uint256)", &[word(u128::from(random[1]) * 100)]),
            _ => call("fill(uint256,uint256)", &[word(round.into()), word(30)]),
        };
        let value = [Amount::ZERO, Amount::ONE_KISI, kisi("0.3")][usize::from(random[2]) % 3];
        let sender = usize::from(random[3]) % 4;
        chain.add(chain.call(sender, probe, value, input));
        assert_eq!(everyone(&chain), kisi("4000").units(), "round {round}");
    }
    let fees = chain.balance(POOL).units() + chain.balance(proposer()).units();
    // Rounded down in every block
    let share = fees * 30 / 100;
    assert!(chain.balance(POOL).units().abs_diff(share) < 100);
}

/// A different root or id on any target would split the network.
#[test]
fn contract_history_is_identical_on_every_target() {
    let (mut chain, probe) = Chain::with_probe();
    let token = code(include_str!("../../contracts/build/Token.json"));
    // Token("Kopi", "KOPI", 1000)
    let text = |text: &str| {
        let mut word = [0; 32];
        word[..text.len()].copy_from_slice(text.as_bytes());
        word
    };
    let arguments = [
        word(96),
        word(160),
        word(1_000),
        word(4),
        text("Kopi"),
        word(4),
        text("KOPI"),
    ];
    let init_code = [token, arguments.concat()].concat();
    let slot = chain.tip.slot + 2;
    let block = vec![
        chain.create(1, init_code),
        chain.call(2, probe, Amount::ONE_KISI, call("deposit()", &[])),
        chain.call(3, POOL, kisi("1"), vec![]),
    ];
    let (_, outcomes) = chain.add_in(slot, block);
    let token = outcomes[0].created.unwrap();
    let send = call("transfer(address,uint256)", &[address_word(POOL), word(25)]);
    assert!(
        chain
            .add(chain.call(1, token, Amount::ZERO, send.clone()))
            .receipt
            .success
    );
    // Account 2 has no tokens
    assert!(
        !chain
            .add(chain.call(2, token, Amount::ZERO, send))
            .receipt
            .success
    );
    let balance = call("balanceOf(address)", &[address_word(POOL)]);
    assert_eq!(number(&chain.read(token, balance)), 25);
    chain.add(chain.call(3, probe, kisi("2"), call("flash()", &[])));
    let fill = call("fill(uint256,uint256)", &[word(0), word(50)]);
    chain.add(chain.call(3, probe, Amount::ZERO, fill));

    let hex = |hash: Hash| hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let tip = &chain.tip;
    assert_eq!(
        [hex(tip.state_root), hex(tip.results_root), hex(tip.id())],
        [
            "0da72ab6ff3c2f237f8310523e7a9a79ec4ec714eab70878ad0cee1f781e8348",
            "0551dc61c52daaf4b63c8428f28c2de615fa3739aefe81c659f0b97805a810e6",
            "c459eedf019fd8315f1547700ffde79f832a67ac5a460345815fc1621b0f0653"
        ]
    );
}

/// The same calls on this ledger and on `revm` with its own database must do the
/// same. Only the gas for the transaction itself may differ.
#[test]
fn agrees_with_plain_revm_on_random_calls() {
    use revm::{
        Context, DatabaseCommit, ExecuteEvm, MainBuilder, MainContext,
        context::TxEnv,
        database::{CacheDB, EmptyDB},
        primitives::{TxKind, U256, hardfork::SpecId},
        state::AccountInfo,
    };
    let evm_address = |address: Address| revm::primitives::Address::from(*address.as_bytes());
    let mut chain = Chain::new(true);
    let mut database = CacheDB::new(EmptyDB::new());
    for i in 0..4 {
        let info = AccountInfo::from_balance(U256::from(kisi("1000").units()));
        database.insert_account_info(evm_address(account(i).address()), info);
    }
    let mut probe = Address::from_bytes([0; 20]);
    let mut compared = 0;
    for round in 0..60u8 {
        let random = sha3_256(&[&[round, 1]]);
        let sender = usize::from(random[3]) % 4;
        let key = word(u128::from(random[4] % 8));
        let (create, input) = match (round, random[0] % 7) {
            (0, _) => (true, probe_code()),
            (_, 0) => (false, call("deposit()", &[])),
            (_, 1) => (
                false,
                call("store(uint256,uint256)", &[key, word(round.into())]),
            ),
            (_, 2) => (false, call("flash()", &[])),
            (_, 3) => (false, call("fail(uint256)", &[key])),
            (_, 4) => (false, call("clear(uint256,uint256)", &[key, word(3)])),
            (_, 5) => (false, call("spawn(bytes32)", &[key])),
            _ => (false, call("fill(uint256,uint256)", &[key, word(4)])),
        };
        let value = if random[2].is_multiple_of(2) {
            Amount::ONE_KISI
        } else {
            Amount::ZERO
        };
        let value = if create { Amount::ZERO } else { value };
        let nonce = chain.nonce(sender);
        let tx = if create {
            chain.create(sender, input.clone())
        } else {
            chain.call(sender, probe, value, input.clone())
        };
        let len = tx.encode().len();
        let slot = chain.tip.slot.max(ACTIVE - 1) + 1;
        let base_fee = next_base_fee(&chain.spec, &chain.tip, slot);
        let ours = chain.add_in(slot, vec![tx]).1.remove(0);

        let mut plain = Context::mainnet()
            .with_db(&mut database)
            .modify_cfg_chained(|cfg| {
                cfg.set_spec_and_mainnet_gas_params(SpecId::OSAKA);
                cfg.chain_id = CHAIN_ID;
            })
            .modify_block_chained(|block| {
                block.number = U256::from(chain.tip.height);
                block.timestamp = U256::from(START + slot * 6);
                block.gas_limit = 30_000_000;
                block.basefee = base_fee.units() as u64;
            })
            .build_mainnet();
        let theirs = plain.transact(TxEnv {
            caller: evm_address(account(sender).address()),
            kind: if create {
                TxKind::Create
            } else {
                TxKind::Call(evm_address(probe))
            },
            value: U256::from(value.units()),
            data: input.clone().into(),
            gas_limit: 10_000_000,
            gas_price: base_fee.units() + 500_000_000,
            nonce,
            chain_id: Some(CHAIN_ID),
            ..Default::default()
        });
        let theirs = theirs.unwrap();
        database.commit(theirs.state);
        let theirs = theirs.result;
        assert_eq!(ours.receipt.success, theirs.is_success(), "round {round}");
        assert_eq!(ours.receipt.logs.len(), theirs.logs().len());
        if create {
            probe = ours.created.unwrap();
            assert_eq!(theirs.created_address(), Some(evm_address(probe)));
        } else {
            assert_eq!(ours.output, theirs.output().unwrap().to_vec());
            // 21,000 plus 4 or 16 per byte of input there, 300 per byte of the whole
            // transaction here. The rest is the same, except where gas is refunded
            // or where the minimum price of EIP-7623 applies there. An address that
            // is already taken burns a share of all gas that is left
            let zeros = input.iter().filter(|byte| **byte == 0).count() as u64;
            let others = input.len() as u64 - zeros;
            let minimum = 21_000 + 10 * zeros + 40 * others;
            let refunds = [1, 4, 6].contains(&(random[0] % 7));
            let burned = theirs.tx_gas_used() > 1_000_000;
            if !refunds && !burned && theirs.tx_gas_used() > minimum {
                let difference = 300 * len as u64 - 4 * zeros - 16 * others;
                let expected = theirs.tx_gas_used() + difference;
                assert_eq!(ours.receipt.gas_used, expected, "round {round}");
                compared += 1;
            }
        }
        for slot in 0..12 {
            let index = keccak(&[word(slot), word(1)].concat());
            let ours = chain.ledger().storage(probe, index).unwrap();
            let theirs = database.cache.accounts[&evm_address(probe)]
                .storage
                .get(&U256::from_be_bytes(index));
            let theirs = theirs.copied().unwrap_or_default().to_be_bytes::<32>();
            assert_eq!(ours, theirs, "round {round}, slot {slot}");
        }
        let theirs = database.cache.accounts[&evm_address(probe)].info.balance;
        assert_eq!(U256::from(chain.balance(probe).units()), theirs);
    }
    assert!(compared > 10, "{compared}");
}
