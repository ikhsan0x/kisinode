use ml_dsa::{
    B32, EncodedVerifyingKey, Keypair, MlDsa44 as Params, Signature, SigningKey, VerifyingKey,
};

use super::{CryptoError, Domain, SEED_LEN, SignatureScheme};

/// ML-DSA-44 (FIPS 204, NIST category 2), the default signature algorithm.
pub struct MlDsa44;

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
        let context = domain.context();
        // FIPS 204 Algorithm 2: M' = 0x00 || len(ctx) || ctx || M. The zero
        // byte marks "pure" ML-DSA as opposed to the pre-hashed variant
        let prefix = [0, context.len() as u8];
        secret_key
            .expanded_key()
            .sign_internal(&[&prefix, context, message], &B32::from(*randomness))
            .encode()
            .to_vec()
    }

    fn verify(
        public_key: &Self::PublicKey,
        domain: Domain,
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), CryptoError> {
        let signature = Signature::<Params>::try_from(signature)
            .map_err(|_| CryptoError::MalformedSignature)?;
        if public_key.verify_with_context(message, domain.context(), &signature) {
            Ok(())
        } else {
            Err(CryptoError::InvalidSignature)
        }
    }
}
