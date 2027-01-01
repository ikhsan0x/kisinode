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

/// Built-in function that tells which numbers of [`KISI_RANDOM`] are new (kips/kip-20.md).
pub const KISI_RANDOM_HEIGHT: Address = {
    let mut bytes = [0; Address::LEN];
    (bytes[18], bytes[19]) = (0x4b, 0x04);
    Address::from_bytes(bytes)
};

/// Payments to many with one signature (kips/kip-13.md).
pub const MULTI_SEND: Address = kisi_address(0x02);
/// Random numbers on request (kips/kip-11.md).
pub const KISI_VRF: Address = kisi_address(0x03);
/// Calls that are paid in advance (kips/kip-12.md).
pub const KISI_SCHEDULER: Address = kisi_address(0x04);
/// Names that end in .kisi (kips/kip-14.md). Slot 0 holds the community pool.
pub const KISI_NAMES: Address = kisi_address(0x05);
/// CreateX, at the same address as on every chain (kips/kip-13.md).
pub const CREATEX: Address = Address::from_bytes([
    0xba, 0x5e, 0xd0, 0x99, 0x63, 0x3d, 0x3b, 0x31, 0x3e, 0x4d, 0x5f, 0x7b, 0xdc, 0x13, 0x05, 0xd3,
    0xc2, 0x8b, 0xa5, 0xed,
]);

/// An address that starts with "KISI" in ASCII, like the one of [`WRAPPED_KISI`].
const fn kisi_address(number: u8) -> Address {
    let mut bytes = [0; Address::LEN];
    (bytes[0], bytes[1], bytes[2], bytes[3]) = (b'K', b'I', b'S', b'I');
    bytes[Address::LEN - 1] = number;
    Address::from_bytes(bytes)
}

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

/// Those of the upgrade with services. CreateX is the code that runs on Ethereum, byte for
/// byte, and the others are compiled from `contracts/src`.
const SERVICE_CODES: [(Address, &str); 5] = [
    (MULTI_SEND, include_str!("system/multi_send.hex")),
    (KISI_VRF, include_str!("system/kisi_vrf.hex")),
    (KISI_SCHEDULER, include_str!("system/kisi_scheduler.hex")),
    (KISI_NAMES, include_str!("system/kisi_names.hex")),
    (CREATEX, include_str!("system/createx.hex")),
];

/// The code that KIP-20 puts in place of the one above, at the same addresses.
const REVISED_CODES: [(Address, &str); 2] = [
    (KISI_VRF, include_str!("system/kisi_vrf_2.hex")),
    (KISI_NAMES, include_str!("system/kisi_names_2.hex")),
];

/// All of the first upgrade with their code.
pub(crate) fn contracts() -> impl Iterator<Item = (Address, Arc<Code>)> {
    load(&CODES)
}

/// All of the upgrade with services with their code.
pub(crate) fn services() -> impl Iterator<Item = (Address, Arc<Code>)> {
    load(&SERVICE_CODES)
}

/// Those that the upgrade with KIP-20 replaces, with their new code.
pub(crate) fn revised() -> impl Iterator<Item = (Address, Arc<Code>)> {
    load(&REVISED_CODES)
}

fn load(codes: &'static [(Address, &str)]) -> impl Iterator<Item = (Address, Arc<Code>)> {
    codes.iter().map(|(address, text)| {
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

/// Where [`KISI_RANDOM`] keeps the newest height until this one whose builder has shown a
/// link. Zero if there is none since the upgrade with KIP-20.
pub(crate) fn linked_slot(height: u64) -> Hash {
    word(RECENT + height % RECENT)
}

/// Where [`KISI_RANDOM`] keeps the number of the newest block with a link.
pub(crate) fn newest_link_slot() -> Hash {
    word(2 * RECENT)
}

/// A number as the word of a contract, in its last bytes.
pub(crate) fn word(number: u64) -> Hash {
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

    fn hashes(contracts: impl Iterator<Item = (Address, Arc<Code>)>) -> Vec<String> {
        contracts
            .map(|(_, code)| code.hash.iter().map(|b| format!("{b:02x}")).collect())
            .collect()
    }

    #[test]
    fn the_code_of_the_services_never_changes() {
        assert_eq!(
            hashes(services()),
            [
                "2357f3288b466dcd7e03d95854115667ee46bd6903bbf0c33b6c7c98edeac063",
                "0968466ebd701ff0a622b276c964407f6c0c19861c1635d8e99c51c2779a6d34",
                "c8f5c0c777798f6b05422a8b8d6767214507a21b422af2e186bed77478f9f9f2",
                "b159fcd470fddd925616754555e2aa47c86799ba572dd937c6694b1bb14b1d37",
                "bd8a7ea8cfca7b4e5f5041d7d4b17bc317c5ce42cfbc42066a00cf26b43eb53f",
            ]
        );
        let addresses: Vec<Address> = services().map(|(address, _)| address).collect();
        assert_eq!(
            addresses,
            [MULTI_SEND, KISI_VRF, KISI_SCHEDULER, KISI_NAMES, CREATEX]
        );
        assert_eq!(&KISI_NAMES.as_bytes()[..4], b"KISI");
        assert_eq!(KISI_NAMES.as_bytes()[19], 5);
    }

    #[test]
    fn the_code_of_kip_20_never_changes() {
        assert_eq!(
            hashes(revised()),
            [
                "edb7b0dfc0cfd406907e4c4c9542f9f31a93e5cac89c9db580991b41ab4e8a95",
                "c5abe61983ab2ca98d039194c522826dd825c8da1395c2403687a6cfe666fafc",
            ]
        );
        let addresses: Vec<Address> = revised().map(|(address, _)| address).collect();
        assert_eq!(addresses, [KISI_VRF, KISI_NAMES]);
    }

    /// The first three are the same on Ethereum, Base and BNB Chain, and the last one is
    /// ours. Changing one splits the network.
    #[test]
    fn the_code_never_changes() {
        assert_eq!(
            hashes(contracts()),
            [
                "2fa86add0aed31f33a762c9d88e807c475bd51d0f52bd0955754b2608f7e4989",
                "d5c15df687b16f2ff992fc8d767b4216323184a2bbc6ee2f9c398c318e770891",
                "6e49e66782037c0555897870e29fa5e552daf4719552131a0abce779daec0a5d",
                "c6191721264aa71e7cd484b5ac2ab447d4c1ee8e2374a1506a4812d04ae644b5",
            ]
        );
    }
}
