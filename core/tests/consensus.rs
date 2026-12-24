//! Runs natively and on wasm32.

use kisi_core::{
    ValidatorSet,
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
    let quorums = [1, 2, 3, 4, 5, 6, 7, 32].map(|count| validators(count).quorum());
    assert_eq!(quorums, [1, 2, 3, 3, 4, 5, 5, 22]);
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
