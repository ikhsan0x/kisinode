//! Tries out every possible order of events in a small network: four validators,
//! one of which cheats, over a few slots.
//!
//! Messages may arrive in any order, late, or never. The cheater votes for
//! everything at once, proposes whatever it likes, and tells everyone something
//! else. Honest validators may crash at any moment and keep only what they have
//! stored. Two different blocks must never both become final.
//!
//! Too slow and pointless in a browser, since nothing here depends on the target.

use std::collections::{BTreeMap, BTreeSet};

use kisi_core::{Weights, consensus::VoteKind, crypto::Hash};
use stateright::{Checker, Model, Property};

use crate::{Decision, Memory, Polka, Voter};

const VALIDATORS: u16 = 4;

struct Network {
    cheater: u16,
    weights: Weights,
    /// Last slot. The first one is 0.
    last_slot: u64,
    crashes: u8,
    /// Whether the clock of a validator is wrong after a crash.
    clock_goes_back: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct State {
    /// `None` once a validator has seen a final block.
    voters: BTreeMap<u16, Option<Voter<()>>>,
    crashes_left: u8,
    /// Everything honest validators have ever sent.
    proposals: BTreeSet<Proposal>,
    votes: BTreeMap<(VoteKind, u64, Hash), BTreeSet<u16>>,
    /// Whether some validator gave up its lock for another block. Only shows that
    /// this search reaches such cases.
    switched: bool,
}

/// Slot, block, and slot of the polka.
type Proposal = (u64, Hash, Option<u64>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    StartSlot(u16),
    /// It is this validator's turn, and it has transactions.
    Propose(u16),
    Receive(u16, Proposal),
    /// Votes only matter once there are enough, so they arrive all at once.
    Count(u16, VoteKind, u64, Hash),
    Crash(u16),
}

/// A block that validator `slot % 4` builds in `slot`. The cheater builds two.
fn block(slot: u64, variant: u8) -> Hash {
    let mut id = [0; 32];
    (id[0], id[1]) = (slot as u8, variant);
    id
}

impl State {
    /// Validators whose votes for this block can be shown to anyone. The cheater
    /// votes for everything.
    fn voted(&self, cheater: u16, vote: (VoteKind, u64, Hash)) -> BTreeSet<u16> {
        let honest = self.votes.get(&vote).into_iter().flatten().copied();
        honest.chain([cheater]).collect()
    }

    fn final_blocks(&self, network: &Network) -> BTreeSet<Hash> {
        let decided = self.votes.keys().filter(|vote| {
            vote.0 == VoteKind::Precommit && network.decides(&self.voted(network.cheater, **vote))
        });
        decided.map(|(_, _, block)| *block).collect()
    }

    /// Lets a validator act on what it knows, and sends the votes.
    fn act(&mut self, number: u16) {
        let Some(Some(voter)) = self.voters.get_mut(&number) else {
            return;
        };
        loop {
            let locked = voter.memory().lock.as_ref().map(|lock| lock.block);
            match voter.decide() {
                Some(Decision::Vote { kind, slot, block }) => {
                    self.switched |=
                        kind == VoteKind::Precommit && locked.is_some_and(|b| b != block);
                    voter.add_vote(kind, slot, number, block, ());
                    let votes = self.votes.entry((kind, slot, block)).or_default();
                    votes.insert(number);
                }
                Some(Decision::Final { .. }) => {
                    self.voters.insert(number, None);
                    return;
                }
                None => return,
            }
        }
    }
}

impl State {
    /// Forgets what cannot influence anything anymore. Otherwise the same
    /// situation would be searched thousands of times.
    fn simplify(&mut self, network: &Network) {
        for voter in self.voters.values_mut().flatten() {
            // Votes had their effect as soon as there were enough. Keeping them
            // would only stop the cheater from voting for something else
            voter.votes.clear();
            let slot = voter.slot;
            voter.proposals.retain(|other, _| *other >= slot);
            let polkas = [&mut voter.valid, &mut voter.memory.lock];
            for polka in polkas.into_iter().flatten() {
                polka.votes.clear();
            }
        }
        if network.crashes == 0 {
            // Nobody will ever look at a slot again that everyone has left
            let voters = self.voters.values().flatten();
            let waiting: BTreeSet<_> = voters
                .filter(|voter| !voter.has_proposal(voter.slot))
                .map(|voter| voter.slot)
                .collect();
            let first = waiting.first().copied().unwrap_or(u64::MAX);
            self.proposals.retain(|(slot, ..)| *slot >= first);
        }
    }
}

impl Network {
    fn decides(&self, voters: &BTreeSet<u16>) -> bool {
        self.weights.majority(voters.iter().copied()).is_some()
    }

