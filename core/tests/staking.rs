//! Runs natively and on wasm32. After every block, all money is counted again.

use std::collections::{BTreeMap, BTreeSet};

use kisi_core::{
    Action, Address, Amount, ChainSpec, Genesis, Rules, Transaction, TransactionBody, Upgrade,
    ValidatorSet,
    block::Header,
    consensus::{Ballot, Vote, VoteKind},
    crypto::sha3_256,
    ledger::{
        InvalidTransaction, Ledger, NewBlock, build_block, genesis_block, validators_after,
        verify_block,
    },
    staking::{
        DoubleVote, MAX_CANDIDATES, MAX_ENTRIES, Overview, StakeAction, StakeError, Staker,
        StakingRules, Unbonding, Validator,
    },
    state::MemoryStore,
    wallet::{Account, SeedPhrase},
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// A browser gives up after 20 seconds, and only has to show that nothing depends on
/// the target.
const IN_BROWSER: bool = cfg!(target_arch = "wasm32");
const CHAIN_ID: u64 = 5_474;
const POOL: Address = Address::from_bytes([0xcc; 20]);
const FAUCET: Address = Address::from_bytes([0xfa; 20]);
/// First slot with stakes.
const START: u64 = 20;
const PERIOD: u64 = 10;
/// The first validators are the accounts 0 to 3.
const APPOINTED: u32 = 4;
/// Owns almost everything.
const WHALE: u32 = 10;

/// Whether this file runs as a part of `revised.rs`, with the rules of kips/kip-20.md.
fn is_revised() -> bool {
    module_path!().contains("revised")
}

fn kisi(text: &str) -> Amount {
    text.parse().unwrap()
}

fn whole(amount: Amount) -> u128 {
    amount.units() / Amount::ONE_KISI.units()
}

fn account(index: u32) -> Account {
    Account::new(&SeedPhrase::from_entropy(&[0; 32]), index, 0)
}

fn address(index: u32) -> Address {
    account(index).address()
}

fn rules() -> StakingRules {
    StakingRules {
        period_slots: PERIOD,
        max_validators: 5,
        min_stake: kisi("1000"),
        unbonding_periods: 3,
        min_total_stake: kisi("100000"),
        min_validators: 4,
        faucet: Some((FAUCET, kisi("5000"))),
    }
}

struct Chain {
    spec: ChainSpec,
    store: MemoryStore,
    tip: Header,
    supply: Amount,
    /// Everybody who may have money.
    known: BTreeSet<Address>,
}

impl Chain {
    fn new() -> Self {
        Self::with_rules(rules())
    }

    fn with_rules(staking: StakingRules) -> Self {
        Self::with_upgrades(staking, is_revised().then_some(START))
    }

    /// With the rules of KIP-20 from a slot on.
    fn with_upgrades(staking: StakingRules, revised: Option<u64>) -> Self {
        let validators = (0..APPOINTED).map(|index| account(index).public_key());
        let whale = (address(WHALE), kisi("990000"));
        let others = (WHALE + 1..WHALE + 11).map(|index| (address(index), kisi("1000")));
        let balances: Vec<_> = [whale].into_iter().chain(others).collect();
        let supply = balances.iter().map(|(_, amount)| amount.units()).sum();
        let genesis = Genesis {
            chain_id: CHAIN_ID,
            start_time: 1_800_000_000,
            rules: Rules {
                gas_limit: 60_000_000,
                ..Rules::default()
            },
            community_pool: POOL,
            validators: validators.collect(),
            balances,
            nonces: vec![],
        };
        let upgrade = Upgrade {
            slot: START,
            staking: Some(staking),
            contracts: revised.is_some(),
            extended: revised.is_some(),
            services: revised.is_some(),
            revised: revised == Some(START),
            ..Upgrade::default()
        };
        let later = revised.filter(|slot| *slot > START).map(|slot| Upgrade {
            slot,
            revised: true,
            ..Upgrade::default()
        });
        let upgrades = [upgrade].into_iter().chain(later).collect();
        let spec = ChainSpec::new(genesis, upgrades).unwrap();
        let mut store = MemoryStore::default();
        let (tip, update) = genesis_block(&spec, &store).unwrap();
        store.write(update);
        let known = (0..WHALE + 11).map(address).chain([POOL, FAUCET]).collect();
        Self {
            spec,
            store,
            tip,
            supply: Amount::from_units(supply),
            known,
        }
    }

    /// With the same stake for each of the first validators, who are elected.
    fn elected() -> Self {
        let mut chain = Self::new();
        chain.delegate_to_all("225000");
        chain.check_in_all();
        chain.next_period(vec![]);
        assert!(chain.validators().is_elected());
        chain
    }

    fn delegate_to_all(&mut self, amount: &str) {
        let mut targets: Vec<_> = (0..APPOINTED).map(|i| (address(i), kisi(amount))).collect();
        targets.sort();
        let slot = self.tip.slot.max(START) + 1;
        self.add(slot, vec![(WHALE, StakeAction::Delegate { targets })]);
    }

    fn check_in_all(&mut self) {
        let all = (0..APPOINTED).map(|index| (index, StakeAction::CheckIn));
        self.add(self.tip.slot + 1, all.collect());
    }

    /// Adds the first block of the next period. Something has to be in it.
    fn next_period(&mut self, mut actions: Vec<(u32, StakeAction)>) {
        if actions.is_empty() {
            let targets = vec![(address(0), kisi("1"))];
            actions.push((WHALE, StakeAction::Delegate { targets }));
        }
        let slot = (self.tip.slot / PERIOD + 1) * PERIOD;
        self.add(slot.max(self.overview().started + PERIOD / 2), actions);
    }

    fn sign(&self, index: u32, nonce: u64, action: Action) -> Transaction {
        let account = account(index);
        let first = nonce == 0;
        let fee = if action.is_free() {
            0
        } else {
            1_000_000_000_000
        };
        let body = TransactionBody {
            chain_id: CHAIN_ID,
            nonce,
            sender: account.address(),
            gas_limit: 3_000_000,
            max_fee_per_gas: Amount::from_units(fee),
            max_tip_per_gas: Amount::ZERO,
            action,
        };
        account.sign(body, first, &[0; 32])
    }

    fn try_add(&self, slot: u64, actions: Vec<(u32, StakeAction)>) -> NewBlock {
        let mut nonces = BTreeMap::new();
        let txs = actions.into_iter().map(|(index, action)| {
            let stored = || self.ledger().account(address(index)).unwrap().nonce;
            let nonce = nonces.entry(index).or_insert_with(stored);
            *nonce += 1;
            self.sign(index, *nonce - 1, Action::Stake(action))
        });
        let txs: Vec<_> = txs.collect();
        build_block(&self.spec, &self.tip, &self.store, slot, txs).unwrap()
    }

    /// Adds a block, checks it like one of somebody else, and counts all money.
    fn add(&mut self, slot: u64, actions: Vec<(u32, StakeAction)>) -> NewBlock {
        let new = self.try_add(slot, actions);
        assert_eq!(new.rejected, []);
        self.accept(&new);
        new
    }

    fn accept(&mut self, new: &NewBlock) {
        let before = self.validators();
        let result = verify_block(&self.spec, &self.tip, &self.store, &new.block).unwrap();
        self.store.write(result.update);
        self.tip = new.block.header.clone();
        assert_eq!(self.tip.validators_root, before.root());
        let expected = result.elected.unwrap_or(before);
        assert_eq!(self.validators(), expected);
        self.count_money();
    }

    /// Why this cannot be in the next block.
    fn refusal(&self, index: u32, action: StakeAction) -> StakeError {
        let slot = self.tip.slot.max(START) + 1;
        let new = self.try_add(slot, vec![(index, action)]);
        match new.rejected.as_slice() {
            [(_, InvalidTransaction::Stake(error))] => *error,
            other => panic!("{other:?}"),
        }
    }

    fn ledger(&self) -> Ledger<'_, MemoryStore> {
        Ledger::at(&self.tip, &self.store)
    }

    fn balance(&self, address: Address) -> Amount {
        self.ledger().account(address).unwrap().balance
    }

    fn overview(&self) -> Overview {
        self.ledger().staking().unwrap().unwrap()
    }

    fn validator(&self, index: u32) -> Validator {
        self.ledger().validator(address(index)).unwrap().unwrap()
    }

    fn staker(&self, index: u32) -> Staker {
        self.ledger().staker(address(index)).unwrap()
    }

    /// What the account could take back from a validator.
    fn delegated(&self, index: u32, validator: u32) -> Amount {
        let staker = self.staker(index);
        let mut own = staker.delegations.iter();
        let shares = own.find(|(to, _)| *to == address(validator));
        let stake = self.validator(validator).stake;
        let old = shares.map_or(Amount::ZERO, |(_, shares)| stake.value_of(*shares));
        let ledger = self.ledger();
        let new = ledger.new_stakes(address(index)).unwrap();
        let new = new.iter().find(|new| new.validator == address(validator));
        let pot = ledger.newcomers(address(validator)).unwrap();
        old.checked_add(new.map_or(Amount::ZERO, |new| pot.value_of(new.shares)))
            .unwrap()
    }

    /// Stake of a validator, with what waits for the next election.
    fn stake(&self, index: u32) -> Amount {
        let new = self.ledger().newcomers(address(index)).unwrap().money;
        let old = self.validator(index).stake.money;
        old.checked_add(new).unwrap()
    }

    fn validators(&self) -> ValidatorSet {
        validators_after(&self.spec, &self.tip, &self.store).unwrap()
    }

    /// Accounts, stakes, and everything on its way back must be exactly what the
    /// genesis and all rewards have created.
    fn count_money(&self) {
        let ledger = self.ledger();
        let Some(overview) = ledger.staking().unwrap() else {
            return;
        };
        let mut sum = 0;
        let mut delegated: BTreeMap<Address, u128> = BTreeMap::new();
        let mut waiting: BTreeMap<Address, u128> = BTreeMap::new();
        let mut unbonding: BTreeMap<(Address, u64), u128> = BTreeMap::new();
        for address in &self.known {
            sum += self.balance(*address).units();
            let staker = ledger.staker(*address).unwrap();
            for (validator, shares) in staker.delegations {
                *delegated.entry(validator).or_default() += shares;
            }
            for new in ledger.new_stakes(*address).unwrap() {
                assert_eq!(new.period, overview.period);
                *waiting.entry(new.validator).or_default() += new.shares;
            }
            for entry in staker.unbonding {
                *unbonding
                    .entry((entry.validator, entry.period))
                    .or_default() += entry.shares;
            }
        }
        for address in &self.known {
            if let Some(validator) = ledger.validator(*address).unwrap() {
                let shares = delegated.remove(address).unwrap_or(0);
                assert_eq!(validator.stake.shares, shares);
                assert_eq!(shares == 0, validator.stake.money == Amount::ZERO);
                sum += validator.stake.money.units();
                let new = ledger.newcomers(*address).unwrap();
                assert_eq!(new.shares, waiting.remove(address).unwrap_or(0));
                assert_eq!(new.shares == 0, new.money == Amount::ZERO);
                sum += new.money.units();
            }
        }
        assert!(delegated.is_empty() && waiting.is_empty());
        for ((validator, period), shares) in unbonding {
            let all = Unbonding {
                validator,
                period,
                shares,
            };
            sum += ledger.unbonding(&all).unwrap().units();
        }
        let expected = self.supply.checked_add(overview.emitted).unwrap();
        assert_eq!(Amount::from_units(sum), expected);
        let start = overview.rewards_from.unwrap_or(u64::MAX);
        let schedule = self.spec.emitted_at(overview.started, start);
        assert_eq!(overview.emitted, schedule);
    }

    /// Two votes of this validator for different blocks.
    fn double_vote(&self, index: u32, slot: u64) -> DoubleVote {
        let [first, second] = [1, 2].map(|block| self.vote(index, slot, block));
        DoubleVote::new(address(index), &first, &second).unwrap()
    }

    fn vote(&self, index: u32, slot: u64, block: u8) -> Vote {
        let ballot = Ballot {
            height: self.tip.height + 1,
            slot,
            block: [block; 32],
        };
        let network = self.spec.hash();
        let key = account(index).into_key();
        Vote::sign(VoteKind::Prevote, ballot, &network, (0, &key), &[0; 32])
    }
}

