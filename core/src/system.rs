//! Contracts that every network has at the same address, without anybody having to
//! deploy them. Tools for Ethereum expect the first three. See kips/kip-5.md.

use std::sync::Arc;

use crate::{
    Address,
    crypto::Hash,
    evm::{Code, keccak},
};

/// Deploys contracts to addresses that are known before (EIP-7997). Foundry uses it.
pub const CREATE2_FACTORY: Address = Address::from_bytes([
    0x4e, 0x59, 0xb4, 0x48, 0x47, 0xb3, 0x79, 0x57, 0x85, 0x88, 0x92, 0x0c, 0xa7, 0x8f, 0xbf, 0x26,
    0xc0, 0xb4, 0x95, 0x6c,
]);
/// Multicall3, for many questions in one call.
pub const MULTICALL: Address = Address::from_bytes([
    0xca, 0x11, 0xbd, 0xe0, 0x59, 0x77, 0xb3, 0x63, 0x11, 0x67, 0x02, 0x88, 0x62, 0xbe, 0x2a, 0x17,
    0x39, 0x76, 0xca, 0x11,
]);
/// Ids of the last 8,191 blocks (EIP-2935).
pub const HISTORY: Address = Address::from_bytes([
    0x00, 0x00, 0xf9, 0x08, 0x27, 0xf1, 0xc5, 0x3a, 0x10, 0xcb, 0x7a, 0x02, 0x33, 0x5b, 0x17, 0x53,
    0x20, 0x00, 0x29, 0x35,
]);
/// KISI as a token. The address starts with "KISI" in ASCII.
pub const WRAPPED_KISI: Address = Address::from_bytes([
    0x4b, 0x49, 0x53, 0x49, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x01,
]);
/// Built-in function for random numbers. Its storage holds those of the last blocks.
pub const KISI_RANDOM: Address = {
    let mut bytes = [0; Address::LEN];
    (bytes[18], bytes[19]) = (0x4b, 0x03);
    Address::from_bytes(bytes)
};

/// Blocks in [`HISTORY`].
const HISTORY_LEN: u64 = 8_191;
/// Blocks whose random numbers are known, and that `BLOCKHASH` finds.
pub(crate) const RECENT: u64 = 256;

/// Identical on every network that has them, except for the last one, which is
/// `contracts/src/WrappedKisi.sol`.
const CODES: [(Address, &str); 4] = [
    (
        CREATE2_FACTORY,
        "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe03601600081602082378035828234f58015156039578182fd5b8082525050506014600cf3",
    ),
    (MULTICALL, include_str!("system/multicall3.hex")),
    (
        HISTORY,
        "3373fffffffffffffffffffffffffffffffffffffffe14604657602036036042575f35600143038111604257611fff81430311604257611fff9006545f5260205ff35b5f5ffd5b5f35611fff60014303065500",
    ),
    (WRAPPED_KISI, include_str!("system/wrapped_kisi.hex")),
];

/// All of them with their code.
pub(crate) fn contracts() -> impl Iterator<Item = (Address, Arc<Code>)> {
    CODES.iter().map(|(address, text)| {
        let bytes = unhex(text.trim());
        let hash = keccak(&bytes);
        (*address, Arc::new(Code { hash, bytes }))
    })
}

/// Where [`HISTORY`] keeps the id of a block.
pub(crate) fn history_slot(height: u64) -> Hash {
    word(height % HISTORY_LEN)
}

/// Where [`KISI_RANDOM`] keeps the number of a block.
pub(crate) fn random_slot(height: u64) -> Hash {
    word(height % RECENT)
}

fn word(number: u64) -> Hash {
    let mut word = [0; 32];
    word[24..].copy_from_slice(&number.to_be_bytes());
    word
}

fn unhex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes().chunks(2);
    digits
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("the constants are ASCII");
            u8::from_str_radix(pair, 16).expect("the constants are hexadecimal")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    /// The first three are the same on Ethereum, Base and BNB Chain, and the last one is
    /// ours. Changing one splits the network.
    #[test]
    fn the_code_never_changes() {
        let found: Vec<String> = contracts()
            .map(|(_, code)| code.hash.iter().map(|b| format!("{b:02x}")).collect())
            .collect();
        assert_eq!(
            found,
            [
                "2fa86add0aed31f33a762c9d88e807c475bd51d0f52bd0955754b2608f7e4989",
                "d5c15df687b16f2ff992fc8d767b4216323184a2bbc6ee2f9c398c318e770891",
                "6e49e66782037c0555897870e29fa5e552daf4719552131a0abce779daec0a5d",
                "c6191721264aa71e7cd484b5ac2ab447d4c1ee8e2374a1506a4812d04ae644b5",
            ]
        );
    }
}