    fn proposer(&self, slot: u64) -> u16 {
        (slot % u64::from(VALIDATORS)) as u16
    }

    /// What the cheater can propose in `slot`: two new blocks and every older one,
    /// with every proof that exists.
    fn lies(&self, state: &State, slot: u64) -> Vec<Proposal> {
        let mut lies = vec![(slot, block(slot, 0), None), (slot, block(slot, 1), None)];
        for (kind, earlier, block) in state.votes.keys() {
            let vote = (*kind, *earlier, *block);
            if *kind == VoteKind::Prevote && *earlier < slot {
                lies.push((slot, *block, None));
                if self.decides(&state.voted(self.cheater, vote)) {
                    lies.push((slot, *block, Some(*earlier)));
                }
            }
        }
        lies
    }
}

impl Model for Network {
    type State = State;
    type Action = Action;

    fn init_states(&self) -> Vec<State> {
        let honest = (0..VALIDATORS).filter(|number| *number != self.cheater);
        let voters = honest.map(|number| {
            let voter = Voter::new(Some(number), self.weights.clone(), 0, Memory::default());
            (number, Some(voter))
        });
        vec![State {
            voters: voters.collect(),
            crashes_left: self.crashes,
            proposals: BTreeSet::new(),
            votes: BTreeMap::new(),
            switched: false,
        }]
    }

    fn actions(&self, state: &State, actions: &mut Vec<Action>) {
        for (number, voter) in &state.voters {
            let (number, Some(voter)) = (*number, voter) else {
                continue;
            };
            let slot = voter.slot();
            if slot < self.last_slot {
                actions.push(Action::StartSlot(number));
            }
            if self.proposer(slot) == number && voter.may_propose() {
                actions.push(Action::Propose(number));
            }
            if !voter.has_proposal(slot) {
                let honest = state.proposals.iter().filter(|p| p.0 == slot).copied();
                let mut proposals: Vec<_> = honest.collect();
                if self.proposer(slot) == self.cheater {
                    proposals.extend(self.lies(state, slot));
                }
                let receive = |proposal| Action::Receive(number, proposal);
                actions.extend(proposals.into_iter().map(receive));
            }
            for (kind, slot, block) in state.votes.keys() {
                let vote = (*kind, *slot, *block);
                let known = voter.blocks.contains(block);
                if known && self.decides(&state.voted(self.cheater, vote)) {
                    actions.push(Action::Count(number, *kind, *slot, *block));
                }
            }
            if state.crashes_left > 0 {
                actions.push(Action::Crash(number));
            }
        }
    }

