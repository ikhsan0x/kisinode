use std::sync::OnceLock;

use anyhow::{Result, anyhow};
use hex_literal::hex;
use jmt::RootHash;
use kisi_core::crypto::{Domain, MlDsa44, SignatureScheme};
use revm::{
    Context, DatabaseCommit, ExecuteEvm, MainBuilder, MainContext,
    context::{
        TxEnv,
        result::{ExecutionResult, Output},
    },
    database::{CacheDB, EmptyDB},
    precompile::{
        EthPrecompileOutput, EthPrecompileResult, Precompile, PrecompileHalt, PrecompileId,
        PrecompileSpecId, Precompiles, call_eth_precompile,
    },
    primitives::{Address, B256, Bytes, KECCAK_EMPTY, TxKind, U256, address, hardfork::SpecId},
    state::AccountInfo,
};

use crate::{StateTree, tree::Changes};

/// Rules every node runs. Part of the genesis, never taken from a default.
const SPEC: SpecId = SpecId::OSAKA;
const CHAIN_ID: u64 = 5_494;

pub const ML_DSA_44_ADDRESS: Address = address!("0000000000000000000000000000000000004b01");
/// Provisional. One verification takes as long as about 35,000 gas of hashing, so
/// a block full of them is no slower than any other full block.
pub const ML_DSA_44_GAS: u64 = 35_000;

const MESSAGE_LEN: usize = 32;

/// Same field order as EIP-8051: message, signature, public key.
pub fn precompile_input(message: &[u8; 32], signature: &[u8], public_key: &[u8]) -> Vec<u8> {
    [message, signature, public_key].concat()
}