fn delegate(validator: u32, amount: &str) -> StakeAction {
    StakeAction::Delegate {
        targets: vec![(address(validator), kisi(amount))],
    }
}

fn undelegate(validator: u32, amount: Option<&str>) -> StakeAction {
    StakeAction::Undelegate {
        validator: address(validator),
        amount: amount.map(kisi),
    }
}

fn register(commission: u8, amount: &str) -> StakeAction {
    StakeAction::Register {
        commission,
        amount: kisi(amount),
    }
}

#[test]
fn nothing_happens_before_the_upgrade() {
    let chain = Chain::new();
    let new = chain.try_add(START - 1, vec![(WHALE, delegate(0, "1000"))]);
    let refused = InvalidTransaction::Stake(StakeError::NotSupported);
    assert_eq!(new.rejected[0].1, refused);
    assert_eq!(chain.ledger().staking().unwrap(), None);
}

/// The appointed validators stay until there is enough stake at enough of them.
#[test]
fn stake_takes_over_as_soon_as_there_is_enough() {
    let mut chain = Chain::new();
    chain.add(START, vec![(WHALE, delegate(0, "500000"))]);
    let appointed = chain.validators();
    assert!(!appointed.is_elected());
    assert_eq!(chain.overview().candidates.len(), 4);
    // Checking in needs a stake, but no balance
    assert_eq!(
        chain.refusal(1, StakeAction::CheckIn),
        StakeError::StakeTooLow
    );
    chain.add(START + 1, vec![(0, StakeAction::CheckIn)]);
    assert_eq!(
        chain.refusal(0, StakeAction::CheckIn),
        StakeError::AlreadyCheckedIn
    );
    assert_eq!(chain.ledger().account(address(0)).unwrap().nonce, 1);

    // Enough stake, but at one validator only
    chain.next_period(vec![]);
    assert_eq!(chain.validators(), appointed);
    assert_eq!(chain.overview().period, 2);
    chain.delegate_to_all("1000");
    chain.check_in_all();
    assert_eq!(chain.overview().rewards_from, None);
    // Only fees so far
    assert!(chain.balance(POOL) < kisi("0.01"));

    chain.next_period(vec![]);
    let elected = chain.validators();
    assert!(elected.is_elected());
    let weights: BTreeMap<_, _> = elected.members().collect();
    assert_eq!(weights[&address(0)], 501_001);
    assert_eq!(weights[&address(1)], 1_000);
    assert_eq!(chain.overview().rewards_from, Some(chain.tip.slot));
    assert_eq!(chain.overview().emitted, Amount::ZERO);
}

