//! Every public decoder of core gets random and damaged bytes, as a stranger could send
//! them. Nothing may panic, whatever is read has to be written as the same bytes again,
//! and a changed transaction must not be valid.

// Natively only: a panic cannot be caught in a browser
#![cfg(not(target_arch = "wasm32"))]

use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};

use borsh::{BorshDeserialize, BorshSerialize};
use kisi_core::{
    Action, Address, Amount, ChainSpec, Extended, Genesis, Rules, Step, Transaction,
    TransactionBody,
    block::{Block, Header},
    crypto::{OneTimeKeys, OneTimeSignature, PublicKey, SecretKey, Signature},
    ledger::genesis_block,
    session::{Session, SessionAction, Sessions, Target},
    state::{Entry, MemoryStore, Outline},
    wallet::{Account, PasskeySecret, SeedPhrase, Vault, VaultRandomness},
};

/// Raise this for a thorough search after changing an encoding.
const ROUNDS: u32 = 25_000;

/// The same numbers in every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }

    fn damage(&mut self, original: &[u8]) -> Vec<u8> {
        let mut bytes = original.to_vec();
        for _ in 0..=self.below(3) {
            if bytes.is_empty() {
                return self.bytes(8);
            }
            // Mostly near the front, where the tags and lengths are
            let at = match self.below(2) {
                0 => self.below(bytes.len().min(160)),
                _ => self.below(bytes.len()),
            };
            match self.below(7) {
                0 => bytes[at] ^= 1 << self.below(8),
                1 => bytes[at] = self.next() as u8,
                2 => bytes.truncate(at),
                3 => {
                    let len = 1 + self.below(64);
                    bytes.extend(self.bytes(len));
                }
                4 => {
                    let huge = [u32::MAX, 1 << 31, 1 << 24, 65_537, 17, 0][self.below(6)];
                    for (to, from) in bytes[at..].iter_mut().zip(huge.to_le_bytes()) {
                        *to = from;
                    }
                }
                5 => {
                    let tail = bytes.split_off(at);
                    let len = 1 + self.below(8);
                    bytes.extend(self.bytes(len));
                    bytes.extend(tail);
                }
                _ => {
                    bytes.remove(at);
                }
            }
        }
        bytes
    }
}

fn borsh_round<T: BorshDeserialize + BorshSerialize>(bytes: &[u8]) -> bool {
    match borsh::from_slice::<T>(bytes) {
        Ok(value) => {
            assert_eq!(borsh::to_vec(&value).unwrap(), bytes, "another encoding");
            true
        }
        Err(_) => false,
    }
}

/// `share` is how many times [`ROUNDS`] inputs `round` gets.
fn fuzz(name: &str, seeds: &[Vec<u8>], share: u32, round: impl Fn(&[u8])) {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ name.len() as u64);
    for tries in 0..share * ROUNDS {
        let bytes = if tries % 4 == 0 {
            let len = dice.below(600);
            dice.bytes(len)
        } else {
            let seed = &seeds[dice.below(seeds.len())];
            dice.damage(seed)
        };
        let result = catch_unwind(AssertUnwindSafe(|| round(&bytes)));
        if result.is_err() {
            let hex: String = bytes.iter().take(300).map(|b| format!("{b:02x}")).collect();
            panic!("{name}: panic on {} bytes: {hex}", bytes.len());
        }
    }
}

fn encoded(value: &impl Debug) -> String {
    format!("{value:?}")
}

