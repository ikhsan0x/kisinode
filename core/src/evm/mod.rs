//! Runs contracts, with `revm` and the rules of Ethereum's Osaka upgrade.
//!
//! Three things differ from Ethereum. Gas for the bytes of a transaction follows
//! [`crate::Rules::gas_per_byte`]. Fees are not burned, but split like those of
//! any other transaction. And the built-in functions (precompiles) differ, see
//! [`built_in`]. Section 6 of docs/PLAN.md tells what contracts can rely on.

mod built_in;
mod trace;

use std::{collections::BTreeMap, fmt, marker::PhantomData, sync::Arc};

use anyhow::Context as _;
use borsh::{BorshDeserialize, BorshSerialize};
/// Large numbers, which the stakes need too.
pub(crate) use revm::primitives::U256;
use revm::{
    Context, MainContext,
    bytecode::Bytecode,
    context::{ContextTr, Evm, JournalTr, TxEnv, result::ExecutionResult, result::HaltReason},
    context_interface::cfg::gas_params::GasId,
    context_interface::result::{EVMError, InvalidTransaction as RevmInvalid},
    database_interface::{DBErrorMarker, Database},
    handler::{
        EthFrame, EvmTr, EvmTrError, FrameResult, FrameTr, Handler, instructions::EthInstructions,
        validation,
    },
    inspector::{Inspector, InspectorEvmTr, InspectorHandler},
    interpreter::{InitialAndFloorGas, interpreter::EthInterpreter, interpreter_action::FrameInit},
    primitives::{self as evm, B256, Bytes, KECCAK_EMPTY, TxKind, hardfork::SpecId, keccak256},
    state::{AccountInfo, EvmState},
};

use crate::{
    Address, Amount,
    crypto::{Hash, PublicKey, tagged_hash},
    state::Account,
    system,
};
use built_in::BuiltIn;

pub(crate) use built_in::is_built_in;
pub use built_in::{ACCOUNT_SIGNATURE, ML_DSA_44, ML_DSA_44_GAS};
pub use trace::{CallKind, Trace, Tracer};

/// Never taken from a default, since a new version of `revm` may change that.
const SPEC: SpecId = SpecId::OSAKA;

/// Most gas that one contract call can use (EIP-7825).
pub const MAX_CALL_GAS: u64 = 1 << 24;
/// Gas for every byte that all nodes have to keep for good, from the upgrade with
/// sessions on. See kips/kip-6.md for how these prices were found.
pub const STATE_BYTE_GAS: u64 = 1_000;
/// A new slot of a contract takes about 220 bytes, tree included.
const NEW_SLOT_GAS: u64 = 220 * STATE_BYTE_GAS;
/// A new account takes about 250.
pub const NEW_ACCOUNT_GAS: u64 = 250 * STATE_BYTE_GAS;
/// Changing a slot rewrites a part of the tree, which costs browsers the most time.
/// 2,900 on Ethereum.
const CHANGE_SLOT_GAS: u64 = 7_900;
/// For every byte and topic of an event, which servers keep. 8 and 375 on Ethereum.
const LOG_BYTE_GAS: u64 = 100;
const LOG_TOPIC_GAS: u64 = 32 * LOG_BYTE_GAS;
/// Twice as much as on Ethereum, because hashing long texts takes the most time for its
/// gas.
const HASH_WORD_GAS: u64 = 12;

/// Largest code that creates a contract (EIP-3860).
pub const MAX_INIT_CODE_LEN: usize = 49_152;

/// Enough for every error message, while a contract can return megabytes.
pub const MAX_KEPT_OUTPUT: usize = 1_024;

/// Something that a contract has announced.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Log {
    pub address: Address,
    pub topics: Vec<Hash>,
    pub data: Vec<u8>,
}

/// What a transaction did. Part of the block, through its results root.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Receipt {
    /// A failed one still pays for its gas, but has no other effect.
    pub success: bool,
    pub gas_used: u64,
    pub logs: Vec<Log>,
}

impl Receipt {
    pub fn hash(&self) -> Hash {
        let encoded = borsh::to_vec(self).expect("writing to a Vec cannot fail");
        tagged_hash("KISI-v1/result", &[&encoded])
    }
}

