//! Tokens, collections, shared wallets and proofs (`contracts/src/kit`), with real blocks
//! and real signatures. Every refusal is compared byte for byte.

// `abi!` makes a list everywhere, also where an array would do
#![allow(clippy::useless_vec)]

use std::sync::OnceLock;

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, Rules, TransactionBody, Upgrade,
    block::Header,
    crypto::{Domain, Hash, SecretKey},
    evm::{Log, Outcome, keccak},
    ledger::{Ledger, Simulation, build_block, genesis_block, verify_block},
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_474;
const USERS: u32 = 5;
/// Has never sent a transaction, so the chain does not know its key.
const STRANGER: u32 = 9;
const NOBODY: Address = Address::from_bytes([0; 20]);

fn account(index: u32) -> &'static Account {
    static ACCOUNTS: OnceLock<Vec<Account>> = OnceLock::new();
    let all = ACCOUNTS.get_or_init(|| {
        let phrase = SeedPhrase::from_entropy(&[0; 32]);
        (0..10).map(|i| Account::new(&phrase, i, 0)).collect()
    });
    &all[index as usize]
}

fn secret(index: u32) -> SecretKey {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, 0).into_key()
}

fn user(index: u32) -> Address {
    account(index).address()
}

/// Values as contracts take them.
#[derive(Clone)]
enum Abi {
    Word(Hash),
    Bytes(Vec<u8>),
    List(Vec<Abi>),
    Tuple(Vec<Abi>),
}
use Abi::{List, Tuple};

impl From<u128> for Abi {
    fn from(number: u128) -> Self {
        Self::Word(word(number))
    }
}
impl From<Address> for Abi {
    fn from(address: Address) -> Self {
        Self::Word(address_word(address))
    }
}
impl From<Hash> for Abi {
    fn from(hash: Hash) -> Self {
        Self::Word(hash)
    }
}
impl From<&str> for Abi {
    fn from(text: &str) -> Self {
        Self::Bytes(text.into())
    }
}
impl From<Vec<u8>> for Abi {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes)
    }
}

impl Abi {
    fn is_dynamic(&self) -> bool {
        match self {
            Self::Word(_) => false,
            Self::Bytes(_) | Self::List(_) => true,
            Self::Tuple(parts) => parts.iter().any(Self::is_dynamic),
        }
    }

    fn encode(&self) -> Vec<u8> {
        match self {
            Self::Word(word) => word.to_vec(),
            Self::Bytes(bytes) => {
                let mut all = word(bytes.len() as u128).to_vec();
                all.extend(bytes);
                all.resize(all.len().next_multiple_of(32), 0);
                all
            }
            Self::List(items) => [&word(items.len() as u128)[..], &encode(items)].concat(),
            Self::Tuple(parts) => encode(parts),
        }
    }
}

fn encode(values: &[Abi]) -> Vec<u8> {
    let parts: Vec<_> = values
        .iter()
        .map(|v| (v.is_dynamic(), v.encode()))
        .collect();
    let size = |(dynamic, part): &(bool, Vec<u8>)| if *dynamic { 32 } else { part.len() };
    let mut end: usize = parts.iter().map(size).sum();
    let (mut head, mut tail) = (Vec::new(), Vec::new());
    for (dynamic, part) in parts {
        if dynamic {
            head.extend(word(end as u128));
            end += part.len();
            tail.extend(part);
        } else {
            head.extend(part);
        }
    }
    [head, tail].concat()
}

/// A list of values of different types.
macro_rules! abi {
    ($($value:expr),* $(,)?) => { vec![$(Abi::from($value)),*] };
}
impl From<Vec<Abi>> for Abi {
    fn from(parts: Vec<Abi>) -> Self {
        Tuple(parts)
    }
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

fn last_address(word: &[u8]) -> Address {
    Address::from_bytes(word[word.len() - 20..].try_into().unwrap())
}

/// Also the form of errors.
fn call(signature: &str, values: &[Abi]) -> Vec<u8> {
    [&keccak(signature.as_bytes())[..4], &encode(values)].concat()
}

fn text(answer: &[u8]) -> String {
    let len = usize::from(answer[62]) * 256 + usize::from(answer[63]);
    String::from_utf8(answer[64..64 + len].to_vec()).unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    let digits = text.trim_start_matches("0x");
    let bytes = (0..digits.len()).step_by(2);
    bytes
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap())
        .collect()
}

/// `contracts/mutate.ts` puts broken contracts into the folder `KIT`, to see whether these
/// tests notice.
fn artifact(name: &str, built: &str) -> Vec<u8> {
    let other = std::env::var("KIT").map(|dir| format!("{dir}/{name}.json"));
    let json = other.map_or(built.to_owned(), |path| {
        std::fs::read_to_string(path).unwrap()
    });
    let artifact: serde_json::Value = serde_json::from_str(&json).unwrap();
    unhex(artifact["bytecode"].as_str().unwrap())
}

macro_rules! code_of {
    ($name:literal) => {
        artifact(
            $name,
            include_str!(concat!("../../contracts/build/", $name, ".json")),
        )
    };
}

/// Makes a contract with exactly this code.
fn deployed(code: &[u8]) -> Vec<u8> {
    let len = (code.len() as u16).to_be_bytes();
    let mut init = vec![0x61, len[0], len[1], 0x80, 0x60, 10, 0x5f, 0x39, 0x5f, 0xf3];
    init.extend(code);
    init
}

/// Answers every call with these bytes, or refuses with them.
fn says(answer: &[u8], refuses: bool) -> Vec<u8> {
    let end = if refuses { 0xfd } else { 0xf3 };
    let mut code = vec![
        0x60,
        answer.len() as u8,
        0x80,
        0x60,
        10,
        0x5f,
        0x39,
        0x5f,
        end,
        0,
    ];
    code.extend(answer);
    deployed(&code)
}

/// `isValidSignature` and `onERC721Received` answer with their own selector.
fn yes(selector: &str) -> Hash {
    let mut word = [0; 32];
    word[..4].copy_from_slice(&unhex(selector));
    word
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    /// Of the next block.
    slot: u64,
}

impl Chain {
    fn new() -> Self {
        let validator = Account::new(&SeedPhrase::from_entropy(&[1; 32]), 0, 0);
        let kisi = Amount::from_units(1_000_000 * Amount::ONE_KISI.units());
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: 1_800_000_000,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![validator.public_key()],
            balances: (0..USERS).map(|i| (user(i), kisi)).collect(),
            nonces: vec![],
        };
        let upgrade = Upgrade {
            slot: 1,
            contracts: true,
            extended: true,
            ..Upgrade::default()
        };
        let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let slot = 1;
        let mut chain = Self {
            spec,
            store,
            tip,
            slot,
        };
        // The chain learns the key of an account from its first transaction
        for index in 0..USERS {
            chain.pay(index, NOBODY, 0);
        }
        chain
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn balance(&self, address: Address) -> u128 {
        self.ledger().account(address).unwrap().balance.units()
    }

    /// Of the next block.
    fn now(&self) -> u128 {
        u128::from(self.spec.genesis().slot_time(self.slot))
    }

    /// Until the next block has this time or a later one.
    fn wait(&mut self, until: u128) {
        while self.now() < until {
            self.slot += 1;
        }
    }

    fn add(&mut self, sender: u32, action: Action) -> Outcome {
        let nonce = self.ledger().account(user(sender)).unwrap().nonce;
        let body = TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: user(sender),
            gas_limit: 30_000_000,
            max_fee_per_gas: Amount::from_units(1_000_000_000_000),
            max_tip_per_gas: Amount::ZERO,
            action,
        };
        let tx = account(sender).sign(body, nonce == 0, &[0; 32]);
        let slot = self.slot;
        self.slot += 1;
        let new = build_block(&self.spec, &self.tip, &self.store, slot, vec![tx]).unwrap();
        assert!(new.rejected.is_empty(), "{:?}", new.rejected);
        let mut result = verify_block(&self.spec, &self.tip, &self.store, &new.block).unwrap();
        self.store.write(result.update);
        self.tip = new.block.header;
        result.outcomes.pop().unwrap()
    }

    fn create(&mut self, init_code: Vec<u8>) -> Address {
        let value = Amount::ZERO;
        let outcome = self.add(0, Action::Create { value, init_code });
        assert!(outcome.receipt.success, "{:02x?}", outcome.output);
        outcome.created.unwrap()
    }

    fn pay(&mut self, sender: u32, to: Address, units: u128) {
        let (value, input) = (Amount::from_units(units), Vec::new());
        assert!(
            self.add(sender, Action::Call { to, value, input })
                .receipt
                .success
        );
    }

    /// A transaction that has to work.
    fn run(&mut self, sender: u32, to: Address, signature: &str, values: &[Abi]) -> Outcome {
        let (value, input) = (Amount::ZERO, call(signature, values));
        let outcome = self.add(sender, Action::Call { to, value, input });
        let output = &outcome.output;
        assert!(outcome.receipt.success, "{signature}: {output:02x?}");
        outcome
    }

    fn try_as(&self, sender: Address, to: Address, input: Vec<u8>) -> Outcome {
        self.try_with(16_000_000, sender, to, input)
    }

    fn try_with(&self, gas_limit: u64, sender: Address, to: Address, input: Vec<u8>) -> Outcome {
        let call = Simulation {
            sender,
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: Vec::new(),
            gas_limit,
            encoded_len: 0,
        };
        call.run(&self.spec, &self.tip, &self.store, self.slot)
            .unwrap()
    }

    /// Something that only reads.
    fn read(&self, to: Address, signature: &str, values: &[Abi]) -> Vec<u8> {
        let outcome = self.try_as(user(0), to, call(signature, values));
        let output = &outcome.output;
        assert!(outcome.receipt.success, "{signature}: {output:02x?}");
        outcome.output
    }

    fn number(&self, to: Address, signature: &str, values: &[Abi]) -> u128 {
        let answer = self.read(to, signature, values);
        assert_eq!(answer.len(), 32);
        u128::from_be_bytes(answer[16..].try_into().unwrap())
    }

    /// Something that has to be refused with exactly this error.
    fn refuses(
        &self,
        sender: Address,
        to: Address,
        (signature, values): (&str, &[Abi]),
        (error, details): (&str, &[Abi]),
    ) {
        let outcome = self.try_as(sender, to, call(signature, values));
        assert!(!outcome.receipt.success, "{signature} has to fail");
        let output = outcome.output;
        assert_eq!(output, call(error, details), "{signature}: {error}");
    }

    /// What a wallet signs for a contract (EIP-712).
    fn sign(&self, signer: u32, (name, contract): (&str, Address), structure: Hash) -> Vec<u8> {
        let domain = domain(name, contract);
        let digest = keccak(&[&[0x19, 1][..], &domain, &structure].concat());
        let key = secret(signer);
        let signature = key.sign(Domain::Contract, &digest, &[0; 32]);
        borsh::to_vec(&signature).unwrap()[1..].to_vec()
    }
}