#[test]
fn decoders() {
    let phrase = SeedPhrase::from_entropy(&[5; 32]);
    let account = Account::new(&phrase, 0, 0);
    let sponsor = Account::new(&phrase, 1, 0).into_key();
    let key: SecretKey = Account::new(&phrase, 0, 0).into_key();
    let owner = account.address();
    let keys = OneTimeKeys::new([1; 32], owner.as_bytes(), 0);
    let body = |nonce, action| TransactionBody {
        chain_id: 1,
        nonce,
        sender: owner,
        gas_limit: 100_000,
        max_fee_per_gas: Amount::from_units(10),
        max_tip_per_gas: Amount::from_units(1),
        action,
    };
    let step = Step {
        to: owner,
        value: Amount::from_units(1),
        input: vec![1, 2, 3, 4],
    };
    let target = Target {
        contract: owner,
        functions: vec![[1; 4]],
        tokens: Some([2; 32]),
    };
    let open = SessionAction::Open {
        root: keys.root(),
        expires: 100,
        limit: Amount::from_units(5),
        payments: true,
        targets: vec![target],
    };
    let actions = [
        Action::Call {
            to: owner,
            value: Amount::ZERO,
            input: vec![],
        },
        Action::Create {
            value: Amount::ZERO,
            init_code: vec![0; 40],
        },
        Action::RotateKey {
            new_key: key.public_key(),
        },
        Action::Batch {
            steps: vec![step.clone(), step.clone()],
        },
        Action::Sponsored {
            sponsor: Account::new(&phrase, 1, 0).address(),
            steps: vec![step],
        },
        Action::Session(open.clone()),
    ];
    let mut txs: Vec<Transaction> = actions
        .iter()
        .map(|action| {
            let tx = account.sign(body(0, action.clone()), true, &[0; 32]);
            tx.clone().sign_as_sponsor(&sponsor, &[0; 32]).unwrap_or(tx)
        })
        .collect();
    let in_session = Transaction::sign_in_session(body(1, actions[3].clone()), &keys, 0).unwrap();
    txs.push(in_session.clone());
    txs.push(
        Transaction::sign_in_session(body(2, actions[4].clone()), &keys, 0)
            .unwrap()
            .sign_as_sponsor(&sponsor, &[0; 32])
            .unwrap(),
    );
    let tx_bytes: Vec<Vec<u8>> = txs.iter().map(Transaction::encode).collect();

    let spec = ChainSpec::new(
        Genesis {
            chain_id: 1,
            start_time: 0,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![key.public_key()],
            balances: vec![],
            nonces: vec![],
        },
        vec![],
    )
    .unwrap();
    let (old, _) = genesis_block(&spec, &MemoryStore::default()).unwrap();
    let mut new: Header = old.clone();
    new.version = u32::MAX;
    new.random.mix = [3; 32];
    let blocks: Vec<Vec<u8>> = [old.clone(), new.clone()]
        .map(|header| {
            borsh::to_vec(&Block {
                header,
                transactions: vec![txs[0].clone(), in_session.clone()],
            })
            .unwrap()
        })
        .to_vec();
    let headers = vec![borsh::to_vec(&old).unwrap(), borsh::to_vec(&new).unwrap()];

    let mut sessions = Sessions::default();
    sessions.apply(0, 1, &open).unwrap();
    let session_bytes = vec![borsh::to_vec(&sessions).unwrap()];
    let one_session: Session = sessions.iter().next().unwrap().clone();

    let randomness = VaultRandomness {
        salt: [1; 16],
        nonce: [2; 24],
    };
    let vault = Vault::seal_for_passkey(&phrase, &PasskeySecret::new(&[1; 32]), randomness)
        .unwrap()
        .encode();

    fuzz("transaction", &tx_bytes, 16, |bytes| {
        if let Ok(tx) = Transaction::decode(bytes) {
            assert_eq!(tx.encode(), bytes, "another encoding");
            let _ = encoded(&tx);
            let _ = (tx.body.id(), tx.body.max_cost(), tx.body.action.to_steps());
        }
    });
    fuzz("block", &blocks, 12, |bytes| {
        borsh_round::<Block>(bytes);
    });
    fuzz("header", &headers, 12, |bytes| {
        borsh_round::<Header>(bytes);
    });
    fuzz("sessions", &session_bytes, 12, |bytes| {
        borsh_round::<Sessions>(bytes);
    });
    fuzz(
        "session",
        &[borsh::to_vec(&one_session).unwrap()],
        8,
        |bytes| {
            borsh_round::<Session>(bytes);
        },
    );
    fuzz(
        "session action",
        &[borsh::to_vec(&open).unwrap()],
        8,
        |bytes| {
            if borsh_round::<SessionAction>(bytes) {
                let action: SessionAction = borsh::from_slice(bytes).unwrap();
                let _ = Sessions::default().apply(u64::MAX, u64::MAX - 1, &action);
            }
        },
    );
    fuzz("keys and signatures", &tx_bytes, 8, |bytes| {
        borsh_round::<PublicKey>(bytes);
        borsh_round::<Signature>(bytes);
        borsh_round::<OneTimeSignature>(bytes);
    });
    fuzz("vault", &[vault], 8, |bytes| {
        if let Ok(vault) = Vault::decode(bytes) {
            assert_eq!(vault.encode(), bytes, "another encoding");
        }
    });
    let outline = Outline::new(|first, _| {
        Ok(if first == &[0; 32] {
            vec![([0; 32], vec![1; 10])]
        } else {
            vec![]
        })
    })
    .unwrap();
    let entries: Vec<Entry> = vec![([1; 32], vec![1, 2]), ([2; 32], vec![])];
    fuzz(
        "snapshot outline",
        &[borsh::to_vec(&outline).unwrap()],
        8,
        |bytes| {
            if borsh_round::<Outline>(bytes) {
                let outline: Outline = borsh::from_slice(bytes).unwrap();
                let _ = (outline.root(), outline.range(0), outline.range(u32::MAX));
                let _ = outline.accepts(0, &[([0; 32], vec![1])]);
            }
        },
    );
    fuzz(
        "snapshot entries",
        &[borsh::to_vec(&entries).unwrap()],
        2,
        |bytes| {
            borsh_round::<Vec<Entry>>(bytes);
        },
    );

    // Addresses: the current form has one spelling, the old one two (upper and lower case)
    let texts = vec![
        owner.to_string().into_bytes(),
        b"kisi1qqqsyqcyq5rqwzqfpg9scrgwpugpzysnrk363e".to_vec(),
    ];
    fuzz("address", &texts, 8, |bytes| {
        let text = String::from_utf8_lossy(bytes);
        if let Ok(address) = text.parse::<Address>() {
            let shown = address.to_string();
            assert!(
                shown == text || text.to_lowercase().starts_with("kisi1"),
                "{text} is also written {shown}"
            );
        }
    });
    let words = phrase.words().collect::<Vec<_>>().join(" ");
    fuzz("words", &[words.into_bytes()], 4, |bytes| {
        let text = String::from_utf8_lossy(bytes);
        if let Ok(phrase) = SeedPhrase::parse(&text) {
            let read = phrase.words().collect::<Vec<_>>();
            let typed: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
            assert_eq!(read, typed);
        }
    });

    // Damaged signatures: nothing that differs from what was signed may pass
    let sponsor_key = sponsor.public_key();
    let session = one_session;
    let public = key.public_key();
    let verify = |tx: &Transaction| {
        let known = tx.public_key.is_none().then_some(&public);
        let extended = Extended {
            session: Some(&session),
            sponsor_key: Some(&sponsor_key),
        };
        tx.verify_with(1, known, Some(extended))
    };
    for tx in &txs {
        assert_eq!(verify(tx), Ok(()), "{tx:?}");
    }
    fuzz("malleability", &tx_bytes, 3, |bytes| {
        if let Ok(tx) = Transaction::decode(bytes)
            && verify(&tx).is_ok()
        {
            assert!(
                tx_bytes.iter().any(|known| known == bytes),
                "a second valid form"
            );
        }
    });
    // The list of hints at the end of ML-DSA, byte by byte
    let bytes = &tx_bytes[0];
    for at in bytes.len() - 84..bytes.len() {
        for value in 0..=u8::MAX {
            let mut changed = bytes.clone();
            if changed[at] == value {
                continue;
            }
            changed[at] = value;
            if let Ok(tx) = Transaction::decode(&changed) {
                assert!(verify(&tx).is_err(), "byte {at} = {value}");
            }
        }
    }
}
