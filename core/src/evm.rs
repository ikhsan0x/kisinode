//! Runs contracts, with `revm` and the rules of Ethereum's Osaka upgrade.
//!
//! Three things differ from Ethereum. Gas for the bytes of a transaction follows
//! [`crate::Rules::gas_per_byte`]. Fees are not burned, but split like those of
//! any other transaction. And there is a precompile that checks ML-DSA-44
//! signatures. See section 6 of docs/PLAN.md for what contracts can rely on.

use std::{collections::BTreeMap, fmt, marker::PhantomData, sync::Arc, sync::OnceLock};

use borsh::{BorshDeserialize, BorshSerialize};
use revm::{
    Context, MainBuilder, MainContext,
    bytecode::Bytecode,
    context::{ContextTr, JournalTr, TxEnv, result::ExecutionResult, result::HaltReason},
    context_interface::result::{EVMError, InvalidTransaction as RevmInvalid},
    database_interface::{DBErrorMarker, Database},
    handler::{EvmTr, EvmTrError, FrameResult, FrameTr, Handler},
    interpreter::{InitialAndFloorGas, interpreter_action::FrameInit},
    precompile::{
        EthPrecompileOutput, EthPrecompileResult, Precompile, PrecompileHalt, PrecompileId,
        PrecompileSpecId, Precompiles, call_eth_precompile,
    },
    primitives::{
        self as evm, B256, Bytes, KECCAK_EMPTY, TxKind, U256, hardfork::SpecId, keccak256,
    },
    state::{AccountInfo, EvmState},
};

use crate::{
    Address, Amount,
    crypto::{Domain, Hash, MlDsa44, SignatureScheme, tagged_hash},
    state::Account,
};

/// Never taken from a default, since a new version of `revm` may change that.
const SPEC: SpecId = SpecId::OSAKA;

/// Most gas that one contract call can use (EIP-7825).
pub const MAX_CALL_GAS: u64 = 1 << 24;
/// Largest code that creates a contract (EIP-3860).
pub const MAX_INIT_CODE_LEN: usize = 49_152;

/// Enough for every error message, while a contract can return megabytes.
pub const MAX_KEPT_OUTPUT: usize = 1_024;

/// Checks an ML-DSA-44 signature with the context `KISI-v1/contract`. The input is
/// the 32-byte message, the signature and the public key, in the order of EIP-8051.
/// Returns 1 or 0 as 32 bytes.
pub const ML_DSA_44_PRECOMPILE: Address = {
    let mut bytes = [0; Address::LEN];
    (bytes[18], bytes[19]) = (0x4b, 0x01);
    Address::from_bytes(bytes)
};
/// One check takes as long as about 35,000 gas of hashing.
pub const ML_DSA_44_GAS: u64 = 35_000;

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
}

/// New state after a call. The gas is already paid, but nobody has received it.
#[derive(Default)]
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

/// Whether calling this address runs built-in code.
pub(crate) fn is_precompile(address: Address) -> bool {
    precompiles().contains(&to_evm(address))
}

pub(crate) fn run(
    world: &impl World,
    environment: &Environment,
    call: &Call<'_>,
) -> Result<(Outcome, Changes), CallError> {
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
    let mut evm = Context::mainnet()
        .with_db(database)
        .modify_cfg_chained(|cfg| {
            cfg.set_spec_and_mainnet_gas_params(SPEC);
            cfg.chain_id = environment.chain_id;
        })
        .modify_block_chained(|block| {
            block.number = U256::from(environment.height);
            block.timestamp = U256::from(environment.time);
            block.beneficiary = to_evm(environment.proposer);
            block.gas_limit = environment.gas_limit;
            // Only informs contracts, because `gas_price` was checked before. A
            // price that does not fit is one that nobody could pay
            block.basefee = environment.base_fee.units().try_into().unwrap_or(u64::MAX);
            // Known in advance, so it is not random. The documentation warns
            block.prevrandao = Some(B256::from(environment.parent));
        })
        .with_tx(tx)
        .build_mainnet();
    evm.precompiles.precompiles = precompiles();

    let mut handler = KisiHandler {
        intrinsic_gas: call.intrinsic_gas,
        types: PhantomData,
    };
    let result: Result<ExecutionResult, EVMError<StorageError, RevmInvalid>> =
        handler.run(&mut evm);
    let result = result.map_err(|error| match error {
        EVMError::Database(StorageError(error)) => CallError::Storage(error),
        // Not a problem of this node: every other one gets the same error
        error => CallError::Rejected(error.to_string()),
    })?;
    let changes = changes_of(evm.ctx.journal_mut().finalize()).map_err(CallError::Storage)?;

    let gas_used = result.tx_gas_used();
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
    Ok((outcome, changes))
}

fn failure(gas_used: u64, output: Vec<u8>) -> Outcome {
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
        // Nodes in browsers forget old blocks, so all others look unknown
        let is_parent = number.checked_add(1) == Some(self.environment.height);
        Ok(if is_parent {
            B256::from(self.environment.parent)
        } else {
            B256::ZERO
        })
    }
}

/// The steps of a transaction, as on Ethereum except for gas and fees.
struct KisiHandler<EVM, ERROR, FRAME> {
    intrinsic_gas: u64,
    types: PhantomData<(EVM, ERROR, FRAME)>,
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

    fn validate_initial_tx_gas(&self, _evm: &mut EVM) -> Result<InitialAndFloorGas, ERROR> {
        Ok(InitialAndFloorGas::new(self.intrinsic_gas, 0))
    }

    fn reward_beneficiary(&self, _evm: &mut EVM, _result: &mut FrameResult) -> Result<(), ERROR> {
        // The block pays out all fees at its end
        Ok(())
    }
}

fn precompiles() -> &'static Precompiles {
    static PRECOMPILES: OnceLock<Precompiles> = OnceLock::new();
    PRECOMPILES.get_or_init(|| {
        let mut all = Precompiles::new(PrecompileSpecId::from_spec_id(SPEC)).clone();
        all.extend([Precompile::new(
            PrecompileId::custom("ML_DSA_44"),
            to_evm(ML_DSA_44_PRECOMPILE),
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

/// Keccak-256, the hash function that contracts and their tools use.
pub fn keccak(bytes: &[u8]) -> Hash {
    keccak256(bytes).0
}

fn to_evm(address: Address) -> evm::Address {
    evm::Address::from(*address.as_bytes())
}

fn from_evm(address: evm::Address) -> Address {
    Address::from_bytes(address.0.0)
}
