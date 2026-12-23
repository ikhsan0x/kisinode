//! A fixed chain history that every target has to reproduce exactly.

use anyhow::{Context as _, Result, ensure};
use kisi_core::crypto::{Domain, MlDsa44, SignatureScheme, sha3_256};
use revm::primitives::{Address, U256, address, uint};

use crate::{Chain, calls, precompile_input};

pub const ALICE: Address = address!("00000000000000000000000000000000000a11ce");
pub const BOB: Address = address!("0000000000000000000000000000000000000b0b");
/// 1 KISI with 18 decimals, the same as `1 ether` in Solidity.
pub const KISI: U256 = uint!(1_000_000_000_000_000_000_U256);

pub fn genesis() -> Result<Chain> {
    Chain::new(&[(ALICE, KISI * U256::from(1_000))])
}

/// Genesis plus one block that deploys the probe contract.
pub fn deployed() -> Result<(Chain, Address)> {
    let mut chain = genesis()?;
    let block = chain.run_block([calls::deploy(ALICE)])?;
    let probe = calls::created(&block.results[0]).context("deployment failed")?;
    Ok((chain, probe))
}

/// A valid input for the ML-DSA precompile.
pub fn signed_input() -> Vec<u8> {
    let key = MlDsa44::secret_key_from_seed(&[7; 32]);
    let message = sha3_256(&[b"contract message"]);
    let signature = MlDsa44::sign(&key, Domain::Contract, &message, &[0; 32]);
    precompile_input(&message, &signature, &MlDsa44::public_key_bytes(&key))
}

/// Runs the history and returns the state root of every block, as hex.
pub fn roots() -> Result<Vec<String>> {
    let (mut chain, probe) = deployed()?;
    let blocks = [
        vec![
            calls::transfer(ALICE, BOB, KISI * U256::from(5)),
            calls::deposit(BOB, probe, KISI),
        ],
        vec![
            calls::fill(ALICE, probe, 0, 200),
            calls::burn(BOB, probe, 500),
            calls::verify(BOB, probe, &signed_input()),
        ],
        vec![calls::clear(ALICE, probe, 50, 100)],
        // A block without transactions must not change the root
        vec![],
    ];
    for block in blocks {
        for result in chain.run_block(block)?.results {
            ensure!(result.is_success(), "transaction failed: {result:?}");
        }
    }
    (0..=chain.state.height())
        .map(|height| Ok(hex(&chain.state.root(height)?.0)))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a block spends its gas on in the load test.
#[derive(Clone, Copy, Debug)]
pub enum Load {
    /// Arithmetic, memory and hashing.
    Compute,
    /// Writing storage slots that were empty, which also grows the state tree.
    Storage,
}

/// Runs blocks that use close to the planned limit of 30 million gas.
pub struct LoadTest {
    chain: Chain,
    probe: Address,
    load: Load,
    next_slot: u64,
}

impl LoadTest {
    pub fn new(load: Load) -> Result<Self> {
        let (chain, probe) = deployed()?;
        Ok(Self {
            chain,
            probe,
            load,
            next_slot: 0,
        })
    }

    /// Executes and commits one block, and returns the gas it used.
    pub fn run_block(&mut self) -> Result<u64> {
        // One transaction may use at most 2^24 gas, so it takes two
        let txs = [ALICE, BOB].map(|caller| match self.load {
            Load::Compute => calls::burn(caller, self.probe, 120_000),
            Load::Storage => {
                let start = self.next_slot;
                self.next_slot += 650;
                calls::fill(caller, self.probe, start, 650)
            }
        });
        let block = self.chain.run_block(txs)?;
        for result in &block.results {
            ensure!(result.is_success(), "transaction failed: {result:?}");
        }
        Ok(block
            .results
            .iter()
            .map(|result| result.tx_gas_used())
            .sum())
    }
}
