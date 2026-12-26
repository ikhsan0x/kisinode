//! The contracts that every network gets with the upgrade with services, and the calls
//! that each block makes to them before its first transaction. See kips/kip-10.md.

use borsh::{BorshDeserialize, BorshSerialize};

use super::Execution;
use crate::{
    Address, Amount,
    block::Header,
    crypto::{Hash, tagged_hash},
    evm::{self, Call, CallError, Changes, Ran, Receipt, World},
    state::{Account, StateStore},
    system,
};

/// Sender of the automatic calls. It is not an account: nobody has its key, and nothing
/// about it is stored.
pub const SYSTEM_SENDER: Address = Address::from_bytes([
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xfe,
]);
/// Shares of the gas limit of a block, in percent.
const RANDOM_SHARE: u64 = 10;
const SCHEDULER_SHARE: u64 = 15;

/// One call that a block has made by itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct AutomaticCall {
    pub to: Address,
    pub success: bool,
    pub gas_used: u64,
    /// What the contract has paid to the fees of the block.
    pub paid: Amount,
    /// Who else has more KISI afterwards, and how much. Without this, somebody who was
    /// paid by a job would not find out why, because no transaction tells it.
    pub received: Vec<(Address, Amount)>,
}

/// All automatic calls of one block.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Automatic {
    /// One receipt for all of them: the gas added up, the logs in order, and success
    /// only if all have worked. It is part of the block through its results root.
    pub receipt: Receipt,
    pub calls: Vec<AutomaticCall>,
}

impl Automatic {
    /// What all of them have paid to the fees of the block.
    pub fn paid(&self) -> Amount {
        let paid = self.calls.iter().map(|call| call.paid);
        paid.fold(Amount::ZERO, |sum, paid| {
            sum.checked_add(paid).unwrap_or(sum)
        })
    }
}

/// What tools know the receipt of the automatic calls of a block by.
pub fn automatic_id(header: &Header) -> Hash {
    tagged_hash("KISI-v1/automatic", &[&header.id()])
}

/// Whether one of the two contracts wants to be called at `time`. `first_slot` reads
/// slot 0 of a contract.
pub fn is_due(
    first_slot: &impl Fn(Address) -> anyhow::Result<Hash>,
    time: u64,
) -> anyhow::Result<bool> {
    Ok(wants_random(first_slot(system::KISI_VRF)?)
        || wants_scheduler(first_slot(system::KISI_SCHEDULER)?, time))
}

/// Requests wait for random numbers.
fn wants_random(waiting: Hash) -> bool {
    waiting != Hash::default()
}

/// The time of the next job has come. Zero means that there is none.
fn wants_scheduler(next_time: Hash, time: u64) -> bool {
    let (high, low) = next_time.split_at(24);
    let low = u64::from_be_bytes(low.try_into().expect("eight bytes are left"));
    high.iter().all(|byte| *byte == 0) && low != 0 && low <= time
}

