//! The keys of a session, for websites. See kips/kip-3.md. Everything else in the SDK is
//! TypeScript.

use kisi_core::{
    Address, Transaction, TransactionBody,
    crypto::{OneTimeKeys, PublicKey},
};
use wasm_bindgen::prelude::*;

/// 256 keys that can sign one transaction each. Making them takes about a second.
#[wasm_bindgen]
pub struct SessionKeys {
    keys: OneTimeKeys,
    account: Address,
    number: u64,
}

#[wasm_bindgen]
impl SessionKeys {
    /// `seed` has 32 random and secret bytes. `account` has 20 bytes, and `number` is the
    /// number of the transaction that will open the session.
    #[wasm_bindgen(constructor)]
    pub fn new(seed: &[u8], account: &[u8], number: f64) -> Result<Self, JsError> {
        let wrong = |_| JsError::new("wrong length");
        let account = Address::from_bytes(account.try_into().map_err(wrong)?);
        let seed = seed.try_into().map_err(wrong)?;
        let number = number as u64;
        Ok(Self {
            keys: OneTimeKeys::new(seed, account.as_bytes(), number),
            account,
            number,
        })
    }

    /// What the wallet has to allow.
    pub fn root(&self) -> Vec<u8> {
        self.keys.root().to_vec()
    }

    /// Signs the encoded body of a transaction with the key that belongs to its number.
    /// Returns its id, which has 32 bytes, followed by the whole transaction.
    ///
    /// **Write down that this key is used for this id before anybody can see the result**,
    /// and never use another one with the same key. Two of them give the key away.
    pub fn sign(&self, body: &[u8]) -> Result<Vec<u8>, JsError> {
        let body: TransactionBody =
            borsh::from_slice(body).map_err(|_| JsError::new("this is not a transaction"))?;
        if body.sender != self.account {
            return Err(JsError::new("the transaction belongs to another account"));
        }
        let mut result = body.id().to_vec();
        let tx = Transaction::sign_in_session(body, &self.keys, self.number);
        let tx = tx.ok_or_else(|| JsError::new("the session has no key for this number"))?;
        result.extend(tx.encode());
        Ok(result)
    }
}

/// The 20 bytes of the address that belongs to the first key of an account, which has
/// 1,312 bytes.
#[wasm_bindgen(js_name = addressOf)]
pub fn address_of(public_key: &[u8]) -> Result<Vec<u8>, JsError> {
    let key = Box::<[u8]>::from(public_key).try_into();
    let key = key.map_err(|_| JsError::new("a public key has 1312 bytes"))?;
    let address = Address::from_first_key(&PublicKey::MlDsa44(key));
    Ok(address.as_bytes().to_vec())
}
