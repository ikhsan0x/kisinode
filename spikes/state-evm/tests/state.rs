//! Runs natively and on wasm32. See `roots_are_identical_on_every_target`.

use kisi_spike_state_evm::{
    ML_DSA_44_GAS, account_key, calls,
    scenario::{ALICE, BOB, KISI, deployed, genesis, roots, signed_input},
    storage_key,
};
use revm::primitives::U256;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[test]
fn roots_are_identical_on_every_target() {
    let roots = roots().unwrap();
    assert_eq!(roots[4], roots[5], "an empty block changed the state");
    assert_eq!(
        roots,
        [
            "5e1ef29190b04f131033dca8a1ce845a81dd8dd9b114a2f70bb280f52740d098",
            "34e6c9bc6b4fe4e58c7818d64f49d6968c39b051e66726f76dad45e0b1204e91",
            "32e4aef47fece6de0b763004946940b7dfafab4784660b66f224bca33c0099b9",
            "aaaec6bde07e969e78035a824db1391e1a7bbf154ac42f5f3f210cac7cba0e23",
            "cedb8fed0b21ec0ae87a34243a66e1485c46041c05d699034ab5335664283350",
            "cedb8fed0b21ec0ae87a34243a66e1485c46041c05d699034ab5335664283350"
        ]
    );
}

#[test]
fn one_ether_in_solidity_is_one_kisi() {
    let (mut chain, probe) = deployed().unwrap();
    let block = chain
        .run_block([
            calls::deposit(ALICE, probe, KISI),
            calls::deposit(ALICE, probe, KISI - U256::from(1)),
        ])
        .unwrap();
    assert!(block.results[0].is_success());
    assert!(!block.results[1].is_success());
    assert_eq!(chain.account(probe).balance, KISI);
}

#[test]
fn a_contract_can_verify_ml_dsa_44() {
    let (mut chain, probe) = deployed().unwrap();
    let valid = signed_input();
    let mut forged = valid.clone();
    forged[0] ^= 1;
    let mut verify = |input: &[u8]| {
        let block = chain.run_block([calls::verify(BOB, probe, input)]).unwrap();
        assert!(block.results[0].is_success());
        assert!(block.results[0].tx_gas_used() > ML_DSA_44_GAS);
        calls::returned_true(&block.results[0])
    };
    assert!(verify(&valid));
    assert!(!verify(&forged));
    assert!(!verify(&valid[1..]));
    assert!(!verify(&[]));
}

#[test]
fn a_light_node_can_check_balances_with_only_the_root() {
    let mut chain = genesis().unwrap();
    let root = chain
        .run_block([calls::transfer(ALICE, BOB, KISI)])
        .unwrap()
        .root;
    let height = chain.state.height();

    let (value, proof) = chain.state.prove(account_key(BOB), height).unwrap();
    let mut value = value.expect("Bob has an account");
    assert_eq!(value[8..40], KISI.to_be_bytes::<32>());
    assert!(
        proof
            .verify_existence(root, account_key(BOB), &value)
            .is_ok()
    );
    value[39] ^= 1;
    assert!(
        proof
            .verify_existence(root, account_key(BOB), &value)
            .is_err()
    );

    // Absence is provable too, so a server cannot hide an account
    let missing = storage_key(BOB, U256::ZERO);
    let (value, proof) = chain.state.prove(missing, height).unwrap();
    assert_eq!(value, None);
    assert!(proof.verify_nonexistence(root, missing).is_ok());
    let (_, proof) = chain.state.prove(account_key(ALICE), height).unwrap();
    assert!(proof.verify_nonexistence(root, account_key(BOB)).is_err());
}

#[test]
fn cleared_storage_leaves_no_trace_in_the_root() {
    // Same transactions, so nonces match. Only the number of slots differs
    let root = |slots: u64| {
        let (mut chain, probe) = deployed().unwrap();
        chain
            .run_block([calls::fill(ALICE, probe, 0, slots)])
            .unwrap();
        chain
            .run_block([calls::clear(ALICE, probe, 0, slots)])
            .unwrap()
            .root
    };
    assert_eq!(root(40), root(0));
}

#[test]
fn old_versions_can_be_pruned_without_losing_the_latest_state() {
    let (mut chain, probe) = deployed().unwrap();
    for i in 0..20 {
        chain
            .run_block([
                calls::fill(ALICE, probe, i * 10, 10),
                calls::clear(ALICE, probe, i * 10, 5),
            ])
            .unwrap();
    }
    let height = chain.state.height();
    let root = chain.state.root(height).unwrap();
    let before = (
        chain.state.store.node_count(),
        chain.state.store.value_count(),
    );
    chain.state.store.prune(height);
    let after = (
        chain.state.store.node_count(),
        chain.state.store.value_count(),
    );
    assert!(
        after.0 < before.0 / 2 && after.1 < before.1,
        "{before:?} -> {after:?}"
    );

    assert_eq!(chain.state.root(height).unwrap(), root);
    assert!(chain.state.root(height - 1).is_err());
    let key = account_key(probe);
    let (value, proof) = chain.state.prove(key, height).unwrap();
    assert!(proof.verify_existence(root, key, value.unwrap()).is_ok());
    // The pruned tree still accepts new blocks
    chain
        .run_block([calls::fill(ALICE, probe, 500, 10)])
        .unwrap();
}
