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
        Precompiles, blake2, bn254, call_eth_precompile, hash, identity, modexp, secp256k1,
        u64_to_address,
    },
    primitives::{Address as EvmAddress, AddressSet, Bytes},
};

use super::to_evm;
use crate::{
    Address,
    crypto::{Domain, MlDsa44, SignatureScheme},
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

// Next to the prices of Ethereum: 3,000, 150, 6,000, 45,000 and 34,000
const RECOVER_GAS: u64 = 60_000;
const ADD_GAS: u64 = 1_000;
const MULTIPLY_GAS: u64 = 30_000;
const PAIRING_GAS: u64 = 200_000;
const PAIRING_POINT_GAS: u64 = 140_000;

/// Whether calling this address runs built-in code.
pub(crate) fn is_built_in(address: Address) -> bool {
    all().contains(&to_evm(address))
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
pub(super) struct BuiltIn;

impl<CTX: ContextTr> PrecompileProvider<CTX> for BuiltIn {
    type Output = InterpreterResult;

    fn set_spec(&mut self, _spec: <CTX::Cfg as Cfg>::Spec) -> bool {
        false
    }

    fn run(
        &mut self,
        context: &mut CTX,
        inputs: &CallInputs,
    ) -> Result<Option<InterpreterResult>, String> {
        let Some(function) = all().get(&inputs.bytecode_address) else {
            return Ok(None);
        };
        let output = {
            let input = inputs.input.as_bytes(context);
            function.execute(&input, inputs.gas_limit, inputs.reservoir)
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
        all().addresses_set()
    }

    fn contains(&self, address: &EvmAddress) -> bool {
        all().contains(address)
    }
}