    fn next_state(&self, last: &State, action: Action) -> Option<State> {
        let mut state = last.clone();
        let number = match action {
            Action::StartSlot(number)
            | Action::Propose(number)
            | Action::Receive(number, _)
            | Action::Count(number, ..)
            | Action::Crash(number) => number,
        };
        let cheater = self.cheater;
        // Validators sign for one block, so the proof holds only as many as needed
        let proof = |kind, slot, block| {
            let voted = last.voted(cheater, (kind, slot, block)).into_iter();
            let enough = self.weights.majority(voted).unwrap_or_default();
            enough
                .into_iter()
                .map(|n| (n, ()))
                .collect::<BTreeMap<_, _>>()
        };
        let voter = state.voters.get_mut(&number)?.as_mut()?;
        match action {
            Action::StartSlot(_) => voter.start_slot(voter.slot() + 1),
            Action::Propose(_) => {
                let slot = voter.slot();
                let polka = voter.valid().cloned();
                let new = polka.as_ref().map_or(block(slot, 0), |polka| polka.block);
                state
                    .proposals
                    .insert((slot, new, polka.as_ref().map(|polka| polka.slot)));
                voter.add_block(new);
                voter.add_proposal(slot, new, polka);
            }
            Action::Receive(_, (slot, block, polka)) => {
                let polka = polka.map(|slot| Polka {
                    slot,
                    block,
                    votes: proof(VoteKind::Prevote, slot, block),
                });
                voter.add_block(block);
                voter.add_proposal(slot, block, polka);
            }
            Action::Count(_, kind, slot, block) => {
                for validator in proof(kind, slot, block).into_keys() {
                    voter.add_vote(kind, slot, validator, block, ());
                }
            }
            Action::Crash(_) => {
                state.crashes_left -= 1;
                let memory = voter.memory().clone();
                let locked = memory.lock.as_ref().map(|lock| lock.block);
                let slot = if self.clock_goes_back { 0 } else { voter.slot };
                *voter = Voter::new(Some(number), self.weights.clone(), slot, memory);
                locked.into_iter().for_each(|block| voter.add_block(block));
            }
        }
        state.act(number);
        state.simplify(self);
        (state != *last).then_some(state)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("only one block becomes final", |network, state: &State| {
                state.final_blocks(network).len() <= 1
            }),
            // Show that the search is not empty
            Property::sometimes("a block becomes final", |network, state: &State| {
                state.final_blocks(network).len() == 1
            }),
            Property::sometimes("a validator changes its lock", |_, state: &State| {
                state.switched
            }),
        ]
    }
}

fn search(network: Network) -> impl Checker<Network> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let checker = network.checker().threads(threads).spawn_dfs().join();
    println!("{} different situations", checker.unique_state_count());
    checker
}

fn network(cheater: u16, last_slot: u64) -> Network {
    weighted([1; 4], cheater, last_slot)
}

fn weighted(weights: [u64; 4], cheater: u16, last_slot: u64) -> Network {
    Network {
        cheater,
        weights: weights.to_vec().into(),
        last_slot,
        crashes: 0,
        clock_goes_back: false,
    }
}

/// Slots 0 to 2 belong to validators 0 to 2, so validator 3 never proposes.
#[test]
fn one_cheater_cannot_make_two_blocks_final() {
    for cheater in [2, 3] {
        search(network(cheater, 2)).assert_properties();
    }
}

/// The remaining cases, which take half a minute. Run them after every change of
/// the rules: `cargo test -p kisi-consensus -- --ignored`
#[test]
#[ignore = "slow"]
fn a_cheater_with_an_early_slot_changes_nothing() {
    for cheater in [0, 1] {
        search(network(cheater, 2)).assert_properties();
    }
}

#[test]
fn crashes_do_not_help_the_cheater() {
    let mut crashing = network(0, 1);
    crashing.crashes = 2;
    crashing.clock_goes_back = true;
    let checker = search(crashing);
    checker.assert_no_discovery("only one block becomes final");
}

/// The cheater has as much stake as possible.
#[test]
fn uneven_stakes_do_not_help_the_cheater() {
    for (weights, cheater) in [
        // Decide together: 0 with 1 and any other one, or 1, 2 and 3
        ([4, 5, 3, 1], 0),
        // Exactly one third, so the others are two halves with the cheater in between
        ([3, 3, 2, 1], 0),
    ] {
        let network = weighted(weights, cheater, 1);
        let checker = search(network);
        checker.assert_no_discovery("only one block becomes final");
        checker.assert_any_discovery("a block becomes final");
    }
}

#[test]
#[ignore = "slow"]
fn uneven_stakes_are_safe_for_longer() {
    for (weights, cheater) in [([4, 5, 3, 1], 0), ([3, 3, 2, 1], 0), ([3, 6, 3, 1], 2)] {
        let network = weighted(weights, cheater, 2);
        search(network).assert_no_discovery("only one block becomes final");
    }
}

/// Proves that this search would notice a mistake: a cheater with more than a third
/// can tell two halves of the network to decide on their own.
#[test]
fn a_cheater_with_too_much_stake_would_be_noticed() {
    let checker = search(weighted([3, 2, 1, 1], 0, 1));
    assert!(checker.discovery("only one block becomes final").is_some());
}