fn domain(name: &str, contract: Address) -> Hash {
    let form =
        b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)";
    keccak(&encode(&abi![
        keccak(form),
        keccak(name.as_bytes()),
        keccak(b"1"),
        u128::from(CHAIN_ID),
        contract,
    ]))
}

fn event(log: &Log, signature: &str, topics: &[Abi], data: &[Abi]) {
    let mut expected = vec![keccak(signature.as_bytes())];
    expected.extend(topics.iter().map(|t| <Hash>::try_from(t.encode()).unwrap()));
    assert_eq!(log.topics, expected, "{signature}");
    assert_eq!(log.data, encode(data), "{signature}");
}

/// An error without details.
const fn plain(error: &str) -> (&str, &[Abi]) {
    (error, &[])
}

/// The largest number of all.
const ALL: Hash = [0xff; 32];

mod factory {
    use super::*;

    pub const TOKEN: &str = "createToken((string,string,uint8,uint256,uint256,address),bytes32)";
    pub const COLLECTION: &str = "createCollection((string,string,string,uint256,address),bytes32)";

    pub struct Factory {
        pub address: Address,
        pub token_code: Address,
        pub collection_code: Address,
    }

    pub fn new(chain: &mut Chain) -> Factory {
        let token_code = chain.create(code_of!("KisiToken"));
        let collection_code = chain.create(code_of!("KisiCollection"));
        let originals = encode(&abi![token_code, collection_code]);
        let address = chain.create([code_of!("KisiFactory"), originals].concat());
        Factory {
            address,
            token_code,
            collection_code,
        }
    }

    /// Name, symbol, decimals, supply, cap and owner.
    pub fn token(chain: &mut Chain, factory: &Factory, config: Vec<Abi>, salt: u128) -> Address {
        let values = abi![config, salt];
        let outcome = chain.run(0, factory.address, TOKEN, &values);
        last_address(&outcome.output)
    }

    pub fn collection(chain: &mut Chain, factory: &Factory, config: Vec<Abi>) -> Address {
        let values = abi![config, 0];
        last_address(&chain.run(0, factory.address, COLLECTION, &values).output)
    }
}

/// 1,000 KOPI of user 0. User 1 can make up to 1,500.
fn kopi(chain: &mut Chain) -> Address {
    let factory = factory::new(chain);
    let config = abi!["Kopi Susu", "KOPI", 2, 1_000, 1_500, user(1)];
    factory::token(chain, &factory, config, 0)
}

fn balance(chain: &Chain, token: Address, owner: Address) -> u128 {
    chain.number(token, "balanceOf(address)", &abi![owner])
}

fn allowance(chain: &Chain, token: Address, owner: Address, spender: Address) -> u128 {
    let values = abi![owner, spender];
    chain.number(token, "allowance(address,address)", &values)
}

#[test]
fn the_factory_makes_tokens_at_addresses_known_before() {
    let mut chain = Chain::new();
    let factory = factory::new(&mut chain);
    let at = factory.address;
    assert_eq!(
        chain.read(at, "tokenCode()", &[]),
        address_word(factory.token_code)
    );
    let original = address_word(factory.collection_code);
    assert_eq!(chain.read(at, "collectionCode()", &[]), original);

    let predicted = |chain: &Chain, kind, creator: u32, salt: u128| {
        let signature = format!("{kind}(address,bytes32)");
        last_address(&chain.read(at, &signature, &abi![user(creator), salt]))
    };
    let config = abi!["Kopi Susu", "KOPI", 2, 1_000, 1_500, user(1)];
    let expected = predicted(&chain, "tokenAddress", 0, 7);
    let made = chain.run(0, at, factory::TOKEN, &abi![config.clone(), 7]);
    assert_eq!(last_address(&made.output), expected);
    // What KisiScan looks for
    let [created, owned, minted] = &made.receipt.logs[..] else {
        panic!("{:?}", made.receipt.logs);
    };
    assert_eq!(created.address, at);
    let signature = "TokenCreated(address,address,string,string)";
    let names = abi!["Kopi Susu", "KOPI"];
    event(created, signature, &abi![expected, user(0)], &names);
    let signature = "OwnershipTransferred(address,address)";
    event(owned, signature, &abi![NOBODY, user(1)], &[]);
    let signature = "Transfer(address,address,uint256)";
    event(minted, signature, &abi![NOBODY, user(0)], &abi![1_000]);
    // 45 bytes that lead to the original
    let code = chain.ledger().code(expected).unwrap().unwrap();
    let clone = [
        &unhex("363d3d373d3d3d363d73")[..],
        factory.token_code.as_bytes(),
        &unhex("5af43d82803e903d91602b57fd5bf3"),
    ];
    assert_eq!(code, clone.concat());

    // Others could copy the code and hide something, so the factory has to say so
    let creator = |of| last_address(&chain.read(at, "creatorOf(address)", &abi![of]));
    assert_eq!([creator(expected), creator(at)], [user(0), NOBODY]);

    // The same number works once per creator, and for each kind
    let again = abi![config.clone(), 7];
    let exists = abi![expected];
    chain.refuses(
        user(0),
        at,
        (factory::TOKEN, &again),
        ("AlreadyExists(address)", &exists),
    );
    let other = last_address(&chain.run(1, at, factory::TOKEN, &again).output);
    assert_eq!(other, predicted(&chain, "tokenAddress", 1, 7));
    let config = abi!["Kelas 7", "K7", "ipfs://kelas/", 2, user(1)];
    let expected = predicted(&chain, "collectionAddress", 0, 7);
    let made = chain.run(0, at, factory::COLLECTION, &abi![config.clone(), 7]);
    assert_eq!(last_address(&made.output), expected);
    let signature = "CollectionCreated(address,address,string,string)";
    let names = abi!["Kelas 7", "K7"];
    event(
        &made.receipt.logs[0],
        signature,
        &abi![expected, user(0)],
        &names,
    );
    let creator = chain.read(at, "creatorOf(address)", &abi![expected]);
    assert_eq!(last_address(&creator), user(0));
    // Too little gas has another reason than an address that is taken
    let next = call(factory::COLLECTION, &abi![config.clone(), 8]);
    let too_little = (200..800).step_by(10).filter(|gas| {
        let outcome = chain.try_with(gas * 1_000, user(0), at, next.clone());
        assert_ne!(
            outcome.output.get(..4),
            Some(&keccak(b"AlreadyExists(address)")[..4])
        );
        outcome.output == call("NotCreated()", &[])
    });
    assert!(too_little.count() > 0);
    let (again, exists) = (abi![config, 7], abi![expected]);
    let call = (factory::COLLECTION, &again[..]);
    chain.refuses(user(0), at, call, ("AlreadyExists(address)", &exists));
}

#[test]
fn tokens_start_as_they_were_ordered() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    assert_eq!(text(&chain.read(token, "name()", &[])), "Kopi Susu");
    assert_eq!(text(&chain.read(token, "symbol()", &[])), "KOPI");
    assert_eq!(chain.number(token, "decimals()", &[]), 2);
    assert_eq!(chain.number(token, "totalSupply()", &[]), 1_000);
    assert_eq!(chain.number(token, "cap()", &[]), 1_500);
    assert_eq!(last_address(&chain.read(token, "owner()", &[])), user(1));
    assert_eq!(balance(&chain, token, user(0)), 1_000);

    let factory = factory::new(&mut chain);
    let initialize = "initialize((string,string,uint8,uint256,uint256,address),address)";
    let config = abi!["A", "B", 0, 1, 1, NOBODY];
    let values = abi![config.clone(), user(3)];
    // Nobody can begin again, and nobody can take the original
    for to in [token, factory.token_code] {
        let error = plain("InvalidInitialization()");
        chain.refuses(user(1), to, (initialize, &values), error);
    }
    let refuses = |chain: &Chain, config: Vec<Abi>, error| {
        let values = abi![config, 1];
        chain.refuses(user(0), factory.address, (factory::TOKEN, &values), error);
    };
    let long = |length| "x".repeat(length);
    for (name, symbol) in [("", "B"), ("A", ""), (&long(65), "B"), ("A", &long(17))] {
        let config = abi![name, symbol, 0, 1, 1, NOBODY];
        refuses(&chain, config, plain("BadName()"));
    }
    refuses(
        &chain,
        abi!["A", "B", 19, 1, 1, NOBODY],
        plain("BadDecimals()"),
    );
    let details = abi![6, 5];
    let error = ("ERC20ExceededCap(uint256,uint256)", &details[..]);
    refuses(&chain, abi!["A", "B", 18, 6, 5, user(0)], error);

    // The longest names, no owner, and nothing to begin with
    let config = abi![&*long(64), &*long(16), 18, 0, 5, NOBODY];
    let empty = factory::token(&mut chain, &factory, config, 2);
    assert_eq!(text(&chain.read(empty, "name()", &[])), long(64));
    assert_eq!(text(&chain.read(empty, "symbol()", &[])), long(16));
    assert_eq!(chain.number(empty, "cap()", &[]), 0);
    // Nothing says that anybody owns it, or that there are tokens
    let values = abi![abi!["A", "B", 18, 0, 5, NOBODY], 9];
    let made = chain.run(0, factory.address, factory::TOKEN, &values);
    assert_eq!(made.receipt.logs.len(), 1);
    // Without an owner, the cap does not count, and there can never be more
    let fixed = factory::token(&mut chain, &factory, abi!["A", "B", 18, 6, 5, NOBODY], 3);
    assert_eq!(chain.number(fixed, "totalSupply()", &[]), 6);
    assert_eq!(chain.number(fixed, "cap()", &[]), 6);
    let (mint, details) = (abi![user(0), 1], abi![user(0)]);
    let error = ("OwnableUnauthorizedAccount(address)", &details[..]);
    chain.refuses(user(0), fixed, ("mint(address,uint256)", &mint), error);
}

