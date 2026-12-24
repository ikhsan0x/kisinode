//! Official test vectors. See core/testdata/README.md for their origin.

use ml_dsa::{ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa44 as Params};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};

use super::{MlDsa44, SignatureScheme};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Bytes written as hexadecimal in JSON.
#[derive(Default)]
struct Hex(Vec<u8>);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(text.get(i..i + 2).unwrap_or("?"), 16))
            .collect::<Result<_, _>>()
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

impl Hex {
    /// The bytes as an array, or `None` if the length differs.
    fn array<const N: usize>(&self) -> Option<[u8; N]> {
        self.0.as_slice().try_into().ok()
    }
}

fn load<T: DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).unwrap()
}

fn verifies(key: &Hex, context: &Hex, message: &Hex, signature: &Hex) -> bool {
    MlDsa44::parse_public_key(&key.0)
        .and_then(|key| MlDsa44::verify_with_context(&key, &context.0, &message.0, &signature.0))
        .is_ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Acvp {
    key_gen: Vec<KeyGen>,
    sig_gen: Vec<SigGen>,
    sig_ver: Vec<SigVer>,
}

#[derive(Deserialize)]
struct KeyGen {
    seed: Hex,
    pk: Hex,
}

#[derive(Deserialize)]
struct SigGen {
    sk: Hex,
    message: Hex,
    context: Hex,
    /// Absent for deterministic signatures, which use zeros.
    rnd: Option<Hex>,
    signature: Hex,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SigVer {
    tc_id: u32,
    pk: Hex,
    message: Hex,
    context: Hex,
    signature: Hex,
    test_passed: bool,
    reason: String,
}

#[test]
fn nist_acvp() {
    let vectors: Acvp = load(include_str!("../../testdata/acvp-ml-dsa-44.json"));
    assert_eq!(
        (
            vectors.key_gen.len(),
            vectors.sig_gen.len(),
            vectors.sig_ver.len()
        ),
        (25, 30, 15)
    );

    for case in &vectors.key_gen {
        let key = MlDsa44::secret_key_from_seed(&case.seed.array().unwrap());
        assert_eq!(MlDsa44::public_key_bytes(&key), case.pk.0);
    }
    for case in &vectors.sig_gen {
        let encoded = ExpandedSigningKeyBytes::<Params>::try_from(&case.sk.0[..]).unwrap();
        // NIST only publishes expanded keys here. Our own code always uses seeds
        #[allow(deprecated)]
        let key = ExpandedSigningKey::<Params>::from_expanded(&encoded);
        let randomness = case
            .rnd
            .as_ref()
            .map_or([0; 32], |rnd| rnd.array().unwrap());
        let signature =
            MlDsa44::sign_with_context(&key, &case.context.0, &case.message.0, &randomness);
        assert_eq!(signature, case.signature.0);
    }
    for case in &vectors.sig_ver {
        assert_eq!(
            verifies(&case.pk, &case.context, &case.message, &case.signature),
            case.test_passed,
            "test {}: {}",
            case.tc_id,
            case.reason
        );
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Wycheproof<G> {
    test_groups: Vec<G>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerifyGroup {
    public_key: Hex,
    tests: Vec<WycheproofCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignGroup {
    private_seed: Hex,
    tests: Vec<WycheproofCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WycheproofCase {
    tc_id: u32,
    comment: String,
    /// Absent when the case only exercises an internal interface.
    msg: Option<Hex>,
    #[serde(default)]
    ctx: Hex,
    rnd: Option<Hex>,
    #[serde(default)]
    sig: Hex,
    result: String,
}

#[test]
fn wycheproof_verify() {
    let vectors: Wycheproof<VerifyGroup> = load(include_str!(
        "../../testdata/wycheproof-mldsa_44_verify_test.json"
    ));
    let mut checked = 0;
    for group in &vectors.test_groups {
        for case in &group.tests {
            let message = case.msg.as_ref().unwrap();
            assert_eq!(
                verifies(&group.public_key, &case.ctx, message, &case.sig),
                case.result == "valid",
                "test {}: {}",
                case.tc_id,
                case.comment
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 180);
}

#[test]
fn wycheproof_sign() {
    let vectors: Wycheproof<SignGroup> = load(include_str!(
        "../../testdata/wycheproof-mldsa_44_sign_seed_test.json"
    ));
    let (mut signed, mut not_applicable) = (0, 0);
    for group in &vectors.test_groups {
        for case in &group.tests {
            // Our types already rule out seeds of another length and contexts
            // that are too long, and we never sign a precomputed hash
            let (Some(seed), Some(message)) = (group.private_seed.array(), &case.msg) else {
                not_applicable += 1;
                continue;
            };
            if case.ctx.0.len() > 255 {
                not_applicable += 1;
                continue;
            }
            assert_eq!(case.result, "valid");
            let key = MlDsa44::secret_key_from_seed(&seed);
            let randomness = case
                .rnd
                .as_ref()
                .map_or([0; 32], |rnd| rnd.array().unwrap());
            let signature = MlDsa44::sign_with_context(
                key.expanded_key(),
                &case.ctx.0,
                &message.0,
                &randomness,
            );
            assert_eq!(
                signature, case.sig.0,
                "test {}: {}",
                case.tc_id, case.comment
            );
            signed += 1;
        }
    }
    assert_eq!((signed, not_applicable), (74, 12));
}