/// A receipt and what else is worth knowing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Outcome {
    pub receipt: Receipt,
    /// What the contract returned, or why it failed. Empty for a new contract. Only
    /// the first [`MAX_KEPT_OUTPUT`] bytes, if this belongs to a block.
    pub output: Vec<u8>,
    /// Address of the new contract, if there is one.
    pub created: Option<Address>,
}

impl Outcome {
    /// Of a transaction that ran no code.
    pub fn plain(gas_used: u64) -> Self {
        Self {
            receipt: Receipt {
                success: true,
                gas_used,
                logs: Vec::new(),
            },
            output: Vec::new(),
            created: None,
        }
    }
}

/// Code of a contract with its Keccak-256 hash, which contracts can ask for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Code {
    pub hash: Hash,
    pub bytes: Vec<u8>,
}

/// What contracts can read.
pub(crate) trait World {
    fn account(&self, address: Address) -> anyhow::Result<Account>;
    fn code(&self, address: Address) -> anyhow::Result<Option<Arc<Code>>>;
    fn storage(&self, address: Address, slot: Hash) -> anyhow::Result<Hash>;
    /// Current key of an account, or `None` if it has never sent a transaction.
    fn key(&self, address: Address) -> anyhow::Result<Option<PublicKey>>;
}

/// The block that a call is part of.
pub(crate) struct Environment {
    pub chain_id: u64,
    pub height: u64,
    /// Unix time in seconds.
    pub time: u64,
    pub proposer: Address,
    pub gas_limit: u64,
    pub base_fee: Amount,
    pub parent: Hash,
    /// The random number of this block, from the upgrade on that brought them. New
    /// data has its own price from then on.
    pub random: Option<Hash>,
    /// Whether the rules of KIP-20 apply.
    pub is_revised: bool,
}

pub(crate) struct Call<'a> {
    pub sender: Address,
    pub nonce: u64,
    /// `None` creates a contract with `input` as its code.
    pub to: Option<Address>,
    pub value: Amount,
    pub input: &'a [u8],
    pub gas_limit: u64,
    /// Paid per gas, tip included.
    pub gas_price: Amount,
    /// Gas that is used before the contract starts.
    pub intrinsic_gas: u64,
    /// The same for data that all nodes have to keep.
    pub intrinsic_state_gas: u64,
    /// Most gas for anything but new data. What the limit has above that is only for
    /// new data.
    pub work_limit: u64,
    /// Nobody pays for the gas: a call that a block makes by itself, or one that is only
    /// tried out. Its gas price is zero, although contracts see the base fee of the block.
    pub unpaid: bool,
}

/// What a call did.
pub(crate) struct Ran {
    pub outcome: Outcome,
    pub changes: Changes,
    /// The part of the gas that was not for new data, before refunds.
    pub work: u64,
}

/// New state after a call. The gas is already paid, but nobody has received it.
#[derive(Clone, Default)]
pub(crate) struct Changes {
    pub accounts: BTreeMap<Address, Account>,
    pub codes: BTreeMap<Address, Arc<Code>>,
    /// Zero means that the slot is empty again.
    pub storage: BTreeMap<(Address, Hash), Hash>,
}

#[derive(Debug, thiserror::Error)]
pub enum CallError {
    /// The call can never be part of this block.
    #[error("the EVM rejects the transaction: {0}")]
    Rejected(String),
    #[error(transparent)]
    Storage(anyhow::Error),
}