#[test]
fn tokens_move_like_any_other() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    let transfer = "transfer(address,uint256)";
    let moved = chain.run(0, token, transfer, &abi![user(2), 300]);
    assert_eq!(moved.output, word(1));
    let signature = "Transfer(address,address,uint256)";
    event(
        &moved.receipt.logs[0],
        signature,
        &abi![user(0), user(2)],
        &abi![300],
    );
    assert_eq!(balance(&chain, token, user(0)), 700);
    assert_eq!(balance(&chain, token, user(2)), 300);
    chain.run(0, token, transfer, &abi![user(0), 700]);
    assert_eq!(balance(&chain, token, user(0)), 700);

    let (too_much, details) = (abi![user(0), 301], abi![user(2), 300, 301]);
    let error = "ERC20InsufficientBalance(address,uint256,uint256)";
    chain.refuses(user(2), token, (transfer, &too_much), (error, &details));
    let invalid = "ERC20InvalidReceiver(address)";
    let (to_nobody, nobody) = (abi![NOBODY, 1], abi![NOBODY]);
    chain.refuses(user(0), token, (transfer, &to_nobody), (invalid, &nobody));

    // Somebody else, as far as that is allowed
    let approve = "approve(address,uint256)";
    let take = "transferFrom(address,address,uint256)";
    let allowed = chain.run(0, token, approve, &abi![user(3), 100]);
    assert_eq!(allowed.output, word(1));
    let signature = "Approval(address,address,uint256)";
    event(
        &allowed.receipt.logs[0],
        signature,
        &abi![user(0), user(3)],
        &abi![100],
    );
    assert_eq!(
        chain
            .run(3, token, take, &abi![user(0), user(4), 60])
            .output,
        word(1)
    );
    assert_eq!(allowance(&chain, token, user(0), user(3)), 40);
    assert_eq!(balance(&chain, token, user(4)), 60);
    let (values, details) = (abi![user(0), user(4), 41], abi![user(3), 40, 41]);
    let error = (
        "ERC20InsufficientAllowance(address,uint256,uint256)",
        &details[..],
    );
    chain.refuses(user(3), token, (take, &values), error);
    chain.refuses(
        user(3),
        token,
        ("burnFrom(address,uint256)", &abi![user(0), 41]),
        error,
    );
    let nobody_gets = abi![user(0), NOBODY, 1];
    chain.refuses(user(3), token, (take, &nobody_gets), (invalid, &nobody));
    let spender = ("ERC20InvalidSpender(address)", &nobody[..]);
    chain.refuses(user(0), token, (approve, &to_nobody), spender);
    let invalid = ("ERC20InvalidApprover(address)", &nobody[..]);
    let from_nobody = abi![NOBODY, user(4), 0];
    chain.refuses(user(3), token, (take, &from_nobody), invalid);
    let burn = ("burnFrom(address,uint256)", &abi![NOBODY, 0][..]);
    chain.refuses(user(3), token, burn, invalid);
    // The largest number means forever
    chain.run(0, token, approve, &abi![user(3), ALL]);
    chain.run(3, token, take, &abi![user(0), user(4), 40]);
    let still = chain.read(token, "allowance(address,address)", &abi![user(0), user(3)]);
    assert_eq!(still, ALL);
}

#[test]
fn only_the_owner_makes_tokens_and_everybody_can_destroy_their_own() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    let mint = "mint(address,uint256)";
    let made = chain.run(1, token, mint, &abi![user(2), 500]);
    let signature = "Transfer(address,address,uint256)";
    event(
        &made.receipt.logs[0],
        signature,
        &abi![NOBODY, user(2)],
        &abi![500],
    );
    assert_eq!(balance(&chain, token, user(2)), 500);
    assert_eq!(chain.number(token, "totalSupply()", &[]), 1_500);
    let (one, details) = (abi![user(2), 1], abi![1_501, 1_500]);
    let error = ("ERC20ExceededCap(uint256,uint256)", &details[..]);
    chain.refuses(user(1), token, (mint, &one), error);
    let (to_nobody, nobody) = (abi![NOBODY, 0], abi![NOBODY]);
    let error = ("ERC20InvalidReceiver(address)", &nobody[..]);
    chain.refuses(user(1), token, (mint, &to_nobody), error);
    // A sum that does not fit into a number
    let (values, panic) = (abi![user(2), ALL], abi![0x11]);
    chain.refuses(user(1), token, (mint, &values), ("Panic(uint256)", &panic));

    let burnt = chain.run(2, token, "burn(uint256)", &abi![200]);
    event(
        &burnt.receipt.logs[0],
        signature,
        &abi![user(2), NOBODY],
        &abi![200],
    );
    chain.run(2, token, "approve(address,uint256)", &abi![user(3), 100]);
    chain.run(3, token, "burnFrom(address,uint256)", &abi![user(2), 100]);
    assert_eq!(allowance(&chain, token, user(2), user(3)), 0);
    assert_eq!(balance(&chain, token, user(2)), 200);
    assert_eq!(chain.number(token, "totalSupply()", &[]), 1_200);
    let (values, details) = (abi![201], abi![user(2), 200, 201]);
    let error = (
        "ERC20InsufficientBalance(address,uint256,uint256)",
        &details[..],
    );
    chain.refuses(user(2), token, ("burn(uint256)", &values), error);

    // Owners can hand over, or give up for good
    let hand_over = "transferOwnership(address)";
    let error = ("OwnableInvalidOwner(address)", &nobody[..]);
    chain.refuses(user(1), token, (hand_over, &nobody), error);
    let next = abi![user(4)];
    for sender in [0, 4] {
        let who = abi![user(sender)];
        let error = ("OwnableUnauthorizedAccount(address)", &who[..]);
        for call in [
            (hand_over, &next[..]),
            ("renounceOwnership()", &[]),
            (mint, &one),
        ] {
            chain.refuses(user(sender), token, call, error);
        }
    }
    let handed = chain.run(1, token, hand_over, &next);
    let signature = "OwnershipTransferred(address,address)";
    event(
        &handed.receipt.logs[0],
        signature,
        &abi![user(1), user(4)],
        &[],
    );
    chain.run(4, token, mint, &one);
    chain.run(4, token, "renounceOwnership()", &[]);
    assert_eq!(last_address(&chain.read(token, "owner()", &[])), NOBODY);
    assert_eq!(chain.number(token, "cap()", &[]), 1_201);
    let who = abi![user(4)];
    let error = ("OwnableUnauthorizedAccount(address)", &who[..]);
    chain.refuses(user(4), token, (mint, &one), error);
}

const PERMIT: &str = "permit(address,address,uint256,uint256,bytes)";

/// The structure that an owner signs to let somebody spend tokens.
fn token_permit(owner: Address, spender: Address, value: u128, nonce: u128, until: u128) -> Hash {
    let form =
        b"Permit(address owner,address spender,uint256 value,uint256 nonce,uint256 deadline)";
    keccak(&encode(&abi![
        keccak(form),
        owner,
        spender,
        value,
        nonce,
        until
    ]))
}

#[test]
fn a_signature_allows_to_spend_tokens_once() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    let own = ("Kopi Susu", token);
    let until = chain.now() + 60;
    let structure = token_permit(user(0), user(3), 90, 0, until);
    let signature = chain.sign(0, own, structure);
    let permit = abi![user(0), user(3), 90, until, signature.clone()];
    let invalid = plain("InvalidSignature()");

    // Every part of it counts
    let refuses = |chain: &Chain, values: Vec<Abi>, error| {
        chain.refuses(user(2), token, (PERMIT, &values), error);
    };
    let signed = || Abi::from(signature.clone());
    refuses(&chain, abi![user(1), user(3), 90, until, signed()], invalid);
    refuses(&chain, abi![user(0), user(2), 90, until, signed()], invalid);
    refuses(&chain, abi![user(0), user(3), 91, until, signed()], invalid);
    refuses(
        &chain,
        abi![user(0), user(3), 90, until + 1, signed()],
        invalid,
    );
    refuses(
        &chain,
        abi![user(0), user(3), 90, until, signature[1..].to_vec()],
        invalid,
    );
    refuses(
        &chain,
        abi![user(0), user(3), 90, until, [&signature[..], &[0]].concat()],
        invalid,
    );
    refuses(&chain, abi![user(0), user(3), 90, until, ""], invalid);
    for place in [0, 1_000, 2_419] {
        let mut damaged = signature.clone();
        damaged[place] ^= 1;
        refuses(&chain, abi![user(0), user(3), 90, until, damaged], invalid);
    }
    // For another contract, another name or another number
    for (own, nonce) in [(("Kopi Susu", user(1)), 0), (("Kopi", token), 0), (own, 1)] {
        let structure = token_permit(user(0), user(3), 90, nonce, until);
        let other = chain.sign(0, own, structure);
        refuses(&chain, abi![user(0), user(3), 90, until, other], invalid);
    }
    // The chain does not know this key
    let structure = token_permit(user(STRANGER), user(3), 90, 0, until);
    let stranger = chain.sign(STRANGER, own, structure);
    refuses(
        &chain,
        abi![user(STRANGER), user(3), 90, until, stranger],
        invalid,
    );
    let structure = token_permit(user(0), NOBODY, 90, 0, until);
    let for_nobody = chain.sign(0, own, structure);
    let nobody = abi![NOBODY];
    let error = ("ERC20InvalidSpender(address)", &nobody[..]);
    refuses(&chain, abi![user(0), NOBODY, 90, until, for_nobody], error);

    // User 2 sends it, and pays for the transaction
    let done = chain.run(2, token, PERMIT, &permit);
    let form = "Approval(address,address,uint256)";
    event(
        &done.receipt.logs[0],
        form,
        &abi![user(0), user(3)],
        &abi![90],
    );
    assert_eq!(allowance(&chain, token, user(0), user(3)), 90);
    assert_eq!(chain.number(token, "nonces(address)", &abi![user(0)]), 1);
    chain.run(
        3,
        token,
        "transferFrom(address,address,uint256)",
        &abi![user(0), user(3), 90],
    );
    assert_eq!(balance(&chain, token, user(3)), 90);
    refuses(&chain, permit, invalid);

    // It counts up to the last second, and not longer
    let until = chain.now() + 6;
    let structure = token_permit(user(0), user(3), 5, 1, until);
    let signature = chain.sign(0, own, structure);
    let values = abi![user(0), user(3), 5, until, signature];
    chain.wait(until);
    assert_eq!(chain.now(), until);
    let fine = chain.try_as(user(2), token, call(PERMIT, &values));
    assert!(fine.receipt.success);
    chain.wait(until + 1);
    let late = abi![until];
    refuses(&chain, values, ("ERC2612ExpiredSignature(uint256)", &late));
}

#[test]
fn contracts_sign_in_their_own_way() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    let until = chain.now() + 600;
    let mut short = yes("1626ba7e").to_vec();
    short.truncate(31);
    let mut other = yes("1626ba7e");
    other[31] = 1;
    for (answer, refuses, counts) in [
        (&yes("1626ba7e")[..], false, true),
        (&yes("1626ba7e"), true, false),
        (&yes("1626ba7f"), false, false),
        (&other, false, false),
        (&short, false, false),
        (&[], false, false),
    ] {
        let owner = chain.create(says(answer, refuses));
        let values = abi![owner, user(3), 5, until, "anything"];
        if counts {
            chain.run(2, token, PERMIT, &values);
            assert_eq!(allowance(&chain, token, owner, user(3)), 5);
        } else {
            let error = plain("InvalidSignature()");
            chain.refuses(user(2), token, (PERMIT, &values), error);
        }
    }
}

#[test]
fn tools_learn_what_has_to_be_signed() {
    let mut chain = Chain::new();
    let token = kopi(&mut chain);
    let separator = chain.read(token, "DOMAIN_SEPARATOR()", &[]);
    assert_eq!(separator, domain("Kopi Susu", token));
    let mut fields = [0; 32];
    fields[0] = 0x0f;
    let nothing = List(Vec::new());
    let id = u128::from(CHAIN_ID);
    let expected = abi![fields, "Kopi Susu", "1", id, token, 0, nothing];
    assert_eq!(chain.read(token, "eip712Domain()", &[]), encode(&expected));
}

