use ml_dsa::{
    B32, EncodedVerifyingKey, ExpandedSigningKey, Keypair, MlDsa44 as Params, Signature,
    SigningKey, VerifyingKey,
};

use super::{CryptoError, Domain, SEED_LEN, SignatureScheme};

/// ML-DSA-44 (FIPS 204, NIST category 2), the default signature algorithm.
pub struct MlDsa44;

impl MlDsa44 {
    /// ML-DSA.Sign from FIPS 204. `context` must not exceed 255 bytes.
    pub(super) fn sign_with_context(
        key: &ExpandedSigningKey<Params>,
        context: &[u8],
        message: &[u8],
        randomness: &[u8; 32],
    ) -> Vec<u8> {
        let context_len = u8::try_from(context.len()).expect("contexts are short constants");
        // Algorithm 2: M' = 0x00 || len(ctx) || ctx || M. The zero byte marks
        // "pure" ML-DSA as opposed to the pre-hashed variant
        key.sign_internal(
            &[&[0, context_len], context, message],
            &B32::from(*randomness),
        )
        .encode()
        .to_vec()
    }

    /// ML-DSA.Verify from FIPS 204.
    pub(super) fn verify_with_context(
        key: &VerifyingKey<Params>,
        context: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), CryptoError> {
        let signature = Signature::<Params>::try_from(signature)
            .map_err(|_| CryptoError::MalformedSignature)?;
        if key.verify_with_context(message, context, &signature) {
            Ok(())
        } else {
            Err(CryptoError::InvalidSignature)
        }
    }
}

impl SignatureScheme for MlDsa44 {
    const SIG_TYPE: u8 = 1;
    const PUBLIC_KEY_LEN: usize = 1312;
    const SIGNATURE_LEN: usize = 2420;

    type SecretKey = SigningKey<Params>;
    type PublicKey = VerifyingKey<Params>;

    fn secret_key_from_seed(seed: &[u8; SEED_LEN]) -> Self::SecretKey {
        SigningKey::from_seed(&B32::from(*seed))
    }

    fn public_key_bytes(secret_key: &Self::SecretKey) -> Vec<u8> {
        secret_key.verifying_key().encode().to_vec()
    }

    fn parse_public_key(bytes: &[u8]) -> Result<Self::PublicKey, CryptoError> {
        let encoded = EncodedVerifyingKey::<Params>::try_from(bytes)
            .map_err(|_| CryptoError::MalformedPublicKey)?;
        Ok(VerifyingKey::decode(&encoded))
    }

    fn sign(
        secret_key: &Self::SecretKey,
        domain: Domain,
        message: &[u8],
        randomness: &[u8; 32],
    ) -> Vec<u8> {
        Self::sign_with_context(
            secret_key.expanded_key(),
            domain.context(),
            message,
            randomness,
        )
    }

    fn verify(
        public_key: &Self::PublicKey,
        domain: Domain,
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), CryptoError> {
        Self::verify_with_context(public_key, domain.context(), message, signature)
    }
}
