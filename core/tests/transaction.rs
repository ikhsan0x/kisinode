//! Runs natively and on wasm32.

use kisi_core::{
    Action, Address, Amount, AmountError, MAX_TRANSACTION_LEN, Transaction, TransactionBody,
    TransactionError,
    crypto::{CryptoError, sha3_256},
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const CHAIN_ID: u64 = 5_494;

fn account(index: u32, rotations: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, rotations)
}

fn transfer(sender: Address) -> TransactionBody {
    TransactionBody {
        chain_id: CHAIN_ID,
        nonce: 0,
        sender,
        gas_limit: 21_000,
        max_fee_per_gas: Amount::from_units(1_000_000_000),
        max_tip_per_gas: Amount::from_units(1),
        action: Action::Call {
            to: account(1, 0).address(),
            value: "1.5".parse().unwrap(),
            input: Vec::new(),
        },
    }
}

#[test]
fn a_transfer_survives_encoding_and_verifies() {
    let alice = account(0, 0);
    let first = alice.sign(transfer(alice.address()), true, &[0; 32]);
    assert_eq!(first.verify(CHAIN_ID, None), Ok(()));
    assert_eq!(Transaction::decode(&first.encode()), Ok(first.clone()));

    let later = alice.sign(transfer(alice.address()), false, &[0; 32]);
    assert_eq!(later.verify(CHAIN_ID, Some(&alice.public_key())), Ok(()));
    // Checked against a separate Python implementation of the encoding
    let id: String = first.body.id().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        id,
        "66fd2d009ea8a3b2f221cd5d961e9fd11d8a33311c8bce89ccd885b2e5f31d65"
    );
    assert_eq!(later.body.id(), first.body.id());

    // docs/PLAN.md derives the capacity of a block from these sizes
    assert_eq!(later.encode().len(), 2_539);
    assert_eq!(first.encode().len(), 2_539 + 1 + 1_312);
}

/// A different encoding or hash on any target would split the network.
#[test]
fn encoding_is_identical_on_every_target() {
    let alice = account(0, 0);
    let actions = [
        transfer(alice.address()).action,
        Action::Create {
            value: Amount::ZERO,
            init_code: vec![0x60, 0x00],
        },
        Action::RotateKey {
            new_key: account(0, 1).public_key(),
        },
    ];
    let mut transcript = Vec::new();
    for (nonce, action) in (0..).zip(actions) {
        let body = TransactionBody {
            nonce,
            action,
            ..transfer(alice.address())
        };
        transcript.extend(alice.sign(body, nonce == 0, &[9; 32]).encode());
    }
    let digest: String = sha3_256(&[&transcript])
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest,
        "3ef2a8adca2be98ce5fb904ee93b589d6038ad4c266d77d9472b776bc518d09d"
    );
}

#[test]
fn the_public_key_is_present_exactly_when_the_ledger_lacks_it() {
    let (alice, bob) = (account(0, 0), account(1, 0));
    let (alice_key, bob_key) = (alice.public_key(), bob.public_key());
    let with_key = alice.sign(transfer(alice.address()), true, &[0; 32]);
    let without_key = alice.sign(transfer(alice.address()), false, &[0; 32]);

    assert_eq!(
        with_key.verify(CHAIN_ID, Some(&alice_key)),
        Err(TransactionError::RedundantPublicKey)
    );
    assert_eq!(
        without_key.verify(CHAIN_ID, None),
        Err(TransactionError::MissingPublicKey)
    );
    assert_eq!(
        without_key.verify(CHAIN_ID, Some(&bob_key)),
        Err(TransactionError::Signature(CryptoError::InvalidSignature))
    );

    // Bob cannot claim Alice's address, neither with his key nor with hers
    let mut stolen = bob.sign(transfer(bob.address()), true, &[0; 32]);
    stolen.body.sender = alice.address();
    assert_eq!(
        stolen.verify(CHAIN_ID, None),
        Err(TransactionError::WrongPublicKey)
    );
    stolen.public_key = Some(alice_key);
    assert_eq!(
        stolen.verify(CHAIN_ID, None),
        Err(TransactionError::Signature(CryptoError::InvalidSignature))
    );
}