const MINT: &str = "mint(address,string)";
const TAKE: &str = "transferFrom(address,address,uint256)";
const SAFE: &str = "safeTransferFrom(address,address,uint256)";
const SAFE_WITH: &str = "safeTransferFrom(address,address,uint256,bytes)";
const MISSING: &str = "ERC721NonexistentToken(uint256)";

/// User 1 can make three certificates. The first one belongs to user 0.
fn certificates(chain: &mut Chain) -> Address {
    let factory = factory::new(chain);
    let config = abi!["Ijazah", "IJZ", "ipfs://x/", 3, user(1)];
    let collection = factory::collection(chain, &factory, config);
    let made = chain.run(1, collection, MINT, &abi![user(0), "budi.json"]);
    assert_eq!(made.output, word(1));
    let signature = "Transfer(address,address,uint256)";
    event(
        &made.receipt.logs[0],
        signature,
        &abi![NOBODY, user(0), 1],
        &[],
    );
    collection
}

fn owner_of(chain: &Chain, collection: Address, id: u128) -> Address {
    last_address(&chain.read(collection, "ownerOf(uint256)", &abi![id]))
}

#[test]
fn collections_start_as_they_were_ordered() {
    let mut chain = Chain::new();
    let collection = certificates(&mut chain);
    assert_eq!(text(&chain.read(collection, "name()", &[])), "Ijazah");
    assert_eq!(text(&chain.read(collection, "symbol()", &[])), "IJZ");
    assert_eq!(text(&chain.read(collection, "baseUri()", &[])), "ipfs://x/");
    assert_eq!(chain.number(collection, "maxSupply()", &[]), 3);
    assert_eq!(chain.number(collection, "minted()", &[]), 1);
    assert_eq!(chain.number(collection, "totalSupply()", &[]), 1);
    assert_eq!(
        last_address(&chain.read(collection, "owner()", &[])),
        user(1)
    );
    let separator = chain.read(collection, "DOMAIN_SEPARATOR()", &[]);
    assert_eq!(separator, domain("Ijazah", collection));

    let xor = |signatures: &[&str]| {
        let selectors = signatures.iter().map(|s| keccak(s.as_bytes()));
        selectors.fold([0; 32], |mut all, hash| {
            (0..4).for_each(|i| all[i] ^= hash[i]);
            all
        })
    };
    let unique = [
        "balanceOf(address)",
        "ownerOf(uint256)",
        "approve(address,uint256)",
        "getApproved(uint256)",
        "setApprovalForAll(address,bool)",
        "isApprovedForAll(address,address)",
        TAKE,
        SAFE,
        SAFE_WITH,
    ];
    let permits = [
        "permit(address,uint256,uint256,bytes)",
        "nonces(uint256)",
        "DOMAIN_SEPARATOR()",
    ];
    for (id, supported) in [
        (xor(&["supportsInterface(bytes4)"]), 1),
        (xor(&unique), 1),
        (xor(&["name()", "symbol()", "tokenURI(uint256)"]), 1),
        (xor(&permits), 1),
        (yes("ffffffff"), 0),
    ] {
        let answer = chain.number(collection, "supportsInterface(bytes4)", &abi![id]);
        assert_eq!(answer, supported, "{id:02x?}");
    }

    let factory = factory::new(&mut chain);
    let initialize = "initialize((string,string,string,uint256,address))";
    let values = abi![abi!["A", "B", "", 1, user(3)]];
    for to in [collection, factory.collection_code] {
        let error = plain("InvalidInitialization()");
        chain.refuses(user(1), to, (initialize, &values), error);
    }
    let refuses = |config: Vec<Abi>, error| {
        let values = abi![config, 1];
        chain.refuses(
            user(0),
            factory.address,
            (factory::COLLECTION, &values),
            error,
        );
    };
    let long = |length| "x".repeat(length);
    for (name, symbol) in [("", "B"), ("A", ""), (&long(65), "B"), ("A", &long(17))] {
        refuses(abi![name, symbol, "", 1, user(0)], plain("BadName()"));
    }
    let nobody = abi![NOBODY];
    let error = ("OwnableInvalidOwner(address)", &nobody[..]);
    refuses(abi![&*long(64), &*long(16), "", 1, NOBODY], error);
}

#[test]
fn every_unique_token_has_a_number_and_a_link() {
    let mut chain = Chain::new();
    let collection = certificates(&mut chain);
    let link = |chain: &Chain, to, id: u128| text(&chain.read(to, "tokenURI(uint256)", &abi![id]));
    assert_eq!(link(&chain, collection, 1), "ipfs://x/budi.json");
    let many = "mintMany(address[],string[])";
    let to = || List(abi![user(2), user(3)]);
    let links = |links: &[&str]| List(links.iter().map(|link| Abi::from(*link)).collect());
    let (one, error) = (abi![to(), links(&["a"])], plain("LengthsDiffer()"));
    chain.refuses(user(1), collection, (many, &one), error);
    let (both, who) = (abi![to(), links(&["", "b"])], abi![user(0)]);
    let stranger = ("OwnableUnauthorizedAccount(address)", &who[..]);
    chain.refuses(user(0), collection, (many, &both), stranger);
    let (mint, nobody) = (abi![user(0), ""], abi![NOBODY]);
    chain.refuses(user(0), collection, (MINT, &mint), stranger);
    let error = ("ERC721InvalidReceiver(address)", &nobody[..]);
    chain.refuses(user(1), collection, (MINT, &abi![NOBODY, ""]), error);

    chain.run(1, collection, many, &both);
    assert_eq!(owner_of(&chain, collection, 2), user(2));
    assert_eq!(owner_of(&chain, collection, 3), user(3));
    assert_eq!(link(&chain, collection, 2), "ipfs://x/2");
    assert_eq!(link(&chain, collection, 3), "ipfs://x/b");
    let (most, panic) = (abi![3], "SoldOut(uint256)");
    chain.refuses(user(1), collection, (MINT, &mint), (panic, &most));
    for (id, reader) in [
        (0, "ownerOf(uint256)"),
        (4, "tokenURI(uint256)"),
        (4, "getApproved(uint256)"),
        (4, "nonces(uint256)"),
    ] {
        let id = abi![id];
        chain.refuses(user(0), collection, (reader, &id), (MISSING, &id));
    }
    let error = ("ERC721InvalidOwner(address)", &nobody[..]);
    chain.refuses(user(0), collection, ("balanceOf(address)", &nobody), error);

    // Without anything in front of the links
    let factory = factory::new(&mut chain);
    let config = abi!["A", "B", "", 20, user(1)];
    let plain_one = factory::collection(&mut chain, &factory, config);
    chain.run(1, plain_one, MINT, &abi![user(0), "https://x.test/1"]);
    let rest = List(vec![Abi::from(user(0)); 9]);
    chain.run(1, plain_one, many, &abi![rest, links(&[""; 9])]);
    assert_eq!(link(&chain, plain_one, 1), "https://x.test/1");
    assert_eq!(link(&chain, plain_one, 2), "");
    assert_eq!(balance(&chain, plain_one, user(0)), 10);
    let config = abi!["A", "B", "n/", 20, user(1)];
    let values = abi![config, 1];
    let made = chain.run(0, factory.address, factory::COLLECTION, &values);
    let numbered = last_address(&made.output);
    let twelve = List(vec![Abi::from(user(0)); 12]);
    chain.run(1, numbered, many, &abi![twelve, links(&[""; 12])]);
    assert_eq!(link(&chain, numbered, 10), "n/10");
    assert_eq!(link(&chain, numbered, 12), "n/12");
}

#[test]
fn unique_tokens_move_only_if_their_owner_wants_that() {
    let mut chain = Chain::new();
    let collection = certificates(&mut chain);
    let approve = "approve(address,uint256)";
    let all = "setApprovalForAll(address,bool)";
    let approved =
        |chain: &Chain| last_address(&chain.read(collection, "getApproved(uint256)", &abi![1]));
    let take = abi![user(0), user(3), 1];
    let burn = ("burn(uint256)", &abi![1][..]);
    let who = abi![user(2), 1];
    let error = ("ERC721InsufficientApproval(address,uint256)", &who[..]);
    for call in [(TAKE, &take[..]), (SAFE, &take), burn] {
        chain.refuses(user(2), collection, call, error);
    }
    let nobody = abi![NOBODY];
    let to_nobody = abi![user(0), NOBODY, 1];
    let error = ("ERC721InvalidReceiver(address)", &nobody[..]);
    chain.refuses(user(0), collection, (TAKE, &to_nobody), error);
    let (wrong, details) = (abi![user(2), user(3), 1], abi![user(2), 1, user(0)]);
    let error = (
        "ERC721IncorrectOwner(address,uint256,address)",
        &details[..],
    );
    chain.refuses(user(0), collection, (TAKE, &wrong), error);
    let (missing, id) = (abi![user(0), user(3), 2], abi![2]);
    chain.refuses(user(0), collection, (TAKE, &missing), (MISSING, &id));
    chain.refuses(user(0), collection, ("burn(uint256)", &id), (MISSING, &id));
    chain.refuses(
        user(0),
        collection,
        (approve, &abi![user(2), 2]),
        (MISSING, &id),
    );
    let who = abi![user(2)];
    let error = ("ERC721InvalidApprover(address)", &who[..]);
    chain.refuses(user(2), collection, (approve, &abi![user(2), 1]), error);

    // Somebody for one token, which ends with the transfer
    let allowed = chain.run(0, collection, approve, &abi![user(2), 1]);
    let signature = "Approval(address,address,uint256)";
    event(
        &allowed.receipt.logs[0],
        signature,
        &abi![user(0), user(2), 1],
        &[],
    );
    assert_eq!(approved(&chain), user(2));
    let moved = chain.run(2, collection, TAKE, &take);
    let signature = "Transfer(address,address,uint256)";
    event(
        &moved.receipt.logs[0],
        signature,
        &abi![user(0), user(3), 1],
        &[],
    );
    assert_eq!(owner_of(&chain, collection, 1), user(3));
    assert_eq!(approved(&chain), NOBODY);
    assert_eq!(balance(&chain, collection, user(0)), 0);
    assert_eq!(balance(&chain, collection, user(3)), 1);
    assert_eq!(chain.number(collection, "nonces(uint256)", &abi![1]), 2);

    // Somebody for all tokens
    let values = abi![NOBODY, 1];
    let error = ("ERC721InvalidOperator(address)", &nobody[..]);
    chain.refuses(user(3), collection, (all, &values), error);
    let allowed = chain.run(3, collection, all, &abi![user(4), 1]);
    let signature = "ApprovalForAll(address,address,bool)";
    event(
        &allowed.receipt.logs[0],
        signature,
        &abi![user(3), user(4)],
        &abi![1],
    );
    let asked = abi![user(3), user(4)];
    assert_eq!(
        chain.number(collection, "isApprovedForAll(address,address)", &asked),
        1
    );
    chain.run(4, collection, approve, &abi![user(2), 1]);
    chain.run(4, collection, SAFE, &abi![user(3), user(0), 1]);
    assert_eq!(owner_of(&chain, collection, 1), user(0));
    chain.run(3, collection, all, &abi![user(4), 0]);
    assert_eq!(
        chain.number(collection, "isApprovedForAll(address,address)", &asked),
        0
    );

    // Destroyed for good: the number and the place are not used again
    let burnt = chain.run(0, collection, "burn(uint256)", &abi![1]);
    let signature = "Transfer(address,address,uint256)";
    event(
        &burnt.receipt.logs[0],
        signature,
        &abi![user(0), NOBODY, 1],
        &[],
    );
    let id = abi![1];
    chain.refuses(
        user(0),
        collection,
        ("ownerOf(uint256)", &id),
        (MISSING, &id),
    );
    assert_eq!(balance(&chain, collection, user(0)), 0);
    assert_eq!(chain.number(collection, "totalSupply()", &[]), 0);
    let next = chain.run(1, collection, MINT, &abi![user(0), ""]);
    assert_eq!(next.output, word(2));
    chain.run(1, collection, MINT, &abi![user(0), ""]);
    let (mint, most) = (abi![user(0), ""], abi![3]);
    chain.refuses(
        user(1),
        collection,
        (MINT, &mint),
        ("SoldOut(uint256)", &most),
    );
}