#[test]
fn rewards_follow_the_stake_and_grow_by_themselves() {
    let mut chain = Chain::elected();
    chain.add(chain.tip.slot + 1, vec![(WHALE + 1, delegate(1, "900"))]);
    if is_revised() {
        // New stake has to wait for the next election
        chain.check_in_all();
        chain.next_period(vec![]);
    }
    let (start, earlier) = (chain.overview().started, chain.overview().emitted);
    let (stake, stake_there) = (chain.stake(2), chain.stake(1));
    let before = chain.delegated(WHALE + 1, 1);
    let root = chain.validators().root();
    chain.check_in_all();
    chain.next_period(vec![]);

    // 70% for the validators, a quarter for each
    let emitted = chain.overview().emitted.checked_sub(earlier).unwrap();
    let slots = chain.overview().started - start;
    let per_slot = 101_500_000.0 / (365.0 * 14_400.0);
    assert_eq!(whole(emitted), (per_slot * slots as f64) as u128);
    let growth = chain.stake(2).units() - stake.units();
    let quarter = emitted.units() * 70 / 100 / 4;
    assert!(growth.abs_diff(quarter) < quarter / 100_000);
    let after = chain.delegated(WHALE + 1, 1);
    let expected = growth as f64 * before.units() as f64 / stake_there.units() as f64;
    let gained = after.checked_sub(before).unwrap().units() as f64;
    assert!((gained / expected - 1.0).abs() < 0.001);

    // Everybody grows alike, so nobody has to learn new validators for this
    assert_eq!(chain.validators().root(), root);
    chain.check_in_all();
    chain.add(chain.tip.slot + 1, vec![(WHALE, delegate(3, "9000"))]);
    chain.next_period(vec![]);
    assert_ne!(chain.validators().root(), root);
}

#[test]
fn the_faucet_is_filled_from_the_community_pool() {
    let mut chain = Chain::elected();
    while chain.balance(FAUCET) < kisi("5000") {
        chain.check_in_all();
        let (pool, faucet) = (chain.balance(POOL), chain.balance(FAUCET));
        chain.next_period(vec![]);
        assert!(chain.balance(FAUCET) > faucet);
        assert!(pool < kisi("1"));
    }
    assert_eq!(chain.balance(FAUCET), kisi("5000"));
    chain.check_in_all();
    chain.next_period(vec![]);
    assert_eq!(chain.balance(FAUCET), kisi("5000"));
    assert!(chain.balance(POOL) > kisi("10"));
}

#[test]
fn a_commission_goes_to_the_account_of_the_validator() {
    let mut chain = Chain::new();
    let operator = WHALE + 1;
    chain.add(START, vec![(operator, register(20, "980"))]);
    let paid = kisi("10").units();
    assert!(chain.balance(POOL).units() > paid);
    chain.delegate_to_all("100000");
    chain.add(
        chain.tip.slot + 1,
        vec![(WHALE, delegate(operator, "99020"))],
    );
    chain.check_in_all();
    chain.add(chain.tip.slot + 1, vec![(operator, StakeAction::CheckIn)]);
    chain.next_period(vec![]);
    assert_eq!(chain.validators().keys().len(), 5);
    let balance = chain.balance(address(operator));
    let stake = chain.stake(operator);
    chain.check_in_all();
    chain.add(chain.tip.slot + 1, vec![(operator, StakeAction::CheckIn)]);
    chain.next_period(vec![]);
    let commission = chain.balance(address(operator)).units() - balance.units();
    let growth = chain.stake(operator).units() - stake.units();
    let earned = commission + growth;
    let fifth = chain.overview().emitted.units() * 70 / 100 / 5;
    assert!(earned.abs_diff(fifth) < fifth / 10_000);
    // It may also have proposed a block, which pays a few fees
    let exact = earned / 5;
    assert!(commission.abs_diff(exact) < kisi("0.01").units());
}

#[test]
fn stake_comes_back_after_a_while() {
    let mut chain = Chain::elected();
    let user = WHALE + 1;
    chain.add(chain.tip.slot + 1, vec![(user, delegate(0, "900"))]);
    assert_eq!(
        chain.refusal(user, StakeAction::Withdraw),
        StakeError::NothingToWithdraw
    );
    assert_eq!(
        chain.refusal(user, undelegate(0, Some("901"))),
        StakeError::NotDelegated
    );
    assert_eq!(
        chain.refusal(user, undelegate(1, None)),
        StakeError::NotDelegated
    );
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(0, Some("300")))]);
    let left = chain.delegated(user, 0);
    assert!(kisi("600").units() - left.units() < 10);
    // The rest would be too small, so it goes along
    chain.add(
        chain.tip.slot + 1,
        vec![(user, undelegate(0, Some("599.5")))],
    );
    assert_eq!(chain.staker(user).delegations, []);
    assert_eq!(chain.staker(user).unbonding.len(), 1);

    let balance = chain.balance(address(user));
    for _ in 0..rules().unbonding_periods {
        let refused = chain.refusal(user, StakeAction::Withdraw);
        assert_eq!(refused, StakeError::NothingToWithdraw);
        chain.check_in_all();
        chain.next_period(vec![]);
    }
    let new = chain.add(chain.tip.slot + 1, vec![(user, StakeAction::Withdraw)]);
    let paid = new.result.outcomes[0].output.as_slice();
    let paid = u128::from_be_bytes(paid.try_into().unwrap());
    assert!(kisi("900").units() - paid < 10);
    let got = chain.balance(address(user)).units() - balance.units();
    assert!(paid - got < kisi("0.01").units());
    assert_eq!(chain.staker(user), Staker::default());
}