fn verify_ml_dsa_44(input: &[u8], gas_limit: u64) -> EthPrecompileResult {
    if gas_limit < ML_DSA_44_GAS {
        return Err(PrecompileHalt::OutOfGas);
    }
    let valid = input.len() == MESSAGE_LEN + MlDsa44::SIGNATURE_LEN + MlDsa44::PUBLIC_KEY_LEN && {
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

fn precompiles() -> &'static Precompiles {
    static PRECOMPILES: OnceLock<Precompiles> = OnceLock::new();
    PRECOMPILES.get_or_init(|| {
        let mut all = Precompiles::new(PrecompileSpecId::from_spec_id(SPEC)).clone();
        all.extend([Precompile::new(
            PrecompileId::custom("ML_DSA_44"),
            ML_DSA_44_ADDRESS,
            |input, gas_limit, reservoir| {
                Ok(call_eth_precompile(
                    verify_ml_dsa_44,
                    input,
                    gas_limit,
                    reservoir,
                ))
            },
        )]);
        all
    })
}

/// A single-node chain: executes blocks and commits them to the state tree.
pub struct Chain {
    db: CacheDB<EmptyDB>,
    pub state: StateTree,
}

pub struct BlockResult {
    pub root: RootHash,
    pub results: Vec<ExecutionResult>,
}

impl Chain {
    pub fn new(balances: &[(Address, U256)]) -> Result<Self> {
        let mut chain = Self {
            db: CacheDB::new(EmptyDB::new()),
            state: StateTree::default(),
        };
        let genesis = balances
            .iter()
            .map(|(address, balance)| {
                let mut account = revm::state::Account::from(AccountInfo {
                    balance: *balance,
                    code_hash: KECCAK_EMPTY,
                    ..Default::default()
                });
                account.mark_touch();
                (*address, account)
            })
            .collect();
        let mut changes = Changes::default();
        changes.record(&genesis);
        chain.db.commit(genesis);
        chain.state.commit(changes)?;
        Ok(chain)
    }

    /// Runs one block. The nonce of every transaction is filled in.
    pub fn run_block(&mut self, txs: impl IntoIterator<Item = TxEnv>) -> Result<BlockResult> {
        let height = self.state.height() + 1;
        let mut changes = Changes::default();
        let mut results = Vec::new();
        for mut tx in txs {
            tx.nonce = self.account(tx.caller).nonce;
            tx.chain_id = Some(CHAIN_ID);
            let mut evm = Context::mainnet()
                .with_db(&mut self.db)
                .modify_cfg_chained(|cfg| {
                    cfg.set_spec_and_mainnet_gas_params(SPEC);
                    cfg.chain_id = CHAIN_ID;
                })
                .modify_block_chained(|block| {
                    block.number = U256::from(height);
                    // Derived from the slot, never from the local clock
                    block.timestamp = U256::from(height * 6);
                    block.gas_limit = 30_000_000;
                })
                .build_mainnet();
            evm.precompiles.precompiles = precompiles();
            let executed = evm.transact(tx).map_err(|e| anyhow!("{e:?}"))?;
            changes.record(&executed.state);
            self.db.commit(executed.state);
            results.push(executed.result);
        }
        let root = self.state.commit(changes)?;
        Ok(BlockResult { root, results })
    }

    pub fn account(&self, address: Address) -> AccountInfo {
        self.db
            .cache
            .accounts
            .get(&address)
            .map(|account| account.info.clone())
            .unwrap_or_default()
    }
}

/// Builds transactions for `contracts/Probe.sol`.
pub mod calls {
    use super::*;

    /// Output of `contracts/build.cjs`.
    const PROBE_HEX: &str = include_str!("../contracts/Probe.hex");

    /// Gas limit of a transaction. Osaka caps it at 2^24 (EIP-7825).
    pub const TX_GAS_LIMIT: u64 = 15_000_000;

    fn tx(caller: Address, kind: TxKind, value: U256, data: Vec<u8>) -> TxEnv {
        TxEnv {
            caller,
            kind,
            value,
            data: data.into(),
            gas_limit: TX_GAS_LIMIT,
            ..Default::default()
        }
    }

    fn call(caller: Address, probe: Address, selector: [u8; 4], args: &[u64]) -> TxEnv {
        let mut data = selector.to_vec();
        for arg in args {
            data.extend(U256::from(*arg).to_be_bytes::<32>());
        }
        tx(caller, TxKind::Call(probe), U256::ZERO, data)
    }

    pub fn deploy(caller: Address) -> TxEnv {
        let code = PROBE_HEX.trim().as_bytes().chunks(2).map(|pair| {
            let pair = std::str::from_utf8(pair).expect("ASCII");
            u8::from_str_radix(pair, 16).expect("hex digits")
        });
        tx(caller, TxKind::Create, U256::ZERO, code.collect())
    }

    pub fn transfer(caller: Address, to: Address, value: U256) -> TxEnv {
        tx(caller, TxKind::Call(to), value, Vec::new())
    }

    pub fn deposit(caller: Address, probe: Address, value: U256) -> TxEnv {
        tx(
            caller,
            TxKind::Call(probe),
            value,
            hex!("d0e30db0").to_vec(),
        )
    }

    pub fn burn(caller: Address, probe: Address, rounds: u64) -> TxEnv {
        call(caller, probe, hex!("42966c68"), &[rounds])
    }

    pub fn fill(caller: Address, probe: Address, start: u64, count: u64) -> TxEnv {
        call(caller, probe, hex!("3c29fc43"), &[start, count])
    }

    pub fn clear(caller: Address, probe: Address, start: u64, count: u64) -> TxEnv {
        call(caller, probe, hex!("41ee903e"), &[start, count])
    }

    pub fn verify(caller: Address, probe: Address, input: &[u8]) -> TxEnv {
        // ABI encoding of one `bytes` argument: offset, length, padded data
        let mut data = hex!("8e760afe").to_vec();
        data.extend(U256::from(32).to_be_bytes::<32>());
        data.extend(U256::from(input.len()).to_be_bytes::<32>());
        data.extend(input);
        data.resize(4 + 64 + input.len().next_multiple_of(32), 0);
        tx(caller, TxKind::Call(probe), U256::ZERO, data)
    }

    /// Address of the contract created by a successful `deploy`.
    pub fn created(result: &ExecutionResult) -> Option<Address> {
        match result {
            ExecutionResult::Success {
                output: Output::Create(_, address),
                ..
            } => *address,
            _ => None,
        }
    }

    /// Decodes a returned `bool`.
    pub fn returned_true(result: &ExecutionResult) -> bool {
        result
            .output()
            .is_some_and(|out| out.len() == 32 && B256::from_slice(out) == B256::with_last_byte(1))
    }
}
