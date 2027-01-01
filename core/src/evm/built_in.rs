//! Functions at fixed addresses that contracts can call, called precompiles on
//! Ethereum.
//!
//! Ethereum sets their prices for programs that use fast C libraries. This one uses
//! only Rust, so that browsers compute exactly the same. That is up to 20 times
//! slower for elliptic curves, and one full block of them would keep a browser busy
//! for longer than a slot. So their prices are higher here. Every price has to keep
//! a full block below about 0.1 seconds on a server and 0.7 in a browser, except for
//! plain hashing, which contracts need all the time.
//! `cargo test --release -p kisi-core --test contracts -- --ignored` measures it.
//!
//! Three groups are missing: KZG (0x0a), since there are no blobs, BLS12-381 (0x0b
//! to 0x11) and P-256 (0x100). They are slow and no protection against quantum
//! computers. An upgrade can add them, while taking them away would break contracts.

use std::sync::OnceLock;

use revm::{
    context::{Cfg, ContextTr, JournalTr, LocalContextTr},
    handler::{PrecompileProvider, precompile_output_to_interpreter_result},
    interpreter::{CallInputs, InterpreterResult},
    precompile::{
        EthPrecompileOutput, EthPrecompileResult, Precompile, PrecompileHalt, PrecompileId,
        PrecompileOutput, Precompiles, blake2, bn254, call_eth_precompile, hash, identity, modexp,
        secp256k1, u64_to_address,
    },
    primitives::{Address as EvmAddress, AddressSet, Bytes},
};

use super::{World, from_evm, to_evm};
use crate::{
    Address,
    crypto::{Domain, Hash, MlDsa44, Signature, SignatureScheme},
    system::{self, KISI_RANDOM, KISI_RANDOM_HEIGHT},
};

/// Checks an ML-DSA-44 signature with the context `KISI-v1/contract`. The input is
/// the 32-byte message, the signature and the public key, in the order of EIP-8051.
/// Returns 1 or 0 as 32 bytes.
pub const ML_DSA_44: Address = {
    let mut bytes = [0; Address::LEN];
    (bytes[18], bytes[19]) = (0x4b, 0x01);
    Address::from_bytes(bytes)
};
pub const ML_DSA_44_GAS: u64 = 35_000;

/// Checks that an account of this network has signed, with whatever key it has now. The
/// input is the address in 32 bytes, the 32-byte message and the ML-DSA-44 signature,
/// with the same context as above. Returns 1 or 0 as 32 bytes. Exists from the upgrade
/// with sessions on, like [`KISI_RANDOM`].
pub const ACCOUNT_SIGNATURE: Address = {
    let mut bytes = [0; Address::LEN];
    (bytes[18], bytes[19]) = (0x4b, 0x02);
    Address::from_bytes(bytes)
};
/// The account has to be found first.
const ACCOUNT_SIGNATURE_GAS: u64 = ML_DSA_44_GAS + 2_600;
/// As much as reading a slot of a contract.
const RANDOM_GAS: u64 = 2_100;

// Next to the prices of Ethereum: 3,000, 150, 6,000, 45,000 and 34,000
const RECOVER_GAS: u64 = 60_000;
const ADD_GAS: u64 = 1_000;
const MULTIPLY_GAS: u64 = 30_000;
const PAIRING_GAS: u64 = 200_000;
const PAIRING_POINT_GAS: u64 = 140_000;

/// Whether calling this address runs built-in code.
pub(crate) fn is_built_in(address: Address, is_extended: bool, is_revised: bool) -> bool {
    functions(is_extended, is_revised).contains(&to_evm(address))
}

fn functions(is_extended: bool, is_revised: bool) -> &'static Precompiles {
    static REVISED: OnceLock<Precompiles> = OnceLock::new();
    if !is_revised {
        return before_revised(is_extended);
    }
    REVISED.get_or_init(|| {
        let mut revised = before_revised(true).clone();
        revised.extend([elsewhere("KISI_RANDOM_HEIGHT", KISI_RANDOM_HEIGHT)]);
        revised
    })
}

/// A function that needs the ledger. Only its address counts here, because `BuiltIn`
/// answers itself.
fn elsewhere(name: &'static str, address: Address) -> Precompile {
    Precompile::new(
        PrecompileId::custom(name),
        to_evm(address),
        |_, gas, reservoir| {
            let nothing = |_: &[u8], _| Err(PrecompileHalt::OutOfGas);
            Ok(call_eth_precompile(nothing, &[], gas, reservoir))
        },
    )
}