#[test]
fn a_signature_allows_to_take_one_unique_token() {
    const PERMIT: &str = "permit(address,uint256,uint256,bytes)";
    let mut chain = Chain::new();
    let collection = certificates(&mut chain);
    let own = ("Ijazah", collection);
    let until = chain.now() + 600;
    let structure = |spender: Address, nonce: u128, until: u128| {
        let form = b"Permit(address spender,uint256 tokenId,uint256 nonce,uint256 deadline)";
        keccak(&encode(&abi![keccak(form), spender, 1, nonce, until]))
    };
    let signature = chain.sign(0, own, structure(user(2), 0, until));
    let invalid = plain("InvalidSignature()");
    let refuses = |chain: &Chain, values: Vec<Abi>, error| {
        chain.refuses(user(4), collection, (PERMIT, &values), error);
    };
    refuses(&chain, abi![user(3), 1, until, signature.clone()], invalid);
    refuses(
        &chain,
        abi![user(2), 1, until + 1, signature.clone()],
        invalid,
    );
    let id = abi![2];
    refuses(
        &chain,
        abi![user(2), 2, until, signature.clone()],
        (MISSING, &id),
    );
    let other = chain.sign(1, own, structure(user(2), 0, until));
    refuses(&chain, abi![user(2), 1, until, other], invalid);

    let permit = abi![user(2), 1, until, signature];
    let done = chain.run(4, collection, PERMIT, &permit);
    let form = "Approval(address,address,uint256)";
    event(&done.receipt.logs[0], form, &abi![user(0), user(2), 1], &[]);
    assert_eq!(chain.number(collection, "nonces(uint256)", &abi![1]), 1);
    refuses(&chain, permit, invalid);
    // Taking it back ends signatures that nobody has sent yet
    let waiting = chain.sign(0, own, structure(user(4), 1, until));
    chain.run(0, collection, "approve(address,uint256)", &abi![NOBODY, 1]);
    refuses(&chain, abi![user(4), 1, until, waiting], invalid);
    chain.run(0, collection, "approve(address,uint256)", &abi![user(2), 1]);
    // A new owner ends all signatures of the one before
    let older = chain.sign(0, own, structure(user(4), 3, until));
    chain.run(2, collection, TAKE, &abi![user(0), user(3), 1]);
    chain.run(3, collection, TAKE, &abi![user(3), user(0), 1]);
    refuses(&chain, abi![user(4), 1, until, older], invalid);
    assert_eq!(chain.number(collection, "nonces(uint256)", &abi![1]), 5);

    let signature = chain.sign(0, own, structure(user(4), 5, until));
    let values = abi![user(4), 1, until, signature];
    chain.wait(until);
    assert!(
        chain
            .try_as(user(4), collection, call(PERMIT, &values))
            .receipt
            .success
    );
    chain.wait(until + 1);
    let late = abi![until];
    refuses(&chain, values, ("ERC2612ExpiredSignature(uint256)", &late));
}

#[test]
fn contracts_have_to_expect_unique_tokens() {
    let mut chain = Chain::new();
    let collection = certificates(&mut chain);
    let fine = chain.create(says(&yes("150b7a02"), false));
    let reason = call("Error(string)", &abi!["no"]);
    let mut short = yes("150b7a02").to_vec();
    short.truncate(31);
    let refusals = [
        (says(&reason, true), Some(reason)),
        (says(&[], true), None),
        (says(&yes("150b7a03"), false), None),
        (says(&short, false), None),
        (says(&[], false), None),
    ];
    for (code, reason) in refusals {
        let to = chain.create(code);
        let expected = reason.unwrap_or(call("ERC721InvalidReceiver(address)", &abi![to]));
        for (sender, signature, values) in [
            (0, SAFE, abi![user(0), to, 1]),
            (0, SAFE_WITH, abi![user(0), to, 1, "x"]),
            (1, MINT, abi![to, ""]),
        ] {
            let refused = chain.try_as(user(sender), collection, call(signature, &values));
            assert!(!refused.receipt.success);
            assert_eq!(refused.output, expected, "{signature}");
        }
        // One of many cannot stop all others
        let many = abi![list(&[user(0), to]), List(abi!["", ""])];
        let many = call("mintMany(address[],string[])", &many);
        assert!(chain.try_as(user(1), collection, many).receipt.success);
        // The owner can still insist
        let insist = call(TAKE, &abi![user(0), to, 1]);
        assert!(chain.try_as(user(0), collection, insist).receipt.success);
    }
    chain.run(1, collection, MINT, &abi![fine, ""]);
    chain.run(0, collection, SAFE_WITH, &abi![user(0), fine, 1, "x"]);
    assert_eq!(balance(&chain, collection, fine), 2);

    // What it is told. This one refuses with everything that it has heard
    let echo = chain.create(deployed(&unhex("365f5f37365ffd")));
    let heard = |chain: &Chain, sender: u32, signature, values: &[Abi]| {
        chain
            .try_as(user(sender), collection, call(signature, values))
            .output
    };
    let asked = "onERC721Received(address,address,uint256,bytes)";
    let new = heard(&chain, 1, MINT, &abi![echo, ""]);
    assert_eq!(new, call(asked, &abi![user(1), NOBODY, 3, ""]));
    chain.run(1, collection, MINT, &abi![user(0), ""]);
    let told = heard(&chain, 0, SAFE_WITH, &abi![user(0), echo, 3, "hi"]);
    assert_eq!(told, call(asked, &abi![user(0), user(0), 3, "hi"]));
    assert_eq!(
        heard(&chain, 0, SAFE, &abi![user(0), echo, 3]),
        call(asked, &abi![user(0), user(0), 3, ""])
    );
}

/// What the website offers at once (`web/src/lib/kit`) has to fit into three quarters of a
/// block, because the rest belongs to the calls that blocks make by themselves.
#[test]
fn a_class_fits_into_one_transaction() {
    const ROOM: u64 = 60_000_000 / 4 * 3;
    let mut chain = Chain::new();
    let factory = factory::new(&mut chain);
    let config = abi!["Ijazah", "IJZ", "ipfs://x/", 300, user(1)];
    let collection = factory::collection(&mut chain, &factory, config);
    let proofs = chain.create(code_of!("KisiProofs"));
    let people = |count: u8| -> Vec<_> {
        let new = (1..=count).map(|i| Address::from_bytes([i; 20]));
        new.collect()
    };
    let links = List(vec![Abi::from(&*"x".repeat(100)); 20]);
    let mint = call(
        "mintMany(address[],string[])",
        &abi![list(&people(20)), links],
    );
    let contents = List((1..=100u8).map(|i| Abi::from([i; 32])).collect());
    let values = abi![[4u8; 32], list(&people(100)), contents, 1_900_000_000];
    let issue = call("issueMany(bytes32,address[],bytes32[],uint40)", &values);
    for (to, input) in [(collection, mint), (proofs, issue)] {
        // With the signature and the key of a new account
        let encoded_len = input.len() + 4_000;
        let call = Simulation {
            sender: user(1),
            to: Some(to),
            value: Amount::ZERO,
            input,
            steps: Vec::new(),
            gas_limit: ROOM,
            encoded_len,
        };
        let outcome = call
            .run(&chain.spec, &chain.tip, &chain.store, chain.slot)
            .unwrap();
        assert!(outcome.receipt.success, "{:?}", outcome.receipt.gas_used);
    }
}

mod shared {
    use super::*;

    pub const PROPOSE: &str = "propose((address,uint256,bytes)[],uint40)";
    pub const EXECUTE: &str = "execute(uint256,(address,uint256,bytes)[])";
    pub const APPROVE: &str = "approve(uint256)";
    pub const APPROVE_FOR: &str = "approveFor(uint256,address,bytes)";
    pub const SET_OWNERS: &str = "setOwners(address[],uint8)";
    pub const CREATE: &str = "createWallet(address[],uint8,bytes32)";
    pub const WRONG: &str = "WrongState(uint8)";
    pub const NOT_OWNER: &str = "NotAnOwner(address)";

    pub const OPEN: u128 = 1;
    pub const READY: u128 = 2;
    pub const EXECUTED: u128 = 3;
    pub const CANCELLED: u128 = 4;
    pub const EXPIRED: u128 = 5;
    pub const OUTDATED: u128 = 6;

    pub fn list(owners: &[Address]) -> Abi {
        List(owners.iter().map(|owner| Abi::from(*owner)).collect())
    }

    pub fn factory(chain: &mut Chain) -> (Address, Address) {
        let original = chain.create(code_of!("SharedWallet"));
        let code = [code_of!("SharedWalletFactory"), encode(&abi![original])].concat();
        (chain.create(code), original)
    }

    /// Two of the users 0, 1 and 2 have to agree. Has 100 units.
    pub fn wallet(chain: &mut Chain) -> Address {
        let (factory, _) = factory(chain);
        let values = abi![list(&[user(0), user(1), user(2)]), 2, 0];
        let wallet = last_address(&chain.run(3, factory, CREATE, &values).output);
        chain.pay(4, wallet, 100);
        wallet
    }

    pub fn pay(to: Address, value: u128) -> Abi {
        List(abi![abi![to, value, ""]])
    }

    pub fn propose(chain: &mut Chain, wallet: Address, calls: &Abi) -> u128 {
        let until = chain.now() + 3_600;
        let made = chain.run(0, wallet, PROPOSE, &abi![calls.clone(), until]);
        u128::from_be_bytes(made.output[16..].try_into().unwrap())
    }

    pub fn state(chain: &Chain, wallet: Address, id: u128) -> u128 {
        chain.number(wallet, "stateOf(uint256)", &abi![id])
    }

    pub fn owners(chain: &Chain, wallet: Address) -> Vec<Address> {
        let answer = chain.read(wallet, "owners()", &[]);
        answer[64..].chunks(32).map(last_address).collect()
    }
}
use shared::{
    APPROVE, APPROVE_FOR, CANCELLED, CREATE, EXECUTE, EXECUTED, EXPIRED, NOT_OWNER, OPEN, OUTDATED,
    PROPOSE, READY, SET_OWNERS, WRONG, list,
};