/// Whoever is absent loses its place and its reward, but nothing else.
#[test]
fn absent_validators_leave_and_can_come_back() {
    let mut chain = Chain::elected();
    let present = |chain: &mut Chain| {
        let three = (0..3).map(|index| (index, StakeAction::CheckIn));
        chain.add(chain.tip.slot + 1, three.collect());
    };
    present(&mut chain);
    let stake = chain.stake(3);
    chain.next_period(vec![]);
    assert_eq!(chain.validators().keys().len(), 3);
    assert_eq!(chain.stake(3), stake);
    assert!(chain.stake(2) > stake);
    chain.check_in_all();
    chain.next_period(vec![]);
    assert_eq!(chain.validators().keys().len(), 4);
}

/// Otherwise, whoever can keep check-ins out of the blocks gets rid of the rest.
#[test]
fn a_minority_cannot_take_over() {
    let mut chain = Chain::elected();
    let before = chain.validators();
    let two = (0..2).map(|index| (index, StakeAction::CheckIn));
    chain.add(chain.tip.slot + 1, two.collect());
    chain.next_period(vec![]);
    assert_eq!(chain.validators(), before);

    // It is different if the others have taken their stake back
    let gone = [2, 3].map(|index| (WHALE, undelegate(index, None)));
    chain.add(chain.tip.slot + 1, gone.to_vec());
    let two = (0..2).map(|index| (index, StakeAction::CheckIn));
    chain.add(chain.tip.slot + 1, two.collect());
    chain.next_period(vec![]);
    let addresses: BTreeSet<_> = chain.validators().addresses().collect();
    assert_eq!(addresses, [address(0), address(1)].into());

    // Too little stake would leave the network to a few people
    let gone = [0, 1].map(|index| (WHALE, undelegate(index, None)));
    chain.add(chain.tip.slot + 1, gone.to_vec());
    chain.add(chain.tip.slot + 1, vec![(WHALE + 1, delegate(2, "900"))]);
    chain.add(chain.tip.slot + 1, vec![(WHALE + 2, delegate(2, "900"))]);
    chain.add(chain.tip.slot + 1, vec![(2, StakeAction::CheckIn)]);
    let before = chain.validators();
    chain.next_period(vec![(WHALE + 3, delegate(2, "1"))]);
    assert_eq!(chain.validators(), before);
}

#[test]
fn cheating_costs_everybody_who_trusted_the_validator() {
    let mut chain = Chain::elected();
    let (user, reporter) = (WHALE + 1, WHALE + 2);
    chain.add(chain.tip.slot + 1, vec![(user, delegate(3, "900"))]);
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(3, Some("500")))]);
    chain.check_in_all();
    let slot = chain.tip.slot;
    chain.next_period(vec![]);

    let proof = chain.double_vote(3, slot);
    let stake = chain.stake(3).units();
    let (pool, own) = (chain.balance(POOL), chain.balance(address(reporter)));
    let report = |proof: &DoubleVote| StakeAction::Report(Box::new(proof.clone()));
    // Not even somebody without any money needs to pay for this
    chain.add(chain.tip.slot + 1, vec![(reporter, report(&proof))]);

    let after = chain.validator(3);
    assert!(after.banned);
    assert_eq!(after.stake.money.units(), stake - stake / 20);
    let unbonding = chain.ledger().unbonding(&chain.staker(user).unbonding[0]);
    assert!(kisi("475").units().abs_diff(unbonding.unwrap().units()) < 10);
    let penalty = (stake + kisi("500").units()) / 20;
    let reward = chain.balance(address(reporter)).units() - own.units();
    assert!(reward.abs_diff(penalty / 10) < 10);
    let community = chain.balance(POOL).units() - pool.units();
    assert!(community.abs_diff(penalty - reward) < 10);

    // Once and forever
    assert_eq!(chain.refusal(reporter, report(&proof)), StakeError::Banned);
    assert_eq!(chain.refusal(user, delegate(3, "1")), StakeError::Banned);
    assert_eq!(
        chain.refusal(3, StakeAction::CheckIn),
        StakeError::UnknownValidator
    );
    chain.check_in_three();
    chain.next_period(vec![]);
    let mut addresses = chain.validators();
    assert_eq!(addresses.keys().len(), 3);
    addresses = chain.validators();
    assert!(
        addresses
            .addresses()
            .all(|validator| validator != address(3))
    );
    // Those who trusted it can leave
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(3, None))]);
}

impl Chain {
    fn check_in_three(&mut self) {
        let three = (0..3).map(|index| (index, StakeAction::CheckIn));
        self.add(self.tip.slot + 1, three.collect());
    }
}

#[test]
fn only_real_and_recent_double_votes_count() {
    let mut chain = Chain::elected();
    let slot = chain.tip.slot;
    let good = chain.double_vote(3, slot);
    let refused = |chain: &Chain, change: &dyn Fn(&mut DoubleVote)| {
        let mut proof = good.clone();
        change(&mut proof);
        chain.refusal(WHALE, StakeAction::Report(Box::new(proof)))
    };
    let invalid = StakeError::InvalidProof;
    assert_eq!(refused(&chain, &|p| p.height += 1), invalid);
    assert_eq!(refused(&chain, &|p| p.slot += 1), invalid);
    assert_eq!(refused(&chain, &|p| p.kind = VoteKind::Precommit), invalid);
    assert_eq!(refused(&chain, &|p| p.votes.swap(0, 1)), invalid);
    assert_eq!(
        refused(&chain, &|p| p.votes[1] = p.votes[0].clone()),
        invalid
    );
    assert_eq!(refused(&chain, &|p| p.validator = address(2)), invalid);
    let unknown = StakeError::UnknownValidator;
    assert_eq!(refused(&chain, &|p| p.validator = POOL), unknown);
    // Nobody had a stake back then
    let early = chain.double_vote(3, START - 1);
    let early = chain.refusal(WHALE, StakeAction::Report(Box::new(early)));
    assert_eq!(early, StakeError::TooOld);
    // Two votes for the same block, or in different slots, are fine
    let vote = |slot, block| chain.vote(3, slot, block);
    let make = |a: &Vote, b: &Vote| DoubleVote::new(address(3), a, b);
    assert_eq!(make(&vote(slot, 1), &vote(slot, 1)), None);
    assert_eq!(make(&vote(slot, 1), &vote(slot + 1, 2)), None);

    // Everybody who had a stake may have it back by now
    while chain.tip.slot <= slot + rules().unbonding_periods * PERIOD {
        chain.check_in_all();
        chain.next_period(vec![]);
    }
    assert_eq!(refused(&chain, &|_| ()), StakeError::TooOld);
}