impl<S: StateStore> Execution<'_, S> {
    /// Writes the code of the contracts in the first block after the upgrade.
    pub(super) fn install_services(&mut self) -> anyhow::Result<()> {
        for (address, code) in system::services() {
            // Nobody can deploy there, but a second code would break the first one
            if self.code(address)?.is_some() {
                continue;
            }
            let mut account = World::account(self, address)?;
            account.nonce = account.nonce.max(1);
            self.accounts.insert(address, account);
            self.codes.insert(address, code);
        }
        let mut pool = Hash::default();
        pool[12..].copy_from_slice(self.spec.genesis().community_pool.as_bytes());
        self.storage
            .insert((system::KISI_NAMES, Hash::default()), pool);
        Ok(())
    }

    /// Random numbers first, then the scheduler, each only if it is due. `shown` tells
    /// whether the builder has shown a link in this block.
    pub(super) fn call_automatically(&mut self, shown: bool) -> anyhow::Result<()> {
        let elected = if self.validators.is_elected() {
            self.validators.keys().len()
        } else {
            0
        };
        // Appointed validators have nothing to show
        let fresh = shown || elected == 0;
        if wants_random(self.storage(system::KISI_VRF, Hash::default())?) {
            let mut input = evm::keccak(b"run(bool,uint256)")[..4].to_vec();
            input.extend(word(u64::from(fresh)));
            input.extend(word(elected as u64));
            self.call_contract(system::KISI_VRF, RANDOM_SHARE, &input)?;
        }
        let time = self.spec.genesis().slot_time(self.slot);
        if wants_scheduler(self.storage(system::KISI_SCHEDULER, Hash::default())?, time) {
            let input = evm::keccak(b"run()")[..4].to_vec();
            self.call_contract(system::KISI_SCHEDULER, SCHEDULER_SHARE, &input)?;
        }
        Ok(())
    }

    /// One call with a share of the gas limit of the block. A failed one changes nothing,
    /// but its gas counts.
    fn call_contract(&mut self, to: Address, share: u64, input: &[u8]) -> anyhow::Result<()> {
        let gas_limit = self.rules.gas_limit * share / 100;
        let sender = World::account(self, SYSTEM_SENDER)?;
        let call = Call {
            sender: SYSTEM_SENDER,
            nonce: sender.nonce,
            to: Some(to),
            value: Amount::ZERO,
            input,
            gas_limit,
            gas_price: Amount::ZERO,
            intrinsic_gas: 0,
            intrinsic_state_gas: 0,
            // No gas that is only for new data, or `gasleft()` would not tell how much
            // is left
            work_limit: gas_limit,
            unpaid: true,
        };
        let environment = self.environment();
        let ran = evm::run(self, &environment, &call, None).map_err(|error| match error {
            CallError::Rejected(reason) => anyhow::anyhow!("an automatic call failed: {reason}"),
            CallError::Storage(error) => error,
        })?;
        let Ran {
            outcome, changes, ..
        } = ran;
        let success = outcome.receipt.success;
        let mut paid = Amount::ZERO;
        let mut received = Vec::new();
        if success {
            received = self.gains(to, &changes)?;
            self.keep_of_system(changes, sender);
            paid = self.collect(to, &outcome.output)?;
        }
        let gas_used = outcome.receipt.gas_used;
        self.gas_used += gas_used;
        let automatic = self.automatic.get_or_insert_with(|| Automatic {
            receipt: Receipt {
                success: true,
                gas_used: 0,
                logs: Vec::new(),
            },
            calls: Vec::new(),
        });
        automatic.receipt.success &= success;
        automatic.receipt.gas_used += gas_used;
        automatic.receipt.logs.extend(outcome.receipt.logs);
        automatic.calls.push(AutomaticCall {
            to,
            success,
            gas_used,
            paid,
            received,
        });
        Ok(())
    }

    /// Everybody but the called contract who gets KISI from these changes.
    fn gains(&self, called: Address, changes: &Changes) -> anyhow::Result<Vec<(Address, Amount)>> {
        let mut gains = Vec::new();
        for (address, account) in &changes.accounts {
            let before = World::account(self, *address)?.balance;
            let gain = account.balance.checked_sub(before).unwrap_or_default();
            if gain > Amount::ZERO && *address != called {
                gains.push((*address, gain));
            }
        }
        Ok(gains)
    }

    /// Like `keep`, but the sender has not sent anything: its nonce stays, and it is
    /// only written if somebody has paid it during the call.
    fn keep_of_system(&mut self, mut changes: Changes, before: Account) {
        if let Some(account) = changes.accounts.get_mut(&SYSTEM_SENDER) {
            account.nonce = before.nonce;
            if *account == before {
                changes.accounts.remove(&SYSTEM_SENDER);
            }
        }
        self.keep(changes);
    }

    /// Moves what the call has answered from the contract to the fees, as far as the
    /// contract has it.
    fn collect(&mut self, from: Address, answer: &[u8]) -> anyhow::Result<Amount> {
        let Ok(answer) = <[u8; 32]>::try_from(answer) else {
            return Ok(Amount::ZERO);
        };
        let (high, low) = answer.split_at(16);
        let mut account = World::account(self, from)?;
        let earned = if high.iter().all(|byte| *byte == 0) {
            u128::from_be_bytes(low.try_into().expect("sixteen bytes are left"))
        } else {
            u128::MAX
        };
        let earned = Amount::from_units(earned).min(account.balance);
        account.balance = account
            .balance
            .checked_sub(earned)
            .ok_or_else(super::overflow)?;
        self.accounts.insert(from, account);
        self.fees = self.fees.checked_add(earned).ok_or_else(super::overflow)?;
        Ok(earned)
    }
}

