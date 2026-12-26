//! Signs what a website has asked for, in a window without a node. See kips/kip-7.md.

use kisi_chain::{Fee, Position, sign};
use kisi_core::{
    Amount,
    crypto::Domain,
    session::SessionAction,
    wallet::{Account, SeedPhrase},
};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

use crate::{
    exactly, fail,
    node::{Permissions, action_of_calls},
    wallet,
};

/// What a node says about the next transaction, see `kisi_prepareTransaction`. Prices are
/// in the smallest unit.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prepared {
    chain_id: u64,
    nonce: u64,
    needs_public_key: bool,
    gas: u64,
    max_fee_per_gas: String,
    max_priority_fee_per_gas: String,
}

/// What to do.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Wish {
    /// A list of calls, see `WebNode::send`.
    Calls(serde_json::Value),
    /// Opens a session with keys of the website.
    Open {
        /// Hexadecimal.
        root: String,
        permissions: Permissions,
    },
    Close(u64),
}

/// A transaction from the first account of this wallet, ready to be sent. `prepared` and
/// `wish` are JSON. Needs 32 random bytes.
#[wasm_bindgen(js_name = signWish)]
pub fn sign_wish(
    vault: &[u8],
    password: String,
    prepared: &str,
    wish: &str,
    random: &[u8],
) -> Result<Vec<u8>, JsError> {
    let random = exactly(random)?;
    let prepared: Prepared = serde_json::from_str(prepared).map_err(|_| fail("bad_input"))?;
    let action = action_of(wish)?;
    let units = |text: &str| {
        let units = text.parse().map(Amount::from_units);
        units.map_err(|_| fail("bad_input"))
    };
    let fee = Fee {
        max: units(&prepared.max_fee_per_gas)?,
        tip: units(&prepared.max_priority_fee_per_gas)?,
    };
    let position = Position {
        chain_id: prepared.chain_id,
        nonce: prepared.nonce,
        first: prepared.needs_public_key,
    };
    let account = first_account(vault, password)?;
    let tx = sign(&account, position, action, prepared.gas, fee, &random);
    Ok(tx.encode())
}

/// The same wish in the encoding of the network, to ask a node for its price.
#[wasm_bindgen(js_name = encodeWish)]
pub fn encode_wish(wish: &str) -> Result<Vec<u8>, JsError> {
    Ok(borsh::to_vec(&action_of(wish)?).expect("it fits into memory"))
}

/// Signs 32 bytes for contracts and websites. Nobody can use the signature for a
/// transaction, because its context is another one. The public key follows if `with_key`,
/// because the network does not know it before the first transaction. Needs 32 random
/// bytes.
#[wasm_bindgen(js_name = signHash)]
pub fn sign_hash(
    vault: &[u8],
    password: String,
    hash: &[u8],
    with_key: bool,
    random: &[u8],
) -> Result<Vec<u8>, JsError> {
    let (hash, random): ([u8; 32], _) = (exactly(hash)?, exactly(random)?);
    let key = first_account(vault, password)?.into_key();
    let signature = key.sign(Domain::Contract, &hash, &random);
    // Without the bytes that name their kinds, as contracts expect it
    let mut result = borsh::to_vec(&signature).expect("it fits into memory");
    result.remove(0);
    if with_key {
        let public_key = borsh::to_vec(&key.public_key()).expect("it fits into memory");
        result.extend(&public_key[1..]);
    }
    Ok(result)
}

fn first_account(vault: &[u8], password: String) -> Result<Account, JsError> {
    let phrase: SeedPhrase = wallet::open(vault, password)?;
    Ok(Account::new(&phrase, 0, 0))
}

fn action_of(wish: &str) -> Result<kisi_core::Action, JsError> {
    match serde_json::from_str(wish).map_err(|_| fail("bad_input"))? {
        Wish::Calls(calls) => action_of_calls(&calls.to_string()),
        Wish::Open { root, permissions } => {
            let bytes = kisi_chain::unhex_vec(root.trim_start_matches("0x"));
            let root = bytes.and_then(|bytes| bytes.try_into().ok());
            permissions.open(root.ok_or_else(|| fail("bad_input"))?)
        }
        Wish::Close(number) => Ok(kisi_core::Action::Session(SessionAction::Close { number })),
    }
}
