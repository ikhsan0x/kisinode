//! Runs natively and on wasm32.

use kisi_core::{
    ValidatorSet, Weights,
    consensus::{Ballot, Certificate, Proposal, Vote, VoteError, VoteKind},
    crypto::{Hash, SecretKey, sha3_256},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const NETWORK: Hash = [7; 32];
const BLOCK: Hash = [9; 32];

fn key(number: u16) -> SecretKey {
    SecretKey::ml_dsa_44(&[number as u8 + 1; 32])
}

fn validators(count: u16) -> ValidatorSet {
    let keys: Vec<_> = (0..count).map(|number| key(number).public_key()).collect();
    keys.into()
}

fn ballot() -> Ballot {
    Ballot {
        height: 5,
        slot: 42,
        block: BLOCK,
    }
}

fn vote(kind: VoteKind, validator: u16) -> Vote {
    let signer = (validator, &key(validator));
    Vote::sign(kind, ballot(), &NETWORK, signer, &[0; 32])
}

fn certificate(kind: VoteKind, signers: &[u16]) -> Certificate {
    let signatures = signers.iter().map(|n| (*n, vote(kind, *n).signature));
    Certificate {
        slot: 42,
        signatures: signatures.collect(),
    }
}

#[test]
fn more_than_two_thirds_decide() {
    let quorums = [1, 2, 3, 4, 5, 6, 7, 32].map(|count| {
        let weights = Weights::from(vec![1; count]);
        weights.majority(0..count as u16).unwrap().len()
    });
    assert_eq!(quorums, [1, 2, 3, 3, 4, 5, 5, 22]);
}

/// Compares with trying out every subset.
#[test]
fn a_majority_is_never_larger_than_necessary() {
    for weights in [
        vec![1, 1, 1, 1],
        vec![5, 1, 1, 1, 1],
        vec![225_000, 225_000, 225_000, 225_000, 10_100, 1_000, 1_000],
        vec![u64::MAX, u64::MAX, u64::MAX, 1],
        vec![7],
    ] {
        let count = weights.len() as u16;
        let total: u128 = weights.iter().map(|w| u128::from(*w)).sum();
        let set = Weights::from(weights.clone());
        for subset in 0u32..1 << count {
            let members = (0..count).filter(|n| subset & (1 << n) != 0);
            let weight = |numbers: &mut dyn Iterator<Item = u16>| -> u128 {
                numbers.map(|n| u128::from(weights[usize::from(n)])).sum()
            };
            let decides = |weight: u128| weight * 3 > total * 2;
            let enough = decides(weight(&mut members.clone()));
            let exact = enough
                && members.clone().all(|left_out| {
                    !decides(weight(&mut members.clone().filter(|n| *n != left_out)))
                });
            assert_eq!(set.is_exact_majority(members.clone()), exact);
            let chosen = set.majority(members.clone());
            assert_eq!(chosen.is_some(), enough);
            if let Some(chosen) = chosen {
                assert!(set.is_exact_majority(chosen.iter().copied()));
                assert!(chosen.iter().all(|n| members.clone().any(|m| m == *n)));
            }
        }
    }
}

#[test]
fn elected_validators_propose_as_often_as_their_stake_says() {
    let keys = (0..4).map(|number| key(number).public_key());
    let members: Vec<_> = keys.zip([100, 300, 550, 50]).collect();
    let set = ValidatorSet::elected(members.clone(), [1; 32]);
    let mut turns = [0; 4];
    (0..10_000).for_each(|slot| turns[usize::from(set.proposer(slot))] += 1);
    for (turns, expected) in turns.into_iter().zip([1_000i32, 3_000, 5_500, 500]) {
        assert!((turns - expected).abs() < 200, "{turns} of {expected}");
    }
    // Nobody can know the order before the election is over
    let other = ValidatorSet::elected(members.clone(), [2; 32]);
    assert_ne!(set.root(), other.root());
    let same = (0..100).filter(|slot| set.proposer(*slot) == other.proposer(*slot));
    assert!(same.count() < 60);

    // Everybody has to agree on these
    let first: Vec<_> = (0..12).map(|slot| set.proposer(slot)).collect();
    assert_eq!(first, [2, 1, 2, 2, 1, 3, 2, 1, 2, 2, 3, 2]);
    let root = set.root().map(|byte| format!("{byte:02x}")).concat();
    assert_eq!(
        root,
        "050f4c97aaf718e56b57710287c54b336f83572aa5fb188a7538c5c739f56916"
    );
    let mut heavier = members;
    heavier[0].1 += 1;
    assert_ne!(ValidatorSet::elected(heavier, [1; 32]).root(), set.root());
}

/// One heavy vote is worth as much as several light ones.
#[test]
fn weights_decide_about_certificates() {
    let keys = (0..4).map(|number| key(number).public_key());
    let set = ValidatorSet::elected(keys.zip([5, 1, 1, 1]).collect(), [1; 32]);
    let kind = VoteKind::Precommit;
    let check = |signers: &[u16]| {
        let certificate = certificate(kind, signers);
        certificate.verify(kind, (5, BLOCK), &NETWORK, &set)
    };
    assert_eq!(check(&[0, 2]), Ok(()));
    assert_eq!(check(&[0, 3]), Ok(()));
    let wrong = Err(VoteError::WrongSignatures);
    // Too little, although three of four sign, and more than necessary
    assert_eq!(check(&[1, 2, 3]), wrong);
    assert_eq!(check(&[0]), wrong);
    assert_eq!(check(&[0, 1, 2]), wrong);
}

#[test]
fn a_vote_counts_only_for_what_was_signed() {
    let set = validators(4);
    let good = vote(VoteKind::Prevote, 2);
    assert_eq!(good.verify(&NETWORK, &set), Ok(()));
    assert_eq!(
        good.verify(&[8; 32], &set),
        Err(VoteError::InvalidSignature)
    );

    let changes: [&dyn Fn(&mut Vote); 5] = [
        &|v| v.kind = VoteKind::Precommit,
        &|v| v.ballot.height += 1,
        &|v| v.ballot.slot += 1,
        &|v| v.ballot.block[0] ^= 1,
        &|v| v.validator = 1,
    ];
    for change in changes {
        let mut changed = good.clone();
        change(&mut changed);
        let result = changed.verify(&NETWORK, &set);
        assert_eq!(result, Err(VoteError::InvalidSignature));
    }
    let mut stranger = good;
    stranger.validator = 4;
    assert_eq!(
        stranger.verify(&NETWORK, &set),
        Err(VoteError::UnknownValidator)
    );
}

#[test]
fn a_certificate_needs_exactly_the_quorum() {
    let set = validators(4);
    let precommit = VoteKind::Precommit;
    let check =
        |certificate: &Certificate| certificate.verify(precommit, (5, BLOCK), &NETWORK, &set);
    let good = certificate(precommit, &[0, 2, 3]);
    assert_eq!(check(&good), Ok(()));
    assert_eq!(good.signers().collect::<Vec<_>>(), [0, 2, 3]);

    let wrong = Err(VoteError::WrongSignatures);
    assert_eq!(check(&certificate(precommit, &[0, 1])), wrong);
    assert_eq!(check(&certificate(precommit, &[0, 1, 2, 3])), wrong);
    assert_eq!(check(&certificate(precommit, &[0, 1, 1])), wrong);
    assert_eq!(check(&certificate(precommit, &[2, 1, 0])), wrong);
    // Prevotes do not make a block final
    let invalid = Err(VoteError::InvalidSignature);
    assert_eq!(check(&certificate(VoteKind::Prevote, &[0, 1, 2])), invalid);
    let mut other_slot = good.clone();
    other_slot.slot += 1;
    assert_eq!(check(&other_slot), invalid);
    for (height, block) in [(6, BLOCK), (5, [0; 32])] {
        let result = good.verify(precommit, (height, block), &NETWORK, &set);
        assert_eq!(result, invalid);
    }
}

#[test]
fn only_the_validator_whose_turn_it_is_can_propose() {
    let set = validators(4);
    // Slot 42 belongs to validator 2
    let propose = |number, polka| {
        Proposal::sign(ballot(), polka, &NETWORK, &key(number), &[0; 32]).verify(&NETWORK, &set)
    };
    assert_eq!(propose(2, None), Ok(()));
    assert_eq!(propose(1, None), Err(VoteError::InvalidSignature));

    let polka = certificate(VoteKind::Prevote, &[0, 1, 3]);
    assert_eq!(propose(2, Some(polka.clone())), Ok(()));
    let not_prevotes = certificate(VoteKind::Precommit, &[0, 1, 3]);
    assert_eq!(
        propose(2, Some(not_prevotes)),
        Err(VoteError::InvalidSignature)
    );
    // Nobody can add the prevotes to a proposal that did not have them
    let mut changed = Proposal::sign(ballot(), None, &NETWORK, &key(2), &[0; 32]);
    changed.polka = Some(polka);
    assert_eq!(
        changed.verify(&NETWORK, &set),
        Err(VoteError::InvalidSignature)
    );
}

/// A different message on any target would make its votes worthless.
#[test]
fn votes_are_identical_on_every_target() {
    let proposal = Proposal::sign(ballot(), None, &NETWORK, &key(2), &[3; 32]);
    let encoded = borsh::to_vec(&(
        vote(VoteKind::Prevote, 0),
        certificate(VoteKind::Precommit, &[0, 1, 2]),
        proposal,
        validators(4).root(),
    ));
    let digest = sha3_256(&[&encoded.unwrap()]);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "516f454888ce777dfead7b950a0265953c74fa59579005cd1a0c7632604deaef"
    );
}