#[test]
fn nobody_can_do_more_than_the_rules_allow() {
    let mut chain = Chain::elected();
    let user = WHALE + 1;
    let targets = |targets: Vec<(Address, &str)>| StakeAction::Delegate {
        targets: targets
            .into_iter()
            .map(|(to, sum)| (to, kisi(sum)))
            .collect(),
    };
    let mut two = [address(0), address(1)];
    two.sort();
    for (action, error) in [
        (register(51, "1"), StakeError::CommissionTooHigh),
        (register(0, "0.9"), StakeError::AmountTooSmall),
        (delegate(0, "0.99"), StakeError::AmountTooSmall),
        (delegate(user, "1"), StakeError::UnknownValidator),
        (targets(vec![]), StakeError::TooManyEntries),
        (
            targets(vec![(two[1], "1"), (two[0], "1")]),
            StakeError::TooManyEntries,
        ),
        (
            targets(vec![(two[0], "1"), (two[0], "1")]),
            StakeError::TooManyEntries,
        ),
        (
            targets(vec![(two[0], "1"); MAX_ENTRIES + 1]),
            StakeError::TooManyEntries,
        ),
        (undelegate(0, Some("0.5")), StakeError::NotDelegated),
        (StakeAction::CheckIn, StakeError::UnknownValidator),
    ] {
        assert_eq!(chain.refusal(user, action.clone()), error, "{action:?}");
    }
    let refused = chain.refusal(WHALE, undelegate(0, Some("0.5")));
    assert_eq!(refused, StakeError::AmountTooSmall);

    // Money that is not there, and sums that no number can hold
    for amounts in [["600", "600"], ["1", "340282366920938463463"]] {
        let list = two.into_iter().zip(amounts).collect();
        let new = chain.try_add(chain.tip.slot + 1, vec![(user, targets(list))]);
        let reason = new.rejected[0].1;
        let overflow = InvalidTransaction::from(kisi_core::TransactionError::CostOverflow);
        let poor = InvalidTransaction::InsufficientBalance;
        assert!(reason == poor || reason == overflow, "{reason}");
    }

    // One failing part changes nothing at all
    let half = targets(vec![(two[0], "5"), (Address::from_bytes([0xff; 20]), "5")]);
    assert_eq!(chain.refusal(user, half), StakeError::UnknownValidator);
    chain.add(chain.tip.slot + 1, vec![(user, register(5, "100"))]);
    assert_eq!(
        chain.refusal(user, register(5, "100")),
        StakeError::AlreadyValidator
    );
    assert_eq!(chain.validator(user).commission, 5);
}

/// Otherwise the address in a block would not tell who signs for it.
#[test]
fn an_account_with_another_key_cannot_register() {
    let mut chain = Chain::new();
    let user = WHALE + 1;
    let new_key = Account::new(&SeedPhrase::from_entropy(&[0; 32]), user, 1);
    let rotate = Action::RotateKey {
        new_key: new_key.public_key(),
    };
    let tx = chain.sign(user, 0, rotate);
    let new = build_block(&chain.spec, &chain.tip, &chain.store, START, vec![tx]).unwrap();
    chain.accept(&new);
    let body = TransactionBody {
        chain_id: CHAIN_ID,
        nonce: 1,
        sender: address(user),
        gas_limit: 3_000_000,
        max_fee_per_gas: Amount::from_units(1_000_000_000_000),
        max_tip_per_gas: Amount::ZERO,
        action: Action::Stake(register(0, "100")),
    };
    let tx = new_key.sign(body, false, &[0; 32]);
    let new = build_block(&chain.spec, &chain.tip, &chain.store, START + 1, vec![tx]).unwrap();
    let refused = InvalidTransaction::Stake(StakeError::KeyReplaced);
    assert_eq!(new.rejected[0].1, refused);
}

/// What belongs to one account has to stay small, because every block reads it as a whole.
#[test]
fn nobody_has_stakes_or_withdrawals_in_too_many_places() {
    let mut chain = Chain::elected();
    let others: Vec<_> = (WHALE + 1..WHALE + 11)
        .chain(1_000..1_000 + 17 - 10 - APPOINTED)
        .collect();
    chain.known.extend(others.iter().map(|i| address(*i)));
    let nonce = chain.ledger().account(address(WHALE)).unwrap().nonce;
    let poor = others[10..].iter().zip(nonce..).map(|(index, nonce)| {
        let (to, value, input) = (address(*index), kisi("40"), Vec::new());
        chain.sign(WHALE, nonce, Action::Call { to, value, input })
    });
    let slot = chain.tip.slot + 1;
    let txs: Vec<_> = poor.collect();
    let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, txs).unwrap();
    assert_eq!(new.rejected, []);
    chain.accept(&new);
    let all = others.iter().map(|index| (*index, register(0, "2")));
    chain.add(chain.tip.slot + 1, all.collect());

    // It has stakes at the first four already
    let last = *others.last().unwrap();
    for index in &others[..others.len() - 1] {
        chain.add(chain.tip.slot + 1, vec![(WHALE, delegate(*index, "5"))]);
    }
    let new = chain.ledger().new_stakes(address(WHALE)).unwrap().len();
    assert_eq!(chain.staker(WHALE).delegations.len() + new, MAX_ENTRIES);
    let too_many = StakeError::TooManyEntries;
    assert_eq!(chain.refusal(WHALE, delegate(last, "5")), too_many);
    // More at the same ones is fine
    let first = others[0];
    chain.add(chain.tip.slot + 1, vec![(WHALE, delegate(first, "5"))]);

    let part = |index| (WHALE, undelegate(index, Some("1")));
    let places: Vec<_> = (0..APPOINTED)
        .chain(others.iter().copied())
        .take(MAX_ENTRIES)
        .collect();
    chain.add(
        chain.tip.slot + 1,
        places.iter().map(|i| part(*i)).collect(),
    );
    let period = chain.overview().period;
    assert_eq!(chain.staker(WHALE).unbonding.len(), MAX_ENTRIES);
    // The same place and period share one entry
    chain.add(chain.tip.slot + 1, vec![part(first)]);
    chain.check_in_all();
    chain.next_period(vec![]);
    assert_eq!(chain.overview().period, period + 1);
    assert_eq!(chain.refusal(WHALE, part(first).1), too_many);
    // Nothing was lost by asking, and there is room again after a withdrawal
    assert_eq!(chain.delegated(WHALE, first), kisi("8"));
    while chain.overview().period < period + 4 {
        chain.check_in_all();
        chain.next_period(vec![]);
    }
    chain.add(chain.tip.slot + 1, vec![(WHALE, StakeAction::Withdraw)]);
    assert!(chain.staker(WHALE).unbonding.is_empty());
    chain.add(chain.tip.slot + 1, vec![part(first)]);
}