#[test]
fn the_address_of_a_shared_wallet_follows_from_its_owners() {
    let mut chain = Chain::new();
    let (factory, original) = shared::factory(&mut chain);
    assert_eq!(
        last_address(&chain.read(factory, "walletCode()", &[])),
        original
    );
    let owners = list(&[user(0), user(1)]);
    let values = abi![owners.clone(), 2, 5];
    let place = |chain: &Chain, values: &[Abi]| {
        last_address(&chain.read(factory, "walletAddress(address[],uint8,bytes32)", values))
    };
    let expected = place(&chain, &values);
    for other in [
        abi![owners.clone(), 1, 5],
        abi![owners.clone(), 2, 6],
        abi![list(&[user(1), user(0)]), 2, 5],
    ] {
        assert_ne!(place(&chain, &other), expected);
    }
    // Money can come first, and anybody can create it
    chain.pay(4, expected, 7);
    let made = chain.run(3, factory, CREATE, &values);
    assert_eq!(last_address(&made.output), expected);
    let signature = "WalletCreated(address,address[],uint8)";
    event(
        &made.receipt.logs[0],
        signature,
        &abi![expected],
        &abi![owners.clone(), 2],
    );
    let signature = "OwnersChanged(address[],uint8)";
    event(
        &made.receipt.logs[1],
        signature,
        &[],
        &abi![owners.clone(), 2],
    );
    assert_eq!(chain.balance(expected), 7);
    let again = chain.run(4, factory, CREATE, &values);
    assert_eq!(last_address(&again.output), expected);
    assert!(again.receipt.logs.is_empty());
    // Others could copy the code and hide more owners
    let made_here = |of| chain.number(factory, "isWallet(address)", &abi![of]);
    assert_eq!([made_here(expected), made_here(original)], [1, 0]);

    assert_eq!(shared::owners(&chain, expected), [user(0), user(1)]);
    assert_eq!(chain.number(expected, "threshold()", &[]), 2);
    assert_eq!(chain.number(expected, "version()", &[]), 1);
    let is_owner = |who| chain.number(expected, "isOwner(address)", &abi![who]);
    assert_eq!(
        [is_owner(user(0)), is_owner(user(1)), is_owner(user(2))],
        [1, 1, 0]
    );
    let separator = chain.read(expected, "DOMAIN_SEPARATOR()", &[]);
    assert_eq!(separator, domain("Kisi Shared Wallet", expected));
    for to in [expected, original] {
        let values = abi![owners.clone(), 1];
        let error = plain("InvalidInitialization()");
        chain.refuses(user(0), to, ("initialize(address[],uint8)", &values), error);
    }

    let refuses = |values: Vec<Abi>, error| {
        chain.refuses(user(0), factory, (CREATE, &values), error);
        // Nobody may send money to a wallet that can never exist
        let place = "walletAddress(address[],uint8,bytes32)";
        chain.refuses(user(0), factory, (place, &values), error);
    };
    let people =
        |count: u8| -> Vec<_> { (1..=count).map(|i| Address::from_bytes([i; 20])).collect() };
    let threshold = plain("BadThreshold()");
    refuses(abi![owners.clone(), 0, 0], threshold);
    refuses(abi![owners.clone(), 3, 0], threshold);
    refuses(abi![list(&[]), 0, 0], threshold);
    refuses(abi![list(&people(17)), 1, 0], threshold);
    let (nobody, twice) = (abi![NOBODY], abi![user(1)]);
    refuses(
        abi![list(&[user(0), NOBODY]), 1, 0],
        ("BadOwner(address)", &nobody),
    );
    refuses(
        abi![list(&[NOBODY, user(0)]), 1, 0],
        ("BadOwner(address)", &nobody),
    );
    refuses(
        abi![list(&[user(1), user(1)]), 1, 0],
        ("BadOwner(address)", &twice),
    );
    refuses(
        abi![list(&[user(1), user(0), user(2), user(1)]), 1, 0],
        ("BadOwner(address)", &twice),
    );
    let most = abi![list(&people(16)), 16, 0];
    assert!(
        chain
            .try_as(user(0), factory, call(CREATE, &most))
            .receipt
            .success
    );
}

#[test]
fn enough_owners_have_to_agree() {
    let mut chain = Chain::new();
    let wallet = shared::wallet(&mut chain);
    let to = Address::from_bytes([7; 20]);
    let calls = List(abi![abi![to, 30, ""], abi![to, 5, ""]]);
    let until = chain.now() + 3_600;
    let hash = keccak(&encode(&abi![calls.clone()]));
    assert_eq!(
        chain.read(
            wallet,
            "hashOf((address,uint256,bytes)[])",
            &abi![calls.clone()]
        ),
        hash
    );
    let values = abi![calls.clone(), until];
    let made = chain.run(0, wallet, PROPOSE, &values);
    assert_eq!(made.output, word(1));
    let signature = "Proposed(uint256,address,bytes32,uint40,(address,uint256,bytes)[])";
    let data = abi![hash, until, calls.clone()];
    event(&made.receipt.logs[0], signature, &abi![1, user(0)], &data);
    let approved = "Approved(uint256,address)";
    event(&made.receipt.logs[1], approved, &abi![1, user(0)], &[]);
    let about = |chain: &Chain| chain.read(wallet, "proposal(uint256)", &abi![1]);
    assert_eq!(about(&chain), encode(&abi![OPEN, hash, until, 1]));
    assert_eq!(chain.number(wallet, "proposals()", &[]), 1);

    let execute = abi![1, calls.clone()];
    let (open, one, who) = (abi![OPEN], abi![1], abi![user(3)]);
    chain.refuses(user(0), wallet, (EXECUTE, &execute), (WRONG, &open));
    chain.refuses(user(0), wallet, (APPROVE, &one), plain("AlreadyApproved()"));
    for call in [
        (APPROVE, &one[..]),
        (EXECUTE, &execute),
        (PROPOSE, &values),
        ("revoke(uint256)", &one),
        ("cancel(uint256)", &one),
    ] {
        chain.refuses(user(3), wallet, call, (NOT_OWNER, &who));
    }
    let agreed = chain.run(2, wallet, APPROVE, &one);
    event(&agreed.receipt.logs[0], approved, &abi![1, user(2)], &[]);
    assert_eq!(about(&chain), encode(&abi![READY, hash, until, 2]));
    let agrees = |who| chain.number(wallet, "hasApproved(uint256,address)", &abi![1, who]);
    assert_eq!([0, 1, 2, 3].map(|i| agrees(user(i))), [1, 0, 1, 0]);

    // Exactly the calls that they have agreed to
    for other in [
        shared::pay(to, 30),
        List(vec![]),
        List(abi![abi![to, 30, ""], abi![to, 6, ""]]),
    ] {
        let error = plain("OtherCalls()");
        chain.refuses(user(1), wallet, (EXECUTE, &abi![1, other]), error);
    }
    let done = chain.run(1, wallet, EXECUTE, &execute);
    event(&done.receipt.logs[0], "Executed(uint256)", &abi![1], &[]);
    assert_eq!((chain.balance(to), chain.balance(wallet)), (35, 65));
    let executed = abi![EXECUTED];
    for call in [
        (APPROVE, &one[..]),
        (EXECUTE, &execute),
        ("revoke(uint256)", &one),
        ("cancel(uint256)", &one),
    ] {
        chain.refuses(user(0), wallet, call, (WRONG, &executed));
    }
    let (two, none) = (abi![2], abi![0]);
    chain.refuses(user(1), wallet, (APPROVE, &two), (WRONG, &none));
}

#[test]
fn proposals_end_in_time_or_when_somebody_ends_them() {
    let mut chain = Chain::new();
    let wallet = shared::wallet(&mut chain);
    let calls = shared::pay(user(3), 1);
    let now = chain.now();
    let error = plain("BadDeadline()");
    const LONGEST: u128 = 90 * 86_400;
    for until in [0, now, now + LONGEST + 1] {
        chain.refuses(
            user(0),
            wallet,
            (PROPOSE, &abi![calls.clone(), until]),
            error,
        );
    }
    let longest = call(PROPOSE, &abi![calls.clone(), now + LONGEST]);
    assert!(chain.try_as(user(0), wallet, longest).receipt.success);
    let nothing = abi![List(vec![]), now + 60];
    chain.refuses(user(0), wallet, (PROPOSE, &nothing), plain("NoCalls()"));

    // The last moment
    let until = chain.now() + 60;
    chain.run(0, wallet, PROPOSE, &abi![calls.clone(), until]);
    chain.run(1, wallet, APPROVE, &abi![1]);
    chain.wait(until);
    assert_eq!(chain.now(), until);
    assert_eq!(shared::state(&chain, wallet, 1), READY);
    chain.wait(until + 1);
    assert_eq!(shared::state(&chain, wallet, 1), EXPIRED);
    let (execute, expired) = (abi![1, calls.clone()], abi![EXPIRED]);
    chain.refuses(user(0), wallet, (EXECUTE, &execute), (WRONG, &expired));
    chain.refuses(user(2), wallet, (APPROVE, &abi![1]), (WRONG, &expired));

    // Only whoever has proposed can cancel
    let id = shared::propose(&mut chain, wallet, &calls);
    let values = abi![id];
    let error = plain("NotTheProposer()");
    chain.refuses(user(1), wallet, ("cancel(uint256)", &values), error);
    let ended = chain.run(0, wallet, "cancel(uint256)", &values);
    event(&ended.receipt.logs[0], "Cancelled(uint256)", &values, &[]);
    assert_eq!(shared::state(&chain, wallet, id), CANCELLED);
    let cancelled = abi![CANCELLED];
    chain.refuses(user(1), wallet, (APPROVE, &values), (WRONG, &cancelled));

    // Everybody can take the own approval back
    let id = shared::propose(&mut chain, wallet, &calls);
    let values = abi![id];
    chain.run(1, wallet, APPROVE, &values);
    let back = chain.run(1, wallet, "revoke(uint256)", &values);
    event(
        &back.receipt.logs[0],
        "Revoked(uint256,address)",
        &abi![id, user(1)],
        &[],
    );
    assert_eq!(shared::state(&chain, wallet, id), OPEN);
    chain.run(1, wallet, APPROVE, &values);
    assert_eq!(shared::state(&chain, wallet, id), READY);
}

