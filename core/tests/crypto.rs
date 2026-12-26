//! Checks our ML-DSA wrapper against `fips204`, an independent implementation.
//!
//! The same tests run natively and on wasm32. The digest test pins the exact
//! output, so a target that behaves differently fails instead of forking.

use fips204::ml_dsa_44;
use fips204::traits::{KeyGen, SerDes, Signer, Verifier};
use kisi_core::crypto::{CryptoError, Domain, MlDsa44, SignatureScheme, sha3_256};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Deterministic test data, so failures are reproducible on every target.
fn bytes32(label: &str, index: u32) -> [u8; 32] {
    sha3_256(&[label.as_bytes(), &index.to_le_bytes()])
}

/// Messages of varying length, including the empty one.
fn message(index: u32) -> Vec<u8> {
    bytes32("message", index).repeat(8)[..(index as usize * 7) % 256].to_vec()
}

#[test]
fn sha3_256_matches_the_nist_vectors() {
    let hex = |hash: [u8; 32]| hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(sha3_256(&[])),
        "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
    );
    assert_eq!(
        hex(sha3_256(&[b"a", b"bc"])),
        "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
    );
}

#[test]
fn both_implementations_produce_identical_bytes() {
    for i in 0..16 {
        let (seed, rnd, msg) = (bytes32("seed", i), bytes32("rnd", i), message(i));
        let domain = Domain::ALL[i as usize % Domain::ALL.len()];

        let ours = MlDsa44::secret_key_from_seed(&seed);
        let (their_pk, their_sk) = ml_dsa_44::KG::keygen_from_seed(&seed);
        let our_pk = MlDsa44::public_key_bytes(&ours);
        assert_eq!(our_pk.len(), MlDsa44::PUBLIC_KEY_LEN);
        assert_eq!(our_pk, their_pk.clone().into_bytes());

        let our_sig = MlDsa44::sign(&ours, domain, &msg, &rnd);
        let their_sig = their_sk
            .try_sign_with_seed(&rnd, &msg, domain.context())
            .unwrap();
        assert_eq!(our_sig.len(), MlDsa44::SIGNATURE_LEN);
        assert_eq!(our_sig, their_sig);

        assert!(their_pk.verify(&msg, &their_sig, domain.context()));
        let our_pk = MlDsa44::parse_public_key(&our_pk).unwrap();
        assert_eq!(MlDsa44::verify(&our_pk, domain, &msg, &their_sig), Ok(()));
    }
}

/// Nodes that disagree about one signature fork, so rejecting must match too.
#[test]
fn both_implementations_reject_the_same_corrupted_signatures() {
    let sk = MlDsa44::secret_key_from_seed(&bytes32("seed", 0));
    let pk_bytes = MlDsa44::public_key_bytes(&sk);
    let our_pk = MlDsa44::parse_public_key(&pk_bytes).unwrap();
    let their_pk = ml_dsa_44::PublicKey::try_from_bytes(pk_bytes.try_into().unwrap()).unwrap();
    let domain = Domain::Transaction;
    let signature = MlDsa44::sign(&sk, domain, b"pay", &[0; 32]);

    // The tail holds the hint, whose encoding has the most rules, so cover all
    // of it. Sample the rest
    let hint_start = MlDsa44::SIGNATURE_LEN - 84;
    for position in (0..hint_start)
        .step_by(97)
        .chain(hint_start..MlDsa44::SIGNATURE_LEN)
    {
        for flip in [0x01, 0x80, 0xff] {
            let mut corrupted = signature.clone();
            corrupted[position] ^= flip;
            let ours = MlDsa44::verify(&our_pk, domain, b"pay", &corrupted).is_ok();
            let theirs = their_pk.verify(
                b"pay",
                &corrupted.clone().try_into().unwrap(),
                domain.context(),
            );
            assert_eq!(ours, theirs, "disagreement at byte {position} ^ {flip:#x}");
            assert!(!ours, "accepted a corrupted byte {position} ^ {flip:#x}");
        }
    }
}

#[test]
fn a_signature_is_only_valid_for_its_own_domain_message_and_key() {
    let sk = MlDsa44::secret_key_from_seed(&bytes32("seed", 1));
    let pk = MlDsa44::parse_public_key(&MlDsa44::public_key_bytes(&sk)).unwrap();
    let invalid = Err(CryptoError::InvalidSignature);

    for signed in Domain::ALL {
        let signature = MlDsa44::sign(&sk, signed, b"hello", &[7; 32]);
        for checked in Domain::ALL {
            let expected = if signed == checked { Ok(()) } else { invalid };
            assert_eq!(
                MlDsa44::verify(&pk, checked, b"hello", &signature),
                expected
            );
        }
        assert_eq!(MlDsa44::verify(&pk, signed, b"hellO", &signature), invalid);

        let other = MlDsa44::secret_key_from_seed(&bytes32("seed", 2));
        let other = MlDsa44::parse_public_key(&MlDsa44::public_key_bytes(&other)).unwrap();
        assert_eq!(
            MlDsa44::verify(&other, signed, b"hello", &signature),
            invalid
        );
    }
}

#[test]
fn wrong_lengths_are_malformed_not_a_panic() {
    let sk = MlDsa44::secret_key_from_seed(&[0; 32]);
    let pk = MlDsa44::parse_public_key(&MlDsa44::public_key_bytes(&sk)).unwrap();
    for len in [0, 1, MlDsa44::SIGNATURE_LEN - 1, MlDsa44::SIGNATURE_LEN + 1] {
        assert_eq!(
            MlDsa44::verify(&pk, Domain::Transaction, b"", &vec![0; len]),
            Err(CryptoError::MalformedSignature)
        );
    }
    for len in [0, MlDsa44::PUBLIC_KEY_LEN - 1, MlDsa44::PUBLIC_KEY_LEN + 1] {
        assert!(MlDsa44::parse_public_key(&vec![0; len]).is_err());
    }
}

/// Pins keys and signatures to one digest shared by every target. Made when there were
/// only the first five domains.
#[test]
fn output_is_identical_on_every_target() {
    let mut transcript = Vec::new();
    for i in 0..8 {
        let sk = MlDsa44::secret_key_from_seed(&bytes32("seed", i));
        transcript.extend(MlDsa44::public_key_bytes(&sk));
        for domain in &Domain::ALL[..5] {
            transcript.extend(MlDsa44::sign(&sk, *domain, &message(i), &bytes32("rnd", i)));
        }
    }
    let digest: String = sha3_256(&[&transcript])
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest,
        "20be5f448154603250edc4a894505c9a0a72f45aded8823435e3f4635b882c53"
    );
}