#[test]
fn after_a_rotation_only_the_new_key_works() {
    let (old, new) = (account(0, 0), account(0, 1));
    let known = new.public_key();
    let body = || TransactionBody {
        nonce: 1,
        ..transfer(old.address())
    };
    let sign = |account: &Account| account.sign(body(), false, &[0; 32]);
    assert_eq!(sign(&new).verify(CHAIN_ID, Some(&known)), Ok(()));
    assert!(sign(&old).verify(CHAIN_ID, Some(&known)).is_err());
}

#[test]
fn replays_and_impossible_fees_are_rejected() {
    let alice = account(0, 0);
    let verify = |change: fn(&mut TransactionBody)| {
        let mut body = transfer(alice.address());
        change(&mut body);
        alice.sign(body, true, &[0; 32]).verify(CHAIN_ID, None)
    };
    assert_eq!(verify(|_| ()), Ok(()));
    assert_eq!(
        verify(|body| body.chain_id += 1),
        Err(TransactionError::WrongChain)
    );
    assert_eq!(
        verify(|body| body.max_tip_per_gas = Amount::from_units(1_000_000_001)),
        Err(TransactionError::TipAboveFee)
    );
    assert_eq!(
        verify(|body| body.max_fee_per_gas = Amount::from_units(u128::MAX)),
        Err(TransactionError::CostOverflow)
    );
}

#[test]
fn no_byte_can_be_changed_unnoticed() {
    let alice = account(0, 0);
    let bytes = alice
        .sign(transfer(alice.address()), true, &[0; 32])
        .encode();
    let body_len = borsh_len(&transfer(alice.address()));
    // Every byte of the body and both type tags, then a sample of the rest
    let sample = (body_len + 2..bytes.len()).step_by(41);
    for position in (0..body_len + 2).chain(sample) {
        for flip in [0x01, 0x80] {
            let mut changed = bytes.clone();
            changed[position] ^= flip;
            let accepted =
                Transaction::decode(&changed).is_ok_and(|tx| tx.verify(CHAIN_ID, None).is_ok());
            assert!(!accepted, "byte {position} ^ {flip:#x}");
        }
    }
}

fn borsh_len(body: &TransactionBody) -> usize {
    borsh::to_vec(body).unwrap().len()
}

#[test]
fn malformed_bytes_never_panic() {
    let alice = account(0, 0);
    let bytes = alice
        .sign(transfer(alice.address()), false, &[0; 32])
        .encode();
    let malformed = Err(TransactionError::Malformed);
    for len in 0..bytes.len() {
        assert_eq!(Transaction::decode(&bytes[..len]), malformed);
    }
    assert_eq!(
        Transaction::decode(&[bytes.as_slice(), &[0]].concat()),
        malformed
    );
    // Claims four billion bytes of input without sending them
    let input_len = borsh_len(&transfer(alice.address())) - 4;
    let mut huge = bytes.clone();
    huge[input_len..input_len + 4].fill(0xff);
    assert_eq!(Transaction::decode(&huge), malformed);
    assert_eq!(
        Transaction::decode(&vec![0; MAX_TRANSACTION_LEN + 1]),
        Err(TransactionError::TooLarge)
    );
}

#[test]
fn amounts_are_read_and_written_exactly() {
    for (text, units) in [
        ("0", 0),
        ("1", 10u128.pow(18)),
        ("1.5", 15 * 10u128.pow(17)),
        ("0.000000000000000001", 1),
        ("1000000000", Amount::TOTAL_SUPPLY.units()),
    ] {
        let amount: Amount = text.parse().unwrap();
        assert_eq!(amount.units(), units);
        assert_eq!(amount.to_string(), text);
    }
    let parse = |text: &str| text.parse::<Amount>();
    assert_eq!(parse("007.50").unwrap().to_string(), "7.5");
    for text in [
        "", ".", ".5", "5.", "-1", "+1", "1e3", "1,5", "1.2.3", " 1", "1_000", "٣",
    ] {
        assert_eq!(parse(text), Err(AmountError::NotANumber), "{text:?}");
    }
    assert_eq!(parse("0.0000000000000000001"), Err(AmountError::TooPrecise));
    assert_eq!(
        parse(&format!("1{}", "0".repeat(30))),
        Err(AmountError::TooLarge)
    );
    let max = Amount::from_units(u128::MAX);
    assert_eq!(max.to_string().parse(), Ok(max));
    assert_eq!(max.checked_add(Amount::from_units(1)), None);
    assert_eq!(Amount::ZERO.checked_sub(Amount::from_units(1)), None);
}