#[test]
fn owners_can_agree_with_a_signature() {
    let mut chain = Chain::new();
    let wallet = shared::wallet(&mut chain);
    let own = ("Kisi Shared Wallet", wallet);
    let calls = shared::pay(user(3), 9);
    let id = shared::propose(&mut chain, wallet, &calls);
    let hash = keccak(&encode(&abi![calls.clone()]));
    let about = chain.read(wallet, "proposal(uint256)", &abi![id]);
    let until: Hash = about[64..96].try_into().unwrap();
    let structure_of = |id: u128, hash: Hash, until: Hash, version: u128| {
        let form = b"Approval(uint256 id,bytes32 callsHash,uint256 deadline,uint256 version)";
        keccak(&encode(&abi![keccak(form), id, hash, until, version]))
    };
    let structure = |id, hash| structure_of(id, hash, until, 1);
    let signature = chain.sign(1, own, structure(id, hash));
    let invalid = plain("InvalidSignature()");
    let refuses = |chain: &Chain, values: Vec<Abi>, error| {
        chain.refuses(user(4), wallet, (APPROVE_FOR, &values), error);
    };
    refuses(&chain, abi![id, user(2), signature.clone()], invalid);
    for (name, structure) in [
        (own, structure(id + 1, hash)),
        (own, structure(id, [1; 32])),
        (own, structure_of(id, hash, word(0), 1)),
        (own, structure_of(id, hash, until, 2)),
        (("Kisi Shared Wallet", user(3)), structure(id, hash)),
    ] {
        let other = chain.sign(1, name, structure);
        refuses(&chain, abi![id, user(1), other], invalid);
    }
    let who = abi![user(4)];
    let stranger = chain.sign(4, own, structure(id, hash));
    refuses(&chain, abi![id, user(4), stranger], (NOT_OWNER, &who));

    // A change of mind counts, even before somebody has sent the signature
    chain.run(1, wallet, "revoke(uint256)", &abi![id]);
    refuses(
        &chain,
        abi![id, user(1), signature.clone()],
        plain("HasRevoked()"),
    );
    assert_eq!(shared::state(&chain, wallet, id), OPEN);

    let signature = chain.sign(2, own, structure(id, hash));
    let values = abi![id, user(2), signature];
    let agreed = chain.run(4, wallet, APPROVE_FOR, &values);
    event(
        &agreed.receipt.logs[0],
        "Approved(uint256,address)",
        &abi![id, user(2)],
        &[],
    );
    assert_eq!(shared::state(&chain, wallet, id), READY);
    refuses(&chain, values, plain("AlreadyApproved()"));
    chain.run(0, wallet, EXECUTE, &abi![id, calls.clone()]);
    // The first owner can do the same for a proposal of another one
    let end = chain.now() + 60;
    chain.run(1, wallet, PROPOSE, &abi![calls, end]);
    let signature = chain.sign(0, own, structure_of(id + 1, hash, word(end), 1));
    chain.run(4, wallet, APPROVE_FOR, &abi![id + 1, user(0), signature]);
    assert_eq!(shared::state(&chain, wallet, id + 1), READY);
}

#[test]
fn the_last_of_sixteen_owners_counts_like_the_first() {
    let mut chain = Chain::new();
    let (factory, _) = shared::factory(&mut chain);
    let mut owners: Vec<_> = (1..=16u8).map(|i| Address::from_bytes([i; 20])).collect();
    (owners[0], owners[7], owners[15]) = (user(0), user(1), user(2));
    let values = abi![list(&owners), 3, 0];
    let wallet = last_address(&chain.run(3, factory, CREATE, &values).output);
    assert_eq!(shared::owners(&chain, wallet), owners);
    let id = shared::propose(&mut chain, wallet, &shared::pay(user(3), 0));
    for (agreed, sender) in [(2, 2), (3, 1)] {
        chain.run(sender, wallet, APPROVE, &abi![id]);
        let about = chain.read(wallet, "proposal(uint256)", &abi![id]);
        assert_eq!(about[96..], word(agreed));
    }
    assert_eq!(shared::state(&chain, wallet, id), READY);
    chain.run(2, wallet, "revoke(uint256)", &abi![id]);
    assert_eq!(shared::state(&chain, wallet, id), OPEN);
}

#[test]
fn all_calls_happen_or_none() {
    let mut chain = Chain::new();
    let wallet = shared::wallet(&mut chain);
    let to = Address::from_bytes([7; 20]);
    let grumpy = chain.create(says(b"no", true));
    let ready = |chain: &mut Chain, calls: &Abi| {
        let id = shared::propose(chain, wallet, calls);
        chain.run(1, wallet, APPROVE, &abi![id]);
        id
    };
    let calls = List(abi![abi![to, 5, ""], abi![grumpy, 1, ""]]);
    let id = ready(&mut chain, &calls);
    let details = abi![1, "no"];
    let error = ("CallFailed(uint256,bytes)", &details[..]);
    chain.refuses(user(0), wallet, (EXECUTE, &abi![id, calls]), error);
    // More than there is
    let calls = List(abi![abi![to, 60, ""], abi![to, 41, ""]]);
    let id = ready(&mut chain, &calls);
    let details = abi![1, ""];
    let error = ("CallFailed(uint256,bytes)", &details[..]);
    chain.refuses(user(0), wallet, (EXECUTE, &abi![id, calls]), error);
    assert_eq!(
        (chain.balance(to), shared::state(&chain, wallet, id)),
        (0, READY)
    );
    // Nobody would notice that nothing has happened
    let calls = List(abi![abi![to, 0, vec![1u8, 2, 3, 4]]]);
    let id = ready(&mut chain, &calls);
    let details = abi![to];
    let error = ("NotAContract(address)", &details[..]);
    chain.refuses(user(0), wallet, (EXECUTE, &abi![id, calls]), error);

    // It can have and move tokens of both kinds
    let token = kopi(&mut chain);
    chain.run(0, token, "transfer(address,uint256)", &abi![wallet, 50]);
    let collection = certificates(&mut chain);
    chain.run(0, collection, SAFE, &abi![user(0), wallet, 1]);
    let pay = call("transfer(address,uint256)", &abi![user(4), 20]);
    let give = call(TAKE, &abi![wallet, user(4), 1]);
    let calls = List(abi![
        abi![token, 0, pay],
        abi![collection, 0, give],
        abi![to, 3, ""]
    ]);
    let id = ready(&mut chain, &calls);
    chain.run(2, wallet, EXECUTE, &abi![id, calls]);
    assert_eq!(balance(&chain, token, user(4)), 20);
    assert_eq!(balance(&chain, token, wallet), 30);
    assert_eq!(owner_of(&chain, collection, 1), user(4));
    assert_eq!(chain.balance(to), 3);
    let (value, input) = (Amount::from_units(8), Vec::new());
    let got = chain.add(
        4,
        Action::Call {
            to: wallet,
            value,
            input,
        },
    );
    let signature = "Received(address,uint256)";
    event(&got.receipt.logs[0], signature, &abi![user(4)], &abi![8]);
}

#[test]
fn a_called_contract_cannot_do_it_twice() {
    let mut chain = Chain::new();
    let (factory, _) = shared::factory(&mut chain);
    // This owner is a contract, whose address comes from the next nonce of user 0. It asks
    // the wallet to do everything again as soon as it gets money
    let nonce = chain.ledger().account(user(0)).unwrap().nonce;
    let mut rlp = vec![0xd6, 0x94];
    rlp.extend(user(0).as_bytes());
    rlp.push(nonce as u8);
    let greedy = last_address(&keccak(&rlp));
    let calls = shared::pay(greedy, 10);
    let again = call(EXECUTE, &abi![1, calls.clone()]);
    let len = (again.len() as u16).to_be_bytes();
    let mut code = vec![0x61, len[0], len[1], 0x60, 18, 0x5f, 0x39];
    code.extend([
        0x5f, 0x5f, 0x61, len[0], len[1], 0x5f, 0x5f, 0x33, 0x5a, 0xf1, 0x00,
    ]);
    code.extend(again);
    assert_eq!(chain.create(deployed(&code)), greedy);

    let values = abi![list(&[user(0), greedy]), 1, 0];
    let wallet = last_address(&chain.run(0, factory, CREATE, &values).output);
    chain.pay(4, wallet, 100);
    assert_eq!(shared::propose(&mut chain, wallet, &calls), 1);
    chain.run(0, wallet, EXECUTE, &abi![1, calls]);
    assert_eq!((chain.balance(greedy), chain.balance(wallet)), (10, 90));
}

#[test]
fn new_owners_end_everything_that_waits() {
    let mut chain = Chain::new();
    let (factory, _) = shared::factory(&mut chain);
    let first = abi![list(&[user(0), user(1), user(2)]), 2, 0];
    let wallet = last_address(&chain.run(3, factory, CREATE, &first).output);
    chain.pay(4, wallet, 100);
    let change = abi![list(&[user(3), user(1)]), 1];
    for sender in [user(0), user(4)] {
        let error = plain("OnlyTheWalletItself()");
        chain.refuses(sender, wallet, (SET_OWNERS, &change), error);
    }
    let waiting = shared::propose(&mut chain, wallet, &shared::pay(user(3), 1));
    chain.run(1, wallet, APPROVE, &abi![waiting]);
    // The same rules as for a new one, and it cannot own itself
    for (owners, threshold, reason) in [
        (
            vec![user(0), wallet],
            1,
            call("BadOwner(address)", &abi![wallet]),
        ),
        (
            vec![user(0), user(0)],
            1,
            call("BadOwner(address)", &abi![user(0)]),
        ),
        (vec![user(0)], 0, call("BadThreshold()", &[])),
    ] {
        let change = call(SET_OWNERS, &abi![list(&owners), threshold]);
        let bad = List(abi![abi![wallet, 0, change]]);
        let id = shared::propose(&mut chain, wallet, &bad);
        chain.run(1, wallet, APPROVE, &abi![id]);
        let details = abi![0, reason];
        let error = ("CallFailed(uint256,bytes)", &details[..]);
        chain.refuses(user(0), wallet, (EXECUTE, &abi![id, bad]), error);
    }

    let calls = List(abi![abi![wallet, 0, call(SET_OWNERS, &change)]]);
    let id = shared::propose(&mut chain, wallet, &calls);
    chain.run(1, wallet, APPROVE, &abi![id]);
    let done = chain.run(0, wallet, EXECUTE, &abi![id, calls]);
    let signature = "OwnersChanged(address[],uint8)";
    event(&done.receipt.logs[1], signature, &[], &change);
    assert_eq!(shared::owners(&chain, wallet), [user(3), user(1)]);
    assert_eq!(chain.number(wallet, "threshold()", &[]), 1);
    assert_eq!(chain.number(wallet, "version()", &[]), 2);
    assert_eq!(shared::state(&chain, wallet, id), EXECUTED);
    assert_eq!(shared::state(&chain, wallet, waiting), OUTDATED);
    let (execute, outdated) = (abi![waiting, shared::pay(user(3), 1)], abi![OUTDATED]);
    chain.refuses(user(1), wallet, (EXECUTE, &execute), (WRONG, &outdated));
    let who = abi![user(0)];
    let values = abi![waiting];
    chain.refuses(user(0), wallet, (APPROVE, &values), (NOT_OWNER, &who));
    chain.refuses(
        user(2),
        wallet,
        (APPROVE, &values),
        (NOT_OWNER, &abi![user(2)]),
    );
    // Whoever asks for the wallet of the first owners must not get this one
    let (at, other) = (abi![wallet], "OwnersHaveChanged(address)");
    chain.refuses(user(0), factory, (CREATE, &first), (other, &at));
    // One is enough now
    let calls = shared::pay(user(4), 2);
    let until = chain.now() + 60;
    chain.run(3, wallet, PROPOSE, &abi![calls.clone(), until]);
    chain.run(3, wallet, EXECUTE, &abi![id + 1, calls]);
}