/// Runs a call. `tracer` writes down what happens inside of it.
pub(crate) fn run(
    world: &impl World,
    environment: &Environment,
    call: &Call<'_>,
    tracer: Option<&mut Tracer>,
) -> Result<Ran, CallError> {
    let tx = TxEnv {
        caller: to_evm(call.sender),
        kind: call
            .to
            .map_or(TxKind::Create, |to| TxKind::Call(to_evm(to))),
        value: U256::from(call.value.units()),
        data: Bytes::copy_from_slice(call.input),
        nonce: call.nonce,
        gas_limit: call.gas_limit,
        // The tip is part of the price already, so this is a legacy transaction
        gas_price: call.gas_price.units(),
        chain_id: Some(environment.chain_id),
        ..Default::default()
    };
    let database = Reader {
        world,
        environment,
        codes: BTreeMap::new(),
    };
    let context = Context::mainnet()
        .with_db(database)
        .modify_cfg_chained(|cfg| {
            cfg.set_spec_and_mainnet_gas_params(SPEC);
            cfg.chain_id = environment.chain_id;
            cfg.tx_gas_limit_cap = Some(call.work_limit);
            if environment.random.is_some() {
                // The way to count it is EIP-8037, but the prices are our own
                cfg.enable_amsterdam_eip8037 = true;
                cfg.gas_params.override_gas(own_prices());
            }
        })
        .modify_block_chained(|block| {
            block.number = U256::from(environment.height);
            block.timestamp = U256::from(environment.time);
            block.beneficiary = to_evm(environment.proposer);
            block.gas_limit = environment.gas_limit;
            // Only informs contracts, because `gas_price` was checked before. A
            // price that does not fit is one that nobody could pay
            block.basefee = environment.base_fee.units().try_into().unwrap_or(u64::MAX);
            // Without real ones, it is known in advance. The documentation warns
            let random = environment.random.unwrap_or(environment.parent);
            block.prevrandao = Some(B256::from(random));
        })
        .with_tx(tx);
    // Not with `build_mainnet`, which would take the built-in functions of Ethereum
    let instructions = EthInstructions::new_mainnet_with_spec(SPEC);
    let built_in = BuiltIn {
        world,
        height: environment.height,
        is_extended: environment.random.is_some(),
        is_revised: environment.is_revised,
    };
    type Ended = Result<ExecutionResult, EVMError<StorageError, RevmInvalid>>;
    let (intrinsic_gas, intrinsic_state_gas) = (call.intrinsic_gas, call.intrinsic_state_gas);
    let (result, state): (Ended, EvmState) = match tracer {
        None => {
            let mut evm: Evm<_, (), _, _, EthFrame> = Evm::new(context, instructions, built_in);
            let mut handler = KisiHandler::new(intrinsic_gas, intrinsic_state_gas, call.unpaid);
            let result = handler.run(&mut evm);
            (result, evm.ctx.journal_mut().finalize())
        }
        Some(tracer) => {
            let mut evm: Evm<_, _, _, _, EthFrame> =
                Evm::new_with_inspector(context, tracer, instructions, built_in);
            let mut handler = KisiHandler::new(intrinsic_gas, intrinsic_state_gas, call.unpaid);
            let result = handler.inspect_run(&mut evm);
            (result, evm.ctx.journal_mut().finalize())
        }
    };
    let result = result.map_err(|error| match error {
        EVMError::Database(StorageError(error)) => CallError::Storage(error),
        // Only a built-in function that could not read the ledger
        EVMError::Custom(error) => CallError::Storage(anyhow::anyhow!(error)),
        // Not a problem of this node: every other one gets the same error
        error => CallError::Rejected(error.to_string()),
    })?;
    let changes = changes_of(state).map_err(CallError::Storage)?;

    let gas_used = result.tx_gas_used();
    let work = result.gas().block_regular_gas_used();
    if makes_money(world, &changes, fee_of(call.gas_price, gas_used)?)
        .map_err(CallError::Storage)?
    {
        return fail_completely(world, call);
    }
    let created = result.created_address().map(from_evm);
    let outcome = match result {
        ExecutionResult::Success { logs, output, .. } => Outcome {
            receipt: Receipt {
                success: true,
                gas_used,
                logs: logs.into_iter().map(convert_log).collect(),
            },
            output: match created {
                Some(_) => Vec::new(),
                None => output.into_data().to_vec(),
            },
            created,
        },
        ExecutionResult::Revert { output, .. } => failure(gas_used, output.to_vec()),
        ExecutionResult::Halt { .. } => failure(gas_used, Vec::new()),
    };
    Ok(Ran {
        outcome,
        changes,
        work,
    })
}

fn fee_of(price: Amount, gas: u64) -> Result<Amount, CallError> {
    let fee = price.checked_mul(gas).context("the fee is too high");
    fee.map_err(CallError::Storage)
}

/// Whether there are more KISI after a call than before. `fee` is paid, but nobody has
/// received it yet. This never happens, as far as we know. But on other chains, a mistake
/// in what belongs to Ethereum's rules has made money out of nothing, and nobody noticed
/// before it was gone. So no mistake in `revm` or around it can do that here. See
/// kips/kip-15.md.
fn makes_money(world: &impl World, changes: &Changes, fee: Amount) -> anyhow::Result<bool> {
    let (mut before, mut after) = (U256::ZERO, U256::from(fee.units()));
    for (address, account) in &changes.accounts {
        before += U256::from(world.account(*address)?.balance.units());
        after += U256::from(account.balance.units());
    }
    Ok(after > before)
}

