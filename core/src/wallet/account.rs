use crate::{
    Address, Transaction, TransactionBody,
    crypto::{PublicKey, SecretKey},
    wallet::SeedPhrase,
};

/// An account of a wallet, ready to sign.
pub struct Account {
    address: Address,
    key: SecretKey,
}

impl Account {
    /// Account number `index`, with the key it uses after `rotations` changes.
    ///
    /// The address depends on the first key only. A wallet that was restored
    /// from its words finds the current key by trying rotations from 0 upwards
    /// until [`Account::public_key`] matches the one in the ledger.
    pub fn new(phrase: &SeedPhrase, index: u32, rotations: u32) -> Self {
        let first = phrase.key(index, 0);
        let address = Address::from_first_key(&first.public_key());
        let key = match rotations {
            0 => first,
            _ => phrase.key(index, rotations),
        };
        Self { address, key }
    }

    pub fn address(&self) -> Address {
        self.address
    }

    pub fn public_key(&self) -> PublicKey {
        self.key.public_key()
    }

    /// Hands out the key, for signing blocks as a validator.
    pub fn into_key(self) -> SecretKey {
        self.key
    }

    /// Signs a transaction of this account. See [`Transaction::sign`].
    ///
    /// # Panics
    ///
    /// Panics if `body` names another sender. Every node would reject it.
    pub fn sign(&self, body: TransactionBody, first: bool, randomness: &[u8; 32]) -> Transaction {
        assert_eq!(body.sender, self.address, "transaction of another account");
        Transaction::sign(body, &self.key, first, randomness)
    }
}