fn word(number: u64) -> Hash {
    let mut word = Hash::default();
    word[24..].copy_from_slice(&number.to_be_bytes());
    word
}

/// What the real contracts never do, because their `run` cannot fail and they never
/// answer with more than they have.
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;
    use crate::{
        ChainSpec, Genesis, Rules, Upgrade, crypto::SecretKey, evm::Code, ledger::genesis_block,
        ledger::validators_after, state::MemoryStore,
    };

    fn code(bytes: &[u8]) -> Arc<Code> {
        Arc::new(Code {
            hash: evm::keccak(bytes),
            bytes: bytes.to_vec(),
        })
    }

    #[test]
    fn a_failed_call_changes_nothing_and_no_call_pays_more_than_it_has() {
        let genesis = Genesis {
            chain_id: 1,
            start_time: 0,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![SecretKey::ml_dsa_44(&[1; 32]).public_key()],
            balances: vec![],
            nonces: vec![],
        };
        let upgrade = Upgrade {
            slot: 1,
            contracts: true,
            extended: true,
            services: true,
            ..Upgrade::default()
        };
        let spec = ChainSpec::new(genesis, vec![upgrade]).unwrap();
        let mut store = MemoryStore::default();
        let (parent, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let validators = validators_after(&spec, &parent, &store).unwrap();
        let reveal = super::super::Reveal::Link(Hash::default());
        let mut block = Execution::new(&spec, &parent, &store, 1, validators, reveal).unwrap();
        let held = Amount::from_units(5);
        for contract in [system::KISI_VRF, system::KISI_SCHEDULER] {
            block.credit(contract, held).unwrap();
            let mut waiting = Hash::default();
            waiting[31] = 1;
            block.storage.insert((contract, Hash::default()), waiting);
        }
        // Writes slot 1, then reverts with the largest number there is
        let reverts = code(&[
            0x60, 1, 0x60, 1, 0x55, 0x5f, 0x19, 0x5f, 0x52, 0x60, 0x20, 0x5f, 0xfd,
        ]);
        block.codes.insert(system::KISI_VRF, reverts);
        // Answers with the largest number there is
        let greedy = code(&[0x5f, 0x19, 0x5f, 0x52, 0x60, 0x20, 0x5f, 0xf3]);
        block.codes.insert(system::KISI_SCHEDULER, greedy);
        block.call_automatically(true).unwrap();

        let automatic = block.automatic.clone().unwrap();
        let [failed, paid] = &automatic.calls[..] else {
            panic!("{automatic:?}");
        };
        assert!(!failed.success && paid.success && !automatic.receipt.success);
        assert_eq!((failed.paid, paid.paid), (Amount::ZERO, held));
        assert!(failed.gas_used > 0);
        assert_eq!(block.gas_used, failed.gas_used + paid.gas_used);
        assert_eq!(block.fees, held);
        let slot_one = word(1);
        assert_eq!(
            block.storage(system::KISI_VRF, slot_one).unwrap(),
            Hash::default()
        );
        let balance = |contract| World::account(&block, contract).unwrap().balance;
        assert_eq!(balance(system::KISI_VRF), held);
        assert_eq!(balance(system::KISI_SCHEDULER), Amount::ZERO);
        assert_eq!(
            World::account(&block, SYSTEM_SENDER).unwrap(),
            Account::default()
        );
        assert!(!block.accounts.contains_key(&SYSTEM_SENDER));
    }
}
