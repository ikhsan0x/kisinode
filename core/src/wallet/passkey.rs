use zeroize::Zeroizing;

use super::SeedPhrase;
use crate::crypto::tagged_hash;

/// The secret of a passkey: 32 bytes that are the same on every device to which
/// its owner has synchronized it.
///
/// They come from the PRF extension of WebAuthn, which is an HMAC-SHA-256 and so
/// resists quantum computers. The signatures of a passkey do not, and nothing
/// here depends on them.
pub struct PasskeySecret(Zeroizing<[u8; 32]>);

impl PasskeySecret {
    pub fn new(prf_output: &[u8; 32]) -> Self {
        Self(Zeroizing::new(*prf_output))
    }

    /// The words of a wallet that was created with this passkey. They can be
    /// written down like any others, and then work without the passkey.
    pub fn phrase(&self) -> SeedPhrase {
        SeedPhrase::from_entropy(&self.derive("KISI-v1/passkey-phrase"))
    }

    /// Password for a vault that only this passkey opens.
    pub fn vault_password(&self) -> Zeroizing<String> {
        let key = self.derive("KISI-v1/passkey-vault");
        let digits = key.iter().map(|byte| format!("{byte:02x}"));
        Zeroizing::new(digits.collect())
    }

    fn derive(&self, purpose: &str) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(tagged_hash(purpose, &[&*self.0]))
    }
}