/// Somebody who fills the list with useless validators keeps nobody out.
#[test]
fn a_full_list_makes_room_for_more_stake() {
    let mut chain = Chain::new();
    let first = 1_000;
    let spammers: Vec<_> = (first..first + MAX_CANDIDATES as u32 - APPOINTED).collect();
    chain
        .known
        .extend(spammers.iter().map(|index| address(*index)));
    chain.known.insert(address(5));
    for (step, group) in spammers.chunks(20).enumerate() {
        let slot = 2 * step as u64 + 1;
        let pay = group.iter().enumerate().map(|(position, index)| {
            let nonce = (step * 20 + position) as u64;
            let to = address(*index);
            let (value, input) = (kisi("40"), Vec::new());
            chain.sign(WHALE, nonce, Action::Call { to, value, input })
        });
        let txs: Vec<_> = pay.collect();
        let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, txs).unwrap();
        assert_eq!(new.rejected, []);
        chain.accept(&new);
    }
    chain.delegate_to_all("2");
    for group in spammers.chunks(20) {
        let slot = chain.tip.slot + 1;
        let all = group.iter().map(|index| (*index, register(0, "1.5")));
        chain.add(slot, all.collect());
    }
    assert_eq!(chain.overview().candidates.len(), MAX_CANDIDATES);
    let user = WHALE + 1;
    assert_eq!(
        chain.refusal(user, register(0, "1.5")),
        StakeError::ListFull
    );
    chain.add(chain.tip.slot + 1, vec![(user, register(0, "1.6"))]);
    let candidates = chain.overview().candidates;
    assert_eq!(candidates.len(), MAX_CANDIDATES);
    assert!(candidates.contains(&address(user)));
    assert!((0..APPOINTED).all(|index| candidates.contains(&address(index))));
    // The one who had to go keeps its stake, and may try again with more
    let gone = spammers
        .iter()
        .find(|i| !candidates.contains(&address(**i)))
        .unwrap();
    assert_eq!(chain.stake(*gone), kisi("1.5"));
    assert_eq!(
        chain.refusal(*gone, delegate(*gone, "1")),
        StakeError::UnknownValidator
    );
    chain.add(chain.tip.slot + 1, vec![(*gone, register(9, "1"))]);
    assert_eq!(chain.stake(*gone), kisi("2.5"));
}

/// The finish line of this phase: forty years, and exactly a billion KISI.
#[test]
fn forty_years_end_with_exactly_the_total_supply() {
    // A month, to keep this short
    let month = if IN_BROWSER { 360 } else { 30 } * 14_400;
    let mut slow = rules();
    slow.period_slots = month;
    let mut chain = Chain::with_rules(slow);
    chain.delegate_to_all("200000");
    let mut slot = START + 2;
    let end = 40 * 365 * 14_400;
    let mut start = None;
    while start.is_none_or(|start| chain.tip.slot < start + end) {
        let all = (0..APPOINTED).map(|index| (index, StakeAction::CheckIn));
        chain.add(slot, all.collect());
        slot += month;
        start = chain.overview().rewards_from;
    }
    let supply = chain.supply.checked_add(chain.overview().emitted).unwrap();
    assert_eq!(supply, kisi("1000000000"));
    // `count_money` has found all of it. There is nothing left to pay
    let before = chain.overview().emitted;
    let all = (0..APPOINTED).map(|index| (index, StakeAction::CheckIn));
    chain.add(slot, all.collect());
    assert_eq!(chain.overview().emitted, before);
}

/// After this many blocks, every target has to come to the same state.
const CHECKED: u32 = 60;

/// Thousands of random steps. [`Chain::add`] counts the money after each block.
#[test]
fn no_order_of_events_creates_or_destroys_money() {
    let (mut seeds, blocks) = if IN_BROWSER {
        (1u64, CHECKED)
    } else {
        (4, 150)
    };
    if is_revised() && !IN_BROWSER {
        seeds = 12;
    }
    for seed in 0..seeds {
        // The later ones get the new rules on the way
        let mut chain = match seed {
            0..4 => Chain::new(),
            _ => Chain::with_upgrades(rules(), Some(START + 50 * seed)),
        };
        let mut counter = 0u64;
        let mut random = |limit: u64| {
            counter += 1;
            let hash = sha3_256(&[&[seed as u8], &counter.to_le_bytes()]);
            u64::from_le_bytes(*hash.first_chunk().unwrap()) % limit
        };
        chain.delegate_to_all("50000");
        let mut accepted = BTreeMap::new();
        for step in 0..blocks {
            if (seed, step) == (0, CHECKED - 1) {
                let root = chain.tip.state_root.map(|byte| format!("{byte:02x}"));
                let expected = if is_revised() {
                    "5e8598bb44c59818a9d281ba54ada7250a022d16c259f51b6e23c1598a25d7ca"
                } else {
                    "419b54164c1cc0c7b1c4a240612819ce5abe6ace05d01ac82f9af08994a2ab05"
                };
                assert_eq!(root.concat(), expected);
            }
            let slot = chain.tip.slot + 1 + random(4) + random(20) / 19 * 25;
            let mut actions = Vec::new();
            for _ in 0..=random(4) {
                let sender = random(u64::from(WHALE) + 11) as u32;
                let validator = random(14) as u32;
                let amount = format!("{}.{:03}", 1 + random(400), random(1_000));
                let action = match random(20) {
                    0..4 => delegate(validator, &amount),
                    4 => delegate(validator, &format!("{}", 1 + random(90_000))),
                    5..8 => undelegate(validator, Some(&amount)),
                    8 => undelegate(validator, None),
                    9..11 => StakeAction::Withdraw,
                    11 => register(random(52) as u8, &amount),
                    12 if random(4) == 0 => {
                        let proof = chain.double_vote(validator, chain.tip.slot);
                        StakeAction::Report(Box::new(proof))
                    }
                    _ => StakeAction::CheckIn,
                };
                let sender = match &action {
                    StakeAction::CheckIn => validator,
                    // Mostly somebody who can afford it
                    _ if random(3) == 0 => WHALE,
                    _ => sender,
                };
                actions.push((sender, action));
            }
            let new = chain.try_add(slot, actions);
            for tx in &new.block.transactions {
                let Action::Stake(action) = &tx.body.action else {
                    unreachable!()
                };
                let name = format!("{action:?}");
                let name = name.split([' ', '(']).next().unwrap().to_owned();
                *accepted.entry(name).or_insert(0) += 1;
            }
            if !new.block.transactions.is_empty() {
                chain.accept(&new);
            }
        }
        assert!(accepted.len() >= 5, "{accepted:?}");
        #[cfg(not(target_arch = "wasm32"))]
        println!("{accepted:?}, period {}", chain.overview().period);
    }
}

// What kips/kip-20.md changes. Where the old rules say something else, it is tested too.

impl Chain {
    /// One validator has so many votes that no election succeeds without it.
    fn with_a_large_one() -> Self {
        let mut chain = Self::new();
        let amounts = [(0, "400000"), (1, "100000"), (2, "100000"), (3, "100000")];
        let mut targets = amounts.map(|(i, a)| (address(i), kisi(a))).to_vec();
        targets.sort();
        chain.add(START + 1, vec![(WHALE, StakeAction::Delegate { targets })]);
        chain.check_in_all();
        chain.next_period(vec![(WHALE, delegate(2, "1"))]);
        chain
    }

    fn weight(&self, index: u32) -> Option<u64> {
        let validators = self.validators();
        let mut members = validators.members();
        let found = members.find(|(owner, _)| *owner == address(index));
        found.map(|(_, weight)| weight)
    }