/// A call that must not have any effect. It pays for all of its gas.
fn fail_completely(world: &impl World, call: &Call<'_>) -> Result<Ran, CallError> {
    let mut sender = world.account(call.sender).map_err(CallError::Storage)?;
    let left = sender
        .balance
        .checked_sub(fee_of(call.gas_price, call.gas_limit)?);
    sender.balance = left
        .context("the sender cannot pay")
        .map_err(CallError::Storage)?;
    sender.nonce += 1;
    let accounts = BTreeMap::from([(call.sender, sender)]);
    Ok(Ran {
        outcome: failure(call.gas_limit, Vec::new()),
        changes: Changes {
            accounts,
            ..Changes::default()
        },
        work: call.gas_limit.min(call.work_limit),
    })
}

/// Everything else costs the same as on Ethereum.
fn own_prices() -> [(GasId, u64); 14] {
    /// Every access already pays this much.
    const ACCESS: u64 = 100;
    let change = CHANGE_SLOT_GAS - ACCESS;
    [
        (GasId::sstore_set_without_load_cost(), change),
        (GasId::sstore_reset_without_cold_load_cost(), change),
        // For slots that get their old value back in the same transaction
        (GasId::sstore_set_refund(), change),
        (GasId::sstore_reset_refund(), change),
        (GasId::sstore_set_state_gas(), NEW_SLOT_GAS),
        (GasId::new_account_cost(), 0),
        (GasId::new_account_cost_for_selfdestruct(), 0),
        (GasId::new_account_state_gas(), NEW_ACCOUNT_GAS),
        (GasId::create_state_gas(), NEW_ACCOUNT_GAS),
        (GasId::code_deposit_cost(), 0),
        (GasId::code_deposit_state_gas(), STATE_BYTE_GAS),
        (GasId::logdata(), LOG_BYTE_GAS),
        (GasId::logtopic(), LOG_TOPIC_GAS),
        (GasId::keccak256_per_word(), HASH_WORD_GAS),
    ]
}

/// The outcome of a transaction that had no effect except for its fee.
pub(crate) fn failure(gas_used: u64, output: Vec<u8>) -> Outcome {
    Outcome {
        receipt: Receipt {
            success: false,
            gas_used,
            logs: Vec::new(),
        },
        output,
        created: None,
    }
}

fn convert_log(log: evm::Log) -> Log {
    Log {
        address: from_evm(log.address),
        topics: log.data.topics().iter().map(|topic| topic.0).collect(),
        data: log.data.data.to_vec(),
    }
}

/// Everything goes into sorted maps, because `revm` returns it in a hash map whose
/// order must never influence the state root.
fn changes_of(state: EvmState) -> anyhow::Result<Changes> {
    let mut changes = Changes::default();
    for (address, account) in state {
        if !account.is_touched() {
            continue;
        }
        let address = from_evm(address);
        // Only possible for a contract that was created in the same transaction, so
        // there is nothing in the storage to remove
        if account.is_selfdestructed() {
            changes.accounts.insert(address, Account::default());
            continue;
        }
        let info = &account.info;
        let balance = u128::try_from(info.balance)
            .map_err(|_| anyhow::anyhow!("a balance exceeds the total supply"))?;
        let new = Account {
            nonce: info.nonce,
            balance: Amount::from_units(balance),
        };
        changes.accounts.insert(address, new);
        if account.is_created()
            && let Some(code) = info.code.as_ref().filter(|code| !code.is_empty())
        {
            let code = Code {
                hash: info.code_hash.0,
                bytes: code.original_byte_slice().to_vec(),
            };
            changes.codes.insert(address, Arc::new(code));
        }
        for (slot, value) in account.storage.iter().filter(|(_, v)| v.is_changed()) {
            let value = value.present_value().to_be_bytes::<32>();
            let slot = slot.to_be_bytes::<32>();
            changes.storage.insert((address, slot), value);
        }
    }
    Ok(changes)
}

/// Lets `revm` read from the ledger.
struct Reader<'a, W> {
    world: &'a W,
    environment: &'a Environment,
    codes: BTreeMap<B256, Bytecode>,
}

/// The storage failed, after which the node has to stop.
#[derive(Debug)]
struct StorageError(anyhow::Error);

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for StorageError {}
impl DBErrorMarker for StorageError {}