fn before_revised(is_extended: bool) -> &'static Precompiles {
    static EXTENDED: OnceLock<Precompiles> = OnceLock::new();
    if !is_extended {
        return all();
    }
    EXTENDED.get_or_init(|| {
        let mut extended = all().clone();
        extended.extend([
            Precompile::new(
                PrecompileId::Sha256,
                u64_to_address(2),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| at_twice(hash::sha256_run, input, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            Precompile::new(
                PrecompileId::Ripemd160,
                u64_to_address(3),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| at_twice(hash::ripemd160_run, input, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            Precompile::new(
                PrecompileId::ModExp,
                u64_to_address(5),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| at_twice(modexp::osaka_run, input, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            Precompile::new(
                PrecompileId::Blake2F,
                u64_to_address(9),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| at_twice(blake2::run, input, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            elsewhere("ACCOUNT_SIGNATURE", ACCOUNT_SIGNATURE),
            elsewhere("KISI_RANDOM", KISI_RANDOM),
        ]);
        extended
    })
}

fn all() -> &'static Precompiles {
    static ALL: OnceLock<Precompiles> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = Precompiles::default();
        all.extend([
            Precompile::new(
                PrecompileId::EcRec,
                u64_to_address(1),
                |input, gas, reservoir| Ok(call_eth_precompile(recover, input, gas, reservoir)),
            ),
            hash::SHA256,
            hash::RIPEMD160,
            identity::FUN,
            modexp::OSAKA,
            Precompile::new(
                PrecompileId::Bn254Add,
                u64_to_address(6),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| bn254::run_add(input, ADD_GAS, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            Precompile::new(
                PrecompileId::Bn254Mul,
                u64_to_address(7),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| bn254::run_mul(input, MULTIPLY_GAS, gas);
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            Precompile::new(
                PrecompileId::Bn254Pairing,
                u64_to_address(8),
                |input, gas, reservoir| {
                    let run = |input: &[u8], gas| {
                        bn254::run_pair(input, PAIRING_POINT_GAS, PAIRING_GAS, gas)
                    };
                    Ok(call_eth_precompile(run, input, gas, reservoir))
                },
            ),
            blake2::FUN,
            Precompile::new(
                PrecompileId::custom("ML_DSA_44"),
                to_evm(ML_DSA_44),
                |input, gas, reservoir| {
                    Ok(call_eth_precompile(verify_ml_dsa_44, input, gas, reservoir))
                },
            ),
        ]);
        all
    })
}

/// The same function for twice its price. These were the slowest ones for their gas, and
/// blocks have had room for twice as much of it since then. See kips/kip-6.md.
fn at_twice(
    run: impl Fn(&[u8], u64) -> EthPrecompileResult,
    input: &[u8],
    gas_limit: u64,
) -> EthPrecompileResult {
    let output = run(input, gas_limit / 2)?;
    Ok(EthPrecompileOutput::new(output.gas_used * 2, output.bytes))
}

fn recover(input: &[u8], gas_limit: u64) -> EthPrecompileResult {
    if gas_limit < RECOVER_GAS {
        return Err(PrecompileHalt::OutOfGas);
    }
    let output = secp256k1::ec_recover_run(input, gas_limit)?;
    Ok(EthPrecompileOutput::new(RECOVER_GAS, output.bytes))
}

fn verify_ml_dsa_44(input: &[u8], gas_limit: u64) -> EthPrecompileResult {
    const MESSAGE_LEN: usize = 32;
    const LEN: usize = MESSAGE_LEN + MlDsa44::SIGNATURE_LEN + MlDsa44::PUBLIC_KEY_LEN;
    if gas_limit < ML_DSA_44_GAS {
        return Err(PrecompileHalt::OutOfGas);
    }
    let valid = input.len() == LEN && {
        let (message, rest) = input.split_at(MESSAGE_LEN);
        let (signature, public_key) = rest.split_at(MlDsa44::SIGNATURE_LEN);
        MlDsa44::parse_public_key(public_key)
            .and_then(|key| MlDsa44::verify(&key, Domain::Contract, message, signature))
            .is_ok()
    };
    let mut output = [0; 32];
    output[31] = u8::from(valid);
    Ok(EthPrecompileOutput::new(
        ML_DSA_44_GAS,
        Bytes::copy_from_slice(&output),
    ))
}

/// Like the provider of `revm`, but only with the functions above.
pub(super) struct BuiltIn<'a, W> {
    pub world: &'a W,
    /// Of the block that is being built.
    pub height: u64,
    pub is_extended: bool,
    /// Whether the rules of KIP-20 apply.
    pub is_revised: bool,
}

impl<W: World> BuiltIn<'_, W> {
    /// Runs a function that needs the ledger. `None` for any other one.
    /// Fails only if the storage does.
    fn ask(
        &self,
        address: Address,
        input: &[u8],
        gas: u64,
    ) -> anyhow::Result<Option<EthPrecompileResult>> {
        let price = match address {
            ACCOUNT_SIGNATURE => ACCOUNT_SIGNATURE_GAS,
            KISI_RANDOM | KISI_RANDOM_HEIGHT => RANDOM_GAS,
            _ => return Ok(None),
        };
        if gas < price {
            return Ok(Some(Err(PrecompileHalt::OutOfGas)));
        }
        let answer = match address {
            ACCOUNT_SIGNATURE => self.check(input)?,
            KISI_RANDOM => self.random(input, system::random_slot)?,
            _ => self.random(input, system::linked_slot)?,
        };
        let answer = Bytes::copy_from_slice(&answer);
        Ok(Some(Ok(EthPrecompileOutput::new(price, answer))))
    }

    fn check(&self, input: &[u8]) -> anyhow::Result<[u8; 32]> {
        const LEN: usize = 2 * 32 + MlDsa44::SIGNATURE_LEN;
        let mut answer = [0; 32];
        if input.len() != LEN || input[..12] != [0; 12] {
            return Ok(answer);
        }
        let (words, signature) = input.split_at(2 * 32);
        let address = words[12..32].try_into().expect("20 bytes");
        let Some(key) = self.world.key(Address::from_bytes(address))? else {
            return Ok(answer);
        };
        let signature = Box::<[u8]>::from(signature).try_into();
        let signature = Signature::MlDsa44(signature.expect("the length was checked"));
        let valid = key.verify(Domain::Contract, &words[32..], &signature);
        answer[31] = u8::from(valid.is_ok());
        Ok(answer)
    }

    /// What is known about the random number of the block with the height in the input.
    /// Zero if it is older than 256 blocks, or does not exist yet.
    fn random(&self, input: &[u8], place: fn(u64) -> Hash) -> anyhow::Result<[u8; 32]> {
        let height = match input.split_at_checked(24) {
            Some((high, low)) if low.len() == 8 && high == [0; 24] => {
                u64::from_be_bytes(low.try_into().expect("8 bytes"))
            }
            _ => return Ok([0; 32]),
        };
        match self.height.checked_sub(height) {
            Some(age) if age < system::RECENT => self.world.storage(KISI_RANDOM, place(height)),
            _ => Ok([0; 32]),
        }
    }
}

impl<CTX: ContextTr, W: World> PrecompileProvider<CTX> for BuiltIn<'_, W> {
    type Output = InterpreterResult;

    fn set_spec(&mut self, _spec: <CTX::Cfg as Cfg>::Spec) -> bool {
        false
    }

    fn run(
        &mut self,
        context: &mut CTX,
        inputs: &CallInputs,
    ) -> Result<Option<InterpreterResult>, String> {
        let address = &inputs.bytecode_address;
        let Some(function) = functions(self.is_extended, self.is_revised).get(address) else {
            return Ok(None);
        };
        let output = {
            let input = inputs.input.as_bytes(context);
            let (gas, reservoir) = (inputs.gas_limit, inputs.reservoir);
            let own = self.ask(from_evm(*address), &input, gas);
            match own.map_err(|error| format!("{error:#}"))? {
                Some(Ok(output)) => Ok(PrecompileOutput::new(
                    output.gas_used,
                    output.bytes,
                    reservoir,
                )),
                Some(Err(halt)) => Ok(PrecompileOutput::halt(halt, reservoir)),
                None => function.execute(&input, gas, reservoir),
            }
        };
        let output = output.map_err(|error| error.to_string())?;
        let reason = output.halt_reason().filter(|reason| !reason.is_oog());
        if let Some(reason) = reason
            && context.journal().depth() == 1
        {
            let reason = reason.to_string();
            context.local_mut().set_precompile_error_context(reason);
        }
        let result = precompile_output_to_interpreter_result(output, inputs.gas_limit);
        Ok(Some(result))
    }

    fn warm_addresses(&self) -> &AddressSet {
        functions(self.is_extended, self.is_revised).addresses_set()
    }

    fn contains(&self, address: &EvmAddress) -> bool {
        functions(self.is_extended, self.is_revised).contains(address)
    }
}