    fn nonce(&self, index: u32) -> u64 {
        self.ledger().account(address(index)).unwrap().nonce
    }

    fn add_signed(&mut self, txs: Vec<Transaction>) -> NewBlock {
        let slot = self.tip.slot + 1;
        build_block(&self.spec, &self.tip, &self.store, slot, txs).unwrap()
    }

    fn check_in_without(&mut self, absent: u32) {
        let others = (0..APPOINTED).filter(|i| *i != absent);
        let others = others.map(|i| (i, StakeAction::CheckIn)).collect();
        self.add(self.tip.slot + 1, others);
    }
}

#[test]
fn nobody_keeps_votes_after_taking_back_the_stake() {
    // Exactly half is still enough
    for (taken, leaves) in [("200000", false), ("200000.000001", true), ("399000", true)] {
        let mut chain = Chain::with_a_large_one();
        assert_eq!(chain.weight(0), Some(400_000));
        let back = vec![(WHALE, undelegate(0, Some(taken)))];
        chain.add(chain.tip.slot + 1, back);
        for _ in 0..3 {
            chain.check_in_without(0);
            chain.next_period(vec![(WHALE, delegate(1, "1"))]);
        }
        let expected = (!leaves || !is_revised()).then_some(400_000);
        assert_eq!(chain.weight(0), expected, "{taken} are gone");
    }
}

#[test]
fn votes_without_stake_earn_nothing() {
    let mut chain = Chain::with_a_large_one();
    chain.add(
        chain.tip.slot + 1,
        vec![(WHALE, undelegate(0, Some("399000")))],
    );
    let (small, large) = (chain.stake(0), chain.stake(1));
    chain.check_in_all();
    let before = chain.overview().emitted;
    chain.next_period(vec![(WHALE, delegate(2, "1"))]);
    let gained = |index, before: Amount| chain.stake(index).units() - before.units();
    let (small_gain, large_gain) = (gained(0, small), gained(1, large));
    if is_revised() {
        // Each KISI earns the same
        let expected = large_gain / 100;
        assert!(
            small_gain.abs_diff(expected) < expected / 1_000,
            "{small_gain} {expected}"
        );
    } else {
        assert!(small_gain > 3 * large_gain);
    }
    // And the pool gets what is left
    assert!(chain.overview().emitted > before);
}

#[test]
fn new_stake_earns_from_the_next_election_on() {
    let mut chain = Chain::elected();
    chain.check_in_all();
    let late = (chain.tip.slot / PERIOD + 1) * PERIOD - 1;
    let more = vec![
        (WHALE + 1, delegate(0, "900")),
        (WHALE, delegate(2, "9000")),
    ];
    chain.add(late, more);
    let old = chain.delegated(WHALE, 0);
    chain.next_period(vec![(WHALE, delegate(1, "1"))]);
    let new = chain.delegated(WHALE + 1, 0);
    assert!(chain.delegated(WHALE, 0) > old);
    if !is_revised() {
        assert!(new > kisi("900"));
        return;
    }
    // Not a unit more, but the votes count already
    assert_eq!(new, kisi("900"));
    assert_eq!(chain.weight(2), Some(whole(chain.stake(2)) as u64));
    assert!(chain.weight(2) > Some(234_000));
    assert_eq!(chain.ledger().newcomers(address(0)).unwrap().shares, 0);
    chain.check_in_all();
    let before = (chain.delegated(WHALE, 0).units(), new.units());
    chain.next_period(vec![(WHALE, delegate(1, "1"))]);
    let after = (chain.delegated(WHALE, 0), chain.delegated(WHALE + 1, 0));
    let growth = |after: Amount, before: u128| (after.units() - before) * 1_000_000_000 / before;
    let (old, new) = (growth(after.0, before.0), growth(after.1, before.1));
    assert!(old > 0 && old.abs_diff(new) <= 1, "{old} and {new}");
}

#[test]
fn new_stake_can_be_taken_back_and_punished_like_any_other() {
    let mut chain = Chain::elected();
    let user = WHALE + 1;
    chain.add(chain.tip.slot + 1, vec![(user, delegate(0, "300"))]);
    chain.check_in_all();
    chain.next_period(vec![]);
    chain.add(chain.tip.slot + 1, vec![(user, delegate(0, "200"))]);
    let all = chain.delegated(user, 0);
    assert_eq!(
        chain.refusal(user, undelegate(0, Some("501"))),
        StakeError::NotDelegated
    );
    assert_eq!(
        chain.refusal(user, undelegate(0, Some("0.5"))),
        StakeError::AmountTooSmall
    );
    // The new part first, since it earns nothing yet
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(0, Some("50")))]);
    let left = all.checked_sub(kisi("50")).unwrap();
    assert!(left.units().abs_diff(chain.delegated(user, 0).units()) <= 2);
    if is_revised() {
        let waiting = chain.ledger().newcomers(address(0)).unwrap();
        assert!(waiting.money < kisi("152") && waiting.money >= kisi("150"));
    }
    // Then the other one as well
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(0, Some("250")))]);
    let left = left.checked_sub(kisi("250")).unwrap();
    assert!(left.units().abs_diff(chain.delegated(user, 0).units()) <= 4);
    chain.add(chain.tip.slot + 1, vec![(user, delegate(0, "100"))]);
    // A penalty takes a part of both
    let before = chain.delegated(user, 0);
    let proof = chain.double_vote(0, chain.tip.slot);
    let report = StakeAction::Report(Box::new(proof));
    chain.add(chain.tip.slot + 1, vec![(1, report)]);
    let after = chain.delegated(user, 0);
    let expected = before.units() / 100 * 95;
    assert!(after.units().abs_diff(expected) < 1_000);
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(0, None))]);
    assert_eq!(chain.delegated(user, 0), Amount::ZERO);
}

/// Nobody has to do anything for that, however long it takes.
#[test]
fn new_stake_joins_even_if_nobody_looks() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let user = WHALE + 1;
    chain.known.insert(address(5));
    chain.add(chain.tip.slot + 1, vec![(WHALE + 2, register(0, "50"))]);
    let quiet = WHALE + 2;
    chain.add(chain.tip.slot + 1, vec![(user, delegate(quiet, "70"))]);
    for _ in 0..4 {
        chain.check_in_all();
        chain.next_period(vec![(WHALE, delegate(1, "1"))]);
    }
    assert_eq!(chain.delegated(user, quiet), kisi("70"));
    assert_eq!(chain.staker(user).delegations.len(), 1);
    assert_eq!(chain.ledger().new_stakes(address(user)).unwrap(), []);
    // Twice in different periods, before anybody reads the first note
    chain.add(chain.tip.slot + 1, vec![(user, delegate(quiet, "7"))]);
    chain.add(chain.tip.slot + 1, vec![(quiet, undelegate(quiet, None))]);
    assert_eq!(chain.stake(quiet), kisi("77"));
    chain.add(chain.tip.slot + 1, vec![(user, undelegate(quiet, None))]);
    assert_eq!(chain.stake(quiet), Amount::ZERO);
}