impl From<anyhow::Error> for StorageError {
    fn from(error: anyhow::Error) -> Self {
        Self(error)
    }
}

impl<W: World> Database for Reader<'_, W> {
    type Error = StorageError;

    fn basic(&mut self, address: evm::Address) -> Result<Option<AccountInfo>, StorageError> {
        let address = from_evm(address);
        let account = self.world.account(address)?;
        let (code_hash, code) = match self.world.code(address)? {
            Some(code) => {
                let bytes = Bytes::copy_from_slice(&code.bytes);
                let parsed = Bytecode::new_raw_checked(bytes)
                    .map_err(|_| anyhow::anyhow!("the code of {address} is damaged"))?;
                (B256::from(code.hash), parsed)
            }
            None if account == Account::default() => return Ok(None),
            None => (KECCAK_EMPTY, Bytecode::default()),
        };
        self.codes.insert(code_hash, code.clone());
        Ok(Some(AccountInfo {
            balance: U256::from(account.balance.units()),
            nonce: account.nonce,
            code_hash,
            code: Some(code),
            ..Default::default()
        }))
    }

    fn code_by_hash(&mut self, hash: B256) -> Result<Bytecode, StorageError> {
        // Accounts are always loaded together with their code
        Ok(self.codes.get(&hash).cloned().unwrap_or_default())
    }

    fn storage(&mut self, address: evm::Address, slot: U256) -> Result<U256, StorageError> {
        let slot = slot.to_be_bytes::<32>();
        let value = self.world.storage(from_evm(address), slot)?;
        Ok(U256::from_be_bytes(value))
    }

    fn block_hash(&mut self, number: u64) -> Result<B256, StorageError> {
        let Environment { height, parent, .. } = *self.environment;
        if number.checked_add(1) == Some(height) {
            return Ok(B256::from(parent));
        }
        let age = height.checked_sub(number);
        let known = self.environment.random.is_some()
            && age.is_some_and(|age| (1..=system::RECENT).contains(&age));
        // Nodes in browsers forget old blocks, but not the state
        Ok(if known {
            let slot = system::history_slot(number);
            B256::from(self.world.storage(system::HISTORY, slot)?)
        } else {
            B256::ZERO
        })
    }
}

/// The steps of a transaction, as on Ethereum except for gas and fees.
struct KisiHandler<EVM, ERROR, FRAME> {
    intrinsic_gas: u64,
    intrinsic_state_gas: u64,
    unpaid: bool,
    types: PhantomData<(EVM, ERROR, FRAME)>,
}

impl<EVM, ERROR, FRAME> KisiHandler<EVM, ERROR, FRAME> {
    fn new(intrinsic_gas: u64, intrinsic_state_gas: u64, unpaid: bool) -> Self {
        Self {
            intrinsic_gas,
            intrinsic_state_gas,
            unpaid,
            types: PhantomData,
        }
    }
}

impl<EVM, ERROR> InspectorHandler for KisiHandler<EVM, ERROR, EthFrame>
where
    EVM: InspectorEvmTr<
            Context: ContextTr<Journal: JournalTr<State = EvmState>>,
            Frame = EthFrame,
            Inspector: Inspector<<EVM as EvmTr>::Context>,
        >,
    ERROR: EvmTrError<EVM>,
{
    type IT = EthInterpreter;
}

impl<EVM, ERROR, FRAME> Handler for KisiHandler<EVM, ERROR, FRAME>
where
    EVM: EvmTr<Context: ContextTr<Journal: JournalTr<State = EvmState>>, Frame = FRAME>,
    ERROR: EvmTrError<EVM>,
    FRAME: FrameTr<FrameResult = FrameResult, FrameInit = FrameInit>,
{
    type Evm = EVM;
    type Error = ERROR;
    type HaltReason = HaltReason;

    /// Everything that this checks besides the price is right for an unpaid call, because
    /// the callers make sure of it.
    fn validate_env(&self, evm: &mut EVM) -> Result<(), ERROR> {
        if self.unpaid {
            return Ok(());
        }
        validation::validate_env(evm.ctx())
    }

    fn validate_initial_tx_gas(&self, _evm: &mut EVM) -> Result<InitialAndFloorGas, ERROR> {
        Ok(InitialAndFloorGas::new_with_state_gas(
            self.intrinsic_gas,
            self.intrinsic_state_gas,
            0,
        ))
    }

    fn reward_beneficiary(&self, _evm: &mut EVM, _result: &mut FrameResult) -> Result<(), ERROR> {
        // The block pays out all fees at its end
        Ok(())
    }
}

