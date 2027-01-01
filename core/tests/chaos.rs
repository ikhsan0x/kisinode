//! Random programs that create, pay, call, destroy and undo inside of each other, run by a
//! contract made for this (`contracts/src/Chaos.sol`). Several chains have made money out of
//! nothing because something was not undone together with the rest. So whatever a program
//! does, it must not leave more KISI than there were, and nothing at all if it fails.

use std::collections::BTreeMap;

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, Rules, Step, Transaction, TransactionBody,
    Upgrade,
    block::Header,
    crypto::{Hash, sha3_256},
    evm::keccak,
    ledger::{BlockResult, Ledger, Simulation, build_block, genesis_block, verify_block},
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Raise this for a thorough search after an update of `revm` or a change around it.
const ROUNDS: u64 = if cfg!(target_arch = "wasm32") {
    30
} else {
    600
};
const CHAIN_ID: u64 = 5_474;
const GAS: u64 = 30_000_000;
const PAY: u8 = 1;
const CREATE: u8 = 2;
const CALL: u8 = 3;
const DELEGATE: u8 = 4;
const DESTROY: u8 = 5;
const REVERT: u8 = 0;
/// Places of `target` in the contract.
const SELF: u8 = 4;
const CALLER: u8 = 5;
/// All that the contract has, for `share`.
const ALL: u8 = 4;
const HALF: u8 = 2;

/// The same numbers in every run.
struct Dice(u64, u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.1 += 1;
        let hash = sha3_256(&[&self.0.to_le_bytes(), &self.1.to_le_bytes()]);
        u64::from_le_bytes(*hash.first_chunk().unwrap()) % limit
    }

    fn byte(&mut self) -> u8 {
        self.below(256) as u8
    }

    /// Mostly children of the contract, and mostly programs that go on.
    fn program(&mut self, depth: u8) -> Vec<u8> {
        let mut program = Vec::new();
        for _ in 0..=self.below(4) {
            let inner = |dice: &mut Self| {
                let mut inner = if depth == 0 {
                    Vec::new()
                } else {
                    dice.program(depth - 1)
                };
                inner.truncate(255);
                inner
            };
            let who = if self.below(3) > 0 {
                self.below(2) as u8
            } else {
                self.byte()
            };
            match self.below(20) {
                0..3 => program.extend([PAY, who, self.byte()]),
                3..7 => program.extend([CREATE, self.below(2) as u8, self.byte()]),
                7..13 => {
                    let inner = inner(self);
                    program.extend([CALL, who, self.byte(), inner.len() as u8]);
                    program.extend(inner);
                }
                13 => {
                    let inner = inner(self);
                    program.extend([DELEGATE, inner.len() as u8]);
                    program.extend(inner);
                }
                14..16 => {
                    program.extend([DESTROY, if self.below(2) == 0 { SELF } else { who }]);
                }
                16 => program.extend([6, self.byte(), self.byte()]),
                17 => {
                    let inner = inner(self);
                    program.extend([7, who, inner.len() as u8]);
                    program.extend(inner);
                }
                18 => program.push(8),
                _ if depth < 2 => program.push(REVERT),
                _ => program.extend([6, self.byte(), self.byte()]),
            }
        }
        program
    }
}

fn kisi(n: u128) -> Amount {
    Amount::from_units(n * Amount::ONE_KISI.units())
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    account: Account,
    chaos: Address,
    balances: BTreeMap<Address, u128>,
}

impl Chain {
    fn new() -> Self {
        let account = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 0);
        let validator = Account::new(&SeedPhrase::from_entropy(&[1; 32]), 0, 0);
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: 1_800_000_000,
            rules: Rules::default(),
            community_pool: Address::from_bytes([0xcc; 20]),
            validators: vec![validator.public_key()],
            balances: vec![(account.address(), kisi(900_000_000))],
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
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let artifact: serde_json::Value =
            serde_json::from_str(include_str!("../../contracts/build/Chaos.json")).unwrap();
        let hex = &artifact["bytecode"].as_str().unwrap()[2..];
        let init_code = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let mut rlp = vec![0xd6, 0x94];
        rlp.extend(account.address().as_bytes());
        rlp.push(0x80);
        let chaos = Address::from_bytes(keccak(&rlp)[12..].try_into().unwrap());
        let mut chain = Self {
            balances: BTreeMap::from([(account.address(), kisi(900_000_000).units())]),
            spec,
            store,
            tip,
            account,
            chaos,
        };
        let value = kisi(1_000);
        let made = chain.add(Action::Create { value, init_code });
        assert!(made.outcomes[0].receipt.success);
        chain
    }

    fn sign(&self, action: Action) -> Transaction {
        let nonce = self.nonce();
        let body = TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: self.account.address(),
            gas_limit: GAS,
            max_fee_per_gas: Amount::from_units(100_000_000_000),
            max_tip_per_gas: Amount::from_units(1),
            action,
        };
        self.account.sign(body, nonce == 0, &[0; 32])
    }

    fn nonce(&self) -> u64 {
        let ledger = Ledger::at(&self.tip, &self.store);
        ledger.account(self.account.address()).unwrap().nonce
    }

    /// The next block with only this, which is not stored.
    fn try_out(&self, action: Action) -> (Header, BlockResult) {
        let slot = self.tip.slot + 1;
        let txs = vec![self.sign(action)];
        let new = build_block(&self.spec, &self.tip, &self.store, slot, txs).unwrap();
        assert!(new.rejected.is_empty(), "{:?}", new.rejected);
        let again = verify_block(&self.spec, &self.tip, &self.store, &new.block).unwrap();
        assert_eq!(again.outcomes, new.result.outcomes);
        (new.block.header, again)
    }

    fn add(&mut self, action: Action) -> BlockResult {
        let (header, result) = self.try_out(action);
        self.store.write(result.update.clone());
        for (address, account) in &result.accounts {
            self.balances.insert(*address, account.balance.units());
        }
        self.tip = header;
        result
    }

    fn supply(&self) -> u128 {
        self.balances.values().sum()
    }

    fn run(&self, program: &[u8], value: Amount) -> Action {
        Action::Call {
            to: self.chaos,
            value,
            input: program.to_vec(),
        }
    }
}