#[test]
fn whoever_replaces_the_key_stops_voting() {
    // Before the upgrade or after it
    let early = [Some(START), Some(START + 2 * PERIOD)];
    for revised in if is_revised() { &early[..] } else { &[None] } {
        let mut chain = Chain::with_upgrades(rules(), *revised);
        // Enough to keep the old list if it counted as absent
        let amounts = [(0, "400000"), (1, "100000"), (2, "100000"), (3, "100000")];
        let mut targets = amounts.map(|(i, a)| (address(i), kisi(a))).to_vec();
        targets.sort();
        let stake = StakeAction::Delegate { targets };
        let pay = Action::Call {
            to: address(0),
            value: kisi("30"),
            input: vec![],
        };
        let txs = vec![
            chain.sign(WHALE, 0, pay),
            chain.sign(WHALE, 1, Action::Stake(stake)),
        ];
        let new = build_block(&chain.spec, &chain.tip, &chain.store, START + 1, txs).unwrap();
        chain.accept(&new);
        chain.check_in_all();
        chain.next_period(vec![]);
        assert_eq!(chain.weight(0), Some(400_000));

        let fresh = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 1);
        let new_key = fresh.public_key();
        let rotate = chain.sign(0, chain.nonce(0), Action::RotateKey { new_key });
        let new = chain.add_signed(vec![rotate]);
        assert_eq!(new.rejected, []);
        chain.accept(&new);
        // Until the next election, nothing can change
        assert_eq!(chain.weight(0), Some(400_000));
        for _ in 0..3 {
            chain.check_in_without(0);
            chain.next_period(vec![(WHALE, delegate(1, "1"))]);
        }
        if revised.is_none() {
            assert_eq!(chain.weight(0), Some(400_000));
            continue;
        }
        assert_eq!(chain.weight(0), None);
        assert!(!chain.overview().candidates.contains(&address(0)));
        let body = |action| TransactionBody {
            chain_id: CHAIN_ID,
            nonce: chain.nonce(0),
            sender: address(0),
            gas_limit: 3_000_000,
            max_fee_per_gas: Amount::from_units(1_000_000_000_000),
            max_tip_per_gas: Amount::ZERO,
            action: Action::Stake(action),
        };
        let back = fresh.sign(body(register(0, "1")), false, &[0; 32]);
        let refused = chain.try_signed(back);
        assert_eq!(refused, InvalidTransaction::Stake(StakeError::KeyReplaced));
        // Everybody gets their stake back
        chain.add(chain.tip.slot + 1, vec![(WHALE, undelegate(0, None))]);
        assert_eq!(chain.delegated(WHALE, 0), Amount::ZERO);
    }
}

#[test]
fn an_account_with_another_key_cannot_check_in() {
    if !is_revised() {
        return;
    }
    let mut chain = Chain::elected();
    let pay = Action::Call {
        to: address(0),
        value: kisi("10"),
        input: vec![],
    };
    let pay = chain.sign(WHALE, chain.nonce(WHALE), pay);
    let new = chain.add_signed(vec![pay]);
    chain.accept(&new);
    let fresh = Account::new(&SeedPhrase::from_entropy(&[0; 32]), 0, 1);
    let new_key = fresh.public_key();
    let rotate = chain.sign(0, chain.nonce(0), Action::RotateKey { new_key });
    let new = chain.add_signed(vec![rotate]);
    chain.accept(&new);
    let body = TransactionBody {
        chain_id: CHAIN_ID,
        nonce: chain.nonce(0),
        sender: address(0),
        gas_limit: 3_000_000,
        max_fee_per_gas: Amount::ZERO,
        max_tip_per_gas: Amount::ZERO,
        action: Action::Stake(StakeAction::CheckIn),
    };
    let refused = chain.try_signed(fresh.sign(body, false, &[0; 32]));
    assert_eq!(refused, InvalidTransaction::Stake(StakeError::KeyReplaced));
}

impl Chain {
    fn try_signed(&self, tx: Transaction) -> InvalidTransaction {
        let slot = self.tip.slot + 1;
        let new = build_block(&self.spec, &self.tip, &self.store, slot, vec![tx]).unwrap();
        new.rejected[0].1
    }
}

#[test]
fn a_commission_never_rises_while_others_have_stake_there() {
    let mut chain = Chain::new();
    let first = 1_000;
    let spammers: Vec<_> = (first..first + MAX_CANDIDATES as u32 - APPOINTED).collect();
    chain.known.extend(spammers.iter().map(|i| address(*i)));
    for (step, group) in spammers.chunks(20).enumerate() {
        let pay = group.iter().enumerate().map(|(position, index)| {
            let nonce = (step * 20 + position) as u64;
            let (to, value, input) = (address(*index), kisi("40"), Vec::new());
            chain.sign(WHALE, nonce, Action::Call { to, value, input })
        });
        let (slot, txs) = (2 * step as u64 + 1, pay.collect::<Vec<_>>());
        let new = build_block(&chain.spec, &chain.tip, &chain.store, slot, txs).unwrap();
        chain.accept(&new);
    }
    chain.delegate_to_all("5");
    for group in spammers.chunks(20) {
        let amount = |i: &u32| if *i == first { "1.5" } else { "3" };
        let all = group.iter().map(|i| (*i, register(5, amount(i))));
        chain.add(chain.tip.slot + 1, all.collect());
    }
    let other = WHALE + 2;
    chain.add(chain.tip.slot + 1, vec![(other, delegate(first, "1"))]);
    // Somebody with more stake takes its place
    chain.add(chain.tip.slot + 1, vec![(WHALE + 1, register(0, "3"))]);
    assert!(!chain.overview().candidates.contains(&address(first)));
    if !is_revised() {
        chain.add(chain.tip.slot + 1, vec![(first, register(50, "3"))]);
        assert_eq!(chain.validator(first).commission, 50);
        return;
    }
    assert_eq!(
        chain.refusal(first, register(6, "3")),
        StakeError::CommissionRaised
    );
    // Less is fine, and so is more once nobody else is there
    let mut lower = chain.clone_at_tip();
    lower.add(lower.tip.slot + 1, vec![(first, register(4, "3"))]);
    assert_eq!(lower.validator(first).commission, 4);
    chain.add(chain.tip.slot + 1, vec![(other, undelegate(first, None))]);
    chain.add(chain.tip.slot + 1, vec![(first, register(50, "3"))]);
    assert_eq!(chain.validator(first).commission, 50);
}

impl Chain {
    fn clone_at_tip(&self) -> Self {
        Self {
            spec: self.spec.clone(),
            store: self.store.clone(),
            tip: self.tip.clone(),
            supply: self.supply,
            known: self.known.clone(),
        }
    }
}