mod proofs {
    use super::*;

    pub const ISSUE: &str = "issue(bytes32,address,bytes32,uint40,string)";
    pub const MANY: &str = "issueMany(bytes32,address[],bytes32[],uint40)";
    pub const FOR: &str = "issueFor(address,bytes32,address,bytes32,uint40,uint256,bytes)";
    pub const REVOKE: &str = "revoke(bytes32,address,bytes32)";
    pub const TOPIC: Hash = [4; 32];
    pub const CONTENT: Hash = [5; 32];

    pub fn counts(
        chain: &Chain,
        at: Address,
        issuer: u32,
        subject: Address,
        content: Hash,
    ) -> bool {
        let values = abi![user(issuer), TOPIC, subject, content];
        chain.number(at, "isValid(address,bytes32,address,bytes32)", &values) == 1
    }

    /// When it was issued, when it ends and when it was taken back.
    pub fn times(chain: &Chain, at: Address, issuer: u32, subject: Address) -> [u128; 3] {
        let values = abi![user(issuer), TOPIC, subject, CONTENT];
        let answer = chain.read(at, "proofOf(address,bytes32,address,bytes32)", &values);
        let part =
            |i: usize| u128::from_be_bytes(answer[32 * i + 16..32 * i + 32].try_into().unwrap());
        [part(0), part(1), part(2)]
    }
}
use proofs::{CONTENT, ISSUE, REVOKE, TOPIC, counts, times};

#[test]
fn everybody_can_check_who_has_confirmed_what() {
    let mut chain = Chain::new();
    let at = chain.create(code_of!("KisiProofs"));
    let text = "Ijazah SMA 2027";
    let described = chain.run(3, at, "describe(string)", &abi![text]);
    let topic = keccak(text.as_bytes());
    assert_eq!(described.output, topic);
    let signature = "TopicDescribed(bytes32,string)";
    event(
        &described.receipt.logs[0],
        signature,
        &abi![topic],
        &abi![text],
    );
    assert_eq!(chain.read(at, "topicOf(string)", &abi![text]), topic);

    let now = chain.now();
    let values = abi![TOPIC, user(2), CONTENT, 0, "ipfs://x"];
    let issued = chain.run(0, at, ISSUE, &values);
    let signature = "Issued(address,bytes32,address,bytes32,uint40,string)";
    let topics = abi![user(0), TOPIC, user(2)];
    event(
        &issued.receipt.logs[0],
        signature,
        &topics,
        &abi![CONTENT, 0, "ipfs://x"],
    );
    assert_eq!(times(&chain, at, 0, user(2)), [now, 0, 0]);
    assert!(counts(&chain, at, 0, user(2), CONTENT));
    // Nothing else is confirmed with it
    assert!(!counts(&chain, at, 1, user(2), CONTENT));
    assert!(!counts(&chain, at, 0, user(3), CONTENT));
    assert!(!counts(&chain, at, 0, user(2), [6; 32]));
    let other = abi![user(0), [7; 32], user(2), CONTENT];
    assert_eq!(
        chain.number(at, "isValid(address,bytes32,address,bytes32)", &other),
        0
    );
    let id = abi![user(0), TOPIC, user(2), CONTENT];
    let answer = chain.read(at, "idOf(address,bytes32,address,bytes32)", &id);
    assert_eq!(answer, keccak(&encode(&id)));

    let refuses = |chain: &Chain, values: Vec<Abi>, error| {
        chain.refuses(user(0), at, (ISSUE, &values), plain(error));
    };
    refuses(&chain, values.clone(), "AlreadyIssued()");
    refuses(&chain, abi![TOPIC, NOBODY, 0, 0, ""], "NothingToProve()");
    let now = chain.now();
    refuses(&chain, abi![TOPIC, user(2), 0, now, ""], "BadExpiry()");
    // Only about somebody, or only about a document
    for (subject, content) in [(user(2), [0; 32]), (NOBODY, CONTENT)] {
        chain.run(0, at, ISSUE, &abi![TOPIC, subject, content, 0, ""]);
        assert!(counts(&chain, at, 0, subject, content));
    }

    // Taken back for good, and only by the issuer
    let revoke = abi![TOPIC, user(2), CONTENT];
    let now = chain.now();
    let revoked = chain.run(0, at, REVOKE, &revoke);
    let signature = "Revoked(address,bytes32,address,bytes32)";
    event(&revoked.receipt.logs[0], signature, &topics, &abi![CONTENT]);
    assert!(!counts(&chain, at, 0, user(2), CONTENT));
    assert_eq!(times(&chain, at, 0, user(2))[2], now);
    chain.refuses(user(0), at, (REVOKE, &revoke), plain("AlreadyRevoked()"));
    refuses(&chain, values.clone(), "AlreadyRevoked()");
    // What was never issued can be excluded too, and nobody can do that for others
    chain.run(1, at, REVOKE, &revoke);
    chain.refuses(user(1), at, (ISSUE, &values), plain("AlreadyRevoked()"));
    let other = abi![TOPIC, user(3), CONTENT, 0, ""];
    chain.run(1, at, REVOKE, &abi![TOPIC, user(3), CONTENT]);
    chain.run(0, at, ISSUE, &other);
    assert!(counts(&chain, at, 0, user(3), CONTENT));
}

#[test]
fn proofs_can_end_and_be_renewed() {
    let mut chain = Chain::new();
    let at = chain.create(code_of!("KisiProofs"));
    let until = chain.now() + 60;
    chain.run(0, at, ISSUE, &abi![TOPIC, user(2), CONTENT, until, ""]);
    chain.wait(until);
    assert_eq!(chain.now(), until);
    assert!(counts(&chain, at, 0, user(2), CONTENT));
    chain.wait(until + 1);
    assert!(!counts(&chain, at, 0, user(2), CONTENT));
    let (now, until) = (chain.now(), chain.now() + 600);
    chain.run(0, at, ISSUE, &abi![TOPIC, user(2), CONTENT, until, ""]);
    assert_eq!(times(&chain, at, 0, user(2)), [now, until, 0]);

    // A whole class at once, or nobody
    let (one, two) = (user(3), user(4));
    let contents = |list: &[Hash]| List(list.iter().map(|c| Abi::from(*c)).collect());
    let values = abi![TOPIC, list(&[one, two]), contents(&[CONTENT]), 0];
    chain.refuses(
        user(0),
        at,
        (proofs::MANY, &values),
        plain("LengthsDiffer()"),
    );
    let values = abi![
        TOPIC,
        list(&[one, user(2)]),
        contents(&[CONTENT, CONTENT]),
        0
    ];
    chain.refuses(
        user(0),
        at,
        (proofs::MANY, &values),
        plain("AlreadyIssued()"),
    );
    let values = abi![
        TOPIC,
        list(&[one, two]),
        contents(&[CONTENT, CONTENT]),
        until
    ];
    let all = chain.try_as(user(0), at, call(proofs::MANY, &values));
    assert_eq!(all.receipt.logs.len(), 2);
    // Whoever has it already stops nobody
    chain.run(0, at, ISSUE, &abi![TOPIC, one, CONTENT, until, ""]);
    let issued = chain.run(0, at, proofs::MANY, &values);
    assert_eq!(issued.receipt.logs.len(), 1);
    let signature = "Issued(address,bytes32,address,bytes32,uint40,string)";
    let topics = abi![user(0), TOPIC, two];
    event(
        &issued.receipt.logs[0],
        signature,
        &topics,
        &abi![CONTENT, until, ""],
    );
    assert!(
        [one, two]
            .iter()
            .all(|who| counts(&chain, at, 0, *who, CONTENT))
    );
}

#[test]
fn an_issuer_can_sign_and_let_others_send_it() {
    let mut chain = Chain::new();
    let at = chain.create(code_of!("KisiProofs"));
    let own = ("Kisi Proofs", at);
    let separator = chain.read(at, "DOMAIN_SEPARATOR()", &[]);
    assert_eq!(separator, domain(own.0, at));
    let (until, end) = (chain.now() + 60, chain.now() + 9_000);
    let structure = |subject: Address, until: u128| {
        let form =
            b"Proof(bytes32 topic,address subject,bytes32 content,uint40 expires,uint256 deadline)";
        keccak(&encode(&abi![
            keccak(form),
            TOPIC,
            subject,
            CONTENT,
            end,
            until
        ]))
    };
    let signature = chain.sign(0, own, structure(user(2), until));
    let signed = || Abi::from(signature.clone());
    let refuses = |chain: &Chain, values: Vec<Abi>, error| {
        chain.refuses(user(4), at, (proofs::FOR, &values), error);
    };
    let invalid = plain("InvalidSignature()");
    for values in [
        abi![user(1), TOPIC, user(2), CONTENT, end, until, signed()],
        abi![user(0), [9; 32], user(2), CONTENT, end, until, signed()],
        abi![user(0), TOPIC, user(3), CONTENT, end, until, signed()],
        abi![user(0), TOPIC, user(2), [9; 32], end, until, signed()],
        abi![user(0), TOPIC, user(2), CONTENT, end + 1, until, signed()],
        abi![user(0), TOPIC, user(2), CONTENT, end, until + 1, signed()],
    ] {
        refuses(&chain, values, invalid);
    }
    let values = abi![user(0), TOPIC, user(2), CONTENT, end, until, signed()];
    let issued = chain.run(4, at, proofs::FOR, &values);
    let form = "Issued(address,bytes32,address,bytes32,uint40,string)";
    let topics = abi![user(0), TOPIC, user(2)];
    event(
        &issued.receipt.logs[0],
        form,
        &topics,
        &abi![CONTENT, end, ""],
    );
    assert!(counts(&chain, at, 0, user(2), CONTENT));
    refuses(&chain, values.clone(), plain("AlreadyIssued()"));
    chain.run(0, at, REVOKE, &abi![TOPIC, user(2), CONTENT]);
    refuses(&chain, values, plain("AlreadyRevoked()"));

    // In any order, and never again after its end
    let far = end + 60;
    let signature = chain.sign(0, own, structure(user(4), far));
    let once = abi![user(0), TOPIC, user(4), CONTENT, end, far, signature];
    let signature = chain.sign(0, own, structure(user(3), until));
    let values = abi![user(0), TOPIC, user(3), CONTENT, end, until, signature];
    chain.wait(until);
    assert!(
        chain
            .try_as(user(4), at, call(proofs::FOR, &values))
            .receipt
            .success
    );
    chain.wait(until + 1);
    let late = abi![until];
    refuses(&chain, values, ("ExpiredSignature(uint256)", &late));
    chain.run(4, at, proofs::FOR, &once);
    assert!(counts(&chain, at, 0, user(4), CONTENT));
    chain.wait(end + 1);
    assert!(!counts(&chain, at, 0, user(4), CONTENT));
    refuses(&chain, once, plain("BadExpiry()"));
}