/// Checks a signature of P-256 over `hash`, as the precompile at 0x100 does. Only
/// for what comes from elsewhere, such as passkeys: nothing of Kisinode is signed
/// with it, and nothing may be, see `.cargo/audit.toml`. `signature` is r then s,
/// `point` is x then y.
pub fn verify_p256(hash: &Hash, signature: &[u8; 64], point: &[u8; 64]) -> bool {
    let mut input = [0; 160];
    input[..32].copy_from_slice(hash);
    input[32..96].copy_from_slice(signature);
    input[96..].copy_from_slice(point);
    revm::precompile::secp256r1::verify_impl(&input)
}

/// Keccak-256, the hash function that contracts and their tools use.
pub fn keccak(bytes: &[u8]) -> Hash {
    keccak256(bytes).0
}

/// Where [`Action::Create`](crate::Action::Create) puts a contract.
pub fn address_of_new_contract(sender: Address, nonce: u64) -> Address {
    Address::from_bytes(*to_evm(sender).create(nonce).0)
}

fn to_evm(address: Address) -> evm::Address {
    evm::Address::from(*address.as_bytes())
}

fn from_evm(address: evm::Address) -> Address {
    Address::from_bytes(address.0.0)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use super::*;

    const SENDER: Address = Address::from_bytes([1; 20]);
    const RECEIVER: Address = Address::from_bytes([2; 20]);

    /// The EVM sees `extra` more on the receiver than there is, as if a mistake had made
    /// it. Only the first look is wrong, which is the one of the EVM.
    struct Faulty {
        extra: u128,
        looks: Cell<u32>,
    }

    impl World for Faulty {
        fn account(&self, address: Address) -> anyhow::Result<Account> {
            let mut units = 1_000_000;
            if address == RECEIVER {
                let looks = self.looks.replace(self.looks.get() + 1);
                units = if looks == 0 { 5 + self.extra } else { 5 };
            }
            let balance = Amount::from_units(units);
            Ok(Account { nonce: 7, balance })
        }

        fn code(&self, _: Address) -> anyhow::Result<Option<Arc<Code>>> {
            Ok(None)
        }

        fn storage(&self, _: Address, _: Hash) -> anyhow::Result<Hash> {
            Ok([0; 32])
        }

        fn key(&self, _: Address) -> anyhow::Result<Option<PublicKey>> {
            Ok(None)
        }
    }

    fn pay(extra: u128) -> Ran {
        let world = Faulty {
            extra,
            looks: Cell::new(0),
        };
        let environment = Environment {
            chain_id: 1,
            height: 1,
            time: 1,
            proposer: Address::from_bytes([3; 20]),
            gas_limit: 30_000_000,
            base_fee: Amount::from_units(2),
            parent: [0; 32],
            random: Some([0; 32]),
            is_revised: false,
        };
        let call = Call {
            sender: SENDER,
            nonce: 7,
            to: Some(RECEIVER),
            value: Amount::from_units(10),
            input: &[],
            gas_limit: 30_000,
            gas_price: Amount::from_units(2),
            intrinsic_gas: 21_000,
            intrinsic_state_gas: 0,
            work_limit: MAX_CALL_GAS,
            unpaid: false,
        };
        run(&world, &environment, &call, None).unwrap()
    }

    #[test]
    fn a_call_that_makes_money_fails_and_pays_for_all_of_its_gas() {
        let units = |ran: &Ran, address| ran.changes.accounts[&address].balance.units();
        let right = pay(0);
        assert!(right.outcome.receipt.success);
        assert_eq!(units(&right, SENDER), 1_000_000 - 10 - 2 * 21_000);
        assert_eq!(units(&right, RECEIVER), 15);

        // The smallest mistake there is
        let wrong = pay(1);
        assert!(!wrong.outcome.receipt.success);
        assert_eq!(wrong.outcome.receipt.gas_used, 30_000);
        assert_eq!(wrong.changes.accounts.len(), 1);
        assert_eq!(units(&wrong, SENDER), 1_000_000 - 2 * 30_000);
        assert_eq!(wrong.changes.accounts[&SENDER].nonce, 8);
    }
}