/// Whether two blocks write the same, except for the three accounts that fees touch.
fn write_the_same(a: &BlockResult, b: &BlockResult) -> bool {
    let sorted = |result: &BlockResult| -> BTreeMap<Hash, Option<Vec<u8>>> {
        result.update.values.iter().cloned().collect()
    };
    let (a, b) = (sorted(a), sorted(b));
    let others = a.iter().filter(|(key, value)| b.get(*key) != Some(value));
    a.keys().eq(b.keys()) && others.count() <= 3
}

#[test]
fn no_program_makes_money_or_leaves_something_behind_when_it_fails() {
    let mut chain = Chain::new();
    let mut dice = Dice(1, 0);
    let (mut succeeded, mut failed, mut burned) = (0, 0, 0);
    for round in 0..ROUNDS {
        let value = [Amount::ZERO, Amount::from_units(3), kisi(5)][dice.below(3) as usize];
        let mut program = dice.program(3);
        let action = match dice.below(4) {
            // The last step may fail, and take the others with it
            0 => Action::Batch {
                steps: (0..1 + dice.below(3))
                    .map(|_| Step {
                        to: chain.chaos,
                        value,
                        input: dice.program(2),
                    })
                    .collect(),
            },
            1 => {
                program.push(REVERT);
                chain.run(&program, value)
            }
            _ => chain.run(&program, value),
        };
        // A call that is only tried out says the same as the real one
        if let Action::Call { to, value, input } = &action {
            let call = Simulation {
                sender: chain.account.address(),
                to: Some(*to),
                value: *value,
                input: input.clone(),
                steps: vec![],
                gas_limit: GAS,
                // A static call that writes uses up nearly all gas, so what follows
                // depends on every bit of it
                encoded_len: chain.sign(action.clone()).encode().len(),
            };
            let tried = call
                .run(&chain.spec, &chain.tip, &chain.store, chain.tip.slot + 1)
                .unwrap();
            let (_, real) = chain.try_out(action.clone());
            assert_eq!(
                (tried.receipt.success, tried.receipt.logs),
                (
                    real.outcomes[0].receipt.success,
                    real.outcomes[0].receipt.logs.clone()
                ),
                "round {round}"
            );
        }
        let before = chain.supply();
        // What a block writes with a transaction that only fails
        let (_, nothing) = chain.try_out(chain.run(&[REVERT], Amount::ZERO));
        let result = chain.add(action.clone());
        let receipt = &result.outcomes[0].receipt;
        if receipt.success {
            succeeded += 1;
        } else {
            failed += 1;
            assert!(receipt.logs.is_empty());
            assert!(
                write_the_same(&result, &nothing),
                "round {round}: {action:?}"
            );
        }
        let after = chain.supply();
        assert!(after <= before, "round {round}: {action:?} made money");
        burned += u32::from(after < before);
        // Keeps it from running dry
        if chain.balances[&chain.chaos] < kisi(10).units() {
            chain.add(chain.run(&[], kisi(1_000)));
        }
    }
    println!("{succeeded} succeeded, {failed} failed, {burned} destroyed some KISI");
    // Or the search would not reach what it is about. A few rounds tell nothing
    if ROUNDS >= 600 {
        assert!(succeeded > ROUNDS / 4 && failed > ROUNDS / 20 && burned > 0);
    }
}

/// Destroyed and brought back again and again, a contract has as much as before.
#[test]
fn a_destroyed_contract_comes_back_with_what_it_had() {
    let mut chain = Chain::new();
    let before = chain.supply();
    // The contract makes a child with half of its money. Then it calls itself: the child
    // pays everything to its caller and is gone, and then all of that is undone
    for receiver in [CALLER, SELF, 8] {
        let gone = [CALL, 0, 0, 2, DESTROY, receiver];
        let undone = [&gone[..], &[CALL, 0, 0, 0, REVERT]].concat();
        let mut program = vec![CREATE, 0, HALF];
        for _ in 0..12 {
            program.extend([CALL, SELF, 0, undone.len() as u8]);
            program.extend(&undone);
        }
        // Last, it really gets everything back
        program.extend([CALL, 0, 0, 2, DESTROY, CALLER]);
        let held = chain.balances[&chain.chaos];
        let result = chain.add(chain.run(&program, Amount::ZERO));
        assert!(result.outcomes[0].receipt.success, "{receiver}");
        assert_eq!(chain.balances[&chain.chaos], held, "{receiver}");
        assert_eq!(chain.supply(), before, "{receiver}");
    }
    // Everything sent to a contract that is gone already vanishes with it, and does not
    // come back either
    let program = [CREATE, 1, 0, CALL, 1, 0, 2, DESTROY, CALLER, PAY, 1, ALL];
    let held = chain.balances[&chain.chaos];
    let result = chain.add(chain.run(&program, Amount::ZERO));
    assert!(result.outcomes[0].receipt.success);
    assert_eq!(chain.supply(), before - held);
}
