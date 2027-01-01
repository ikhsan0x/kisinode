---
kip: 20
title: Stricter rules for stake, random numbers and names
kind: Chain
status: Draft
created: 2027-01-01
requires: 4, 10, 11, 14
---

## Summary

One upgrade with eight small changes. Votes and rewards follow the stake more closely, nobody can choose a random number by choosing what goes into a block, a request for random numbers always gets its answer, and a name cannot be taken while somebody registers it.

## Reason

All of these were reproduced on a local network with the rules of today.

| # | What is possible today | Result of the experiment |
|---|---|---|
| 1 | If a block shows no link, its number depends on the id of the block before. Whoever builds that one can try many versions of it | All 8 results of a draw were within reach after 22 versions |
| 2 | The same number is the seed for the turns of the next validators | The same |
| 3 | A validator takes back its stake, does not check in, and keeps its votes if it has 1/3 of them | 1,006 KISI kept the votes of 400,000, five periods later, with 399,000 KISI paid back. One more period paid 77 KISI to these 1,006 |
| 4 | A validator replaces the key of its account, but the old one keeps signing blocks and votes | Still so after three elections |
| 5 | Whoever builds blocks sees a name that somebody registers, and takes it | Done 6 seconds later |
| 6 | The answer to a request is fixed, but it is thrown away if it cannot be delivered within 255 blocks | 680 other requests for about 17 KISI were enough |
| 7 | Stake from the last slot of a period gets the rewards of the whole period | 900 KISI earned as much per KISI as stake that was there all the time |
| 8 | A validator that had to leave a full list registers again with a higher commission | From 0% to 50%, while others still had stake there |

## Rules

**The upgrade.** `"revised": true` in an entry of `upgrades`. It needs `services`, and a gas limit of at least 45 million from then on, or the largest callback for random numbers would not fit next to what its contract writes down. Everything below starts with the first block whose slot is the one of this entry or later, and never ends. Programs that do not know it stop there. Before that, every block has the same result as without this KIP. The fingerprint of the rules only changes from that slot on, by one more step like the ones before: `T("KISI-v1/revised-upgrades", fingerprint ‖ slot as u64)`.

### Random numbers

1. **Without a link**, `mix = T("KISI-v1/random-mix-without-link", mix of the previous block ‖ height as u64)`. With a link, nothing changes.
2. **What the chain remembers.** The contract storage of `0x4b03` also keeps, for each of the last 256 blocks, the height of the newest block until then that has shown a link, and the number of the newest such block.
3. **Old or new.** The function `0x4b04` takes a height as a word of 32 bytes, and answers with the height of the newest block until that one that has shown a link. It answers zero if there is none since the upgrade, or if the height is not one of the last 256 including the current one. It costs 2,100 gas. So a number is a new one if the answer is the same height.
4. **Turns of the validators.** The seed is the number of the newest block before the election that has shown a link. If there is none since the upgrade, it is the number of the last block. If nobody shows a link for a whole period, the seed stays, and the turns still differ because every slot has its own hash.

### Stake

5. **Who counts as leaving.** An absent validator also counts as agreeing to leave if its stake is **below half** of the weight of its votes, if it is no longer a candidate, or if its account has another key.
6. **Rewards** use the weight or the current stake, whichever is less. The rest of the share goes to the community pool, like the share of those who are absent.
7. **New stake waits.** What somebody delegates gets its first rewards for the period after the next election. Until then it lies in a pot of its own, one for each validator. It counts for the smallest stake, for the place in a full list, and for penalties, and it can be taken back with the usual waiting time. In the first block of a period, after the rewards and before the election, these pots join the others. So it adds votes as early as before.
8. **Another key.** An election leaves out every validator whose account has another key than the one it votes with, and takes it off the list of candidates. This also applies to those who replaced their key before the upgrade. Such an account cannot check in, and cannot register again, as before. Its stake, and that of others, can be taken back as usual.
9. **Commission.** Whoever registers again cannot ask for more than the last time, as long as anybody else has stake there.

### Random numbers on request

The code at the address of [KIP-11](kip-11.md) is replaced. Its storage, its balance and all requests stay.

10. **An answer that is fixed never ends.** The deciding block of a request is the first block **with a link** of its builder until which enough different builders have shown one. In that block, the contract stores the number. The request is answered with it, no matter how long the delivery takes. It only ends without an answer if none of the 255 blocks after it decides.
11. **At most 64 waiting requests** for each requester. One more fails with `TooManyRequests()`. `waitingOf(address)` tells how many there are. Requests from before the upgrade are not counted.
12. **Requests from before the upgrade** that a block before it has decided are answered with the number of that block, as long as the chain knows it. That is 256 blocks, so it ends as early as with the old code.

### Names

The code at the address of [KIP-14](kip-14.md) is replaced. Its storage stays.

13. **`register` needs a commitment that is at least 60 seconds old**, and in an earlier block, as before. Too early, it fails with `CommitmentTooNew(uint256 readyAt)`.

## Decisions

- **Half of the weight, not more.** A higher limit, such as 90%, would help somebody who keeps the check-ins of others out of the blocks: they delegate a little to a victim, take it back after the election, and the victim counts as leaving. With half, they need as much stake as the victim has.
- **60 seconds, but no number of blocks.** A quiet network makes no blocks, so three blocks could take half an hour. Time is enough: a thief has to keep the waiting `register` out of every block for a minute, which is ten turns in a row. Whoever can do that has 1/3 of the votes, and can stop the network anyway.
- **New code at the old addresses.** At a new address, every name, every primary name and the links from other contracts would have to move, and contracts that know the old address would stay with the old rules. Nobody can replace such code alone: it needs this upgrade, and more than 2/3 of the votes that run it. This was always true for every rule of the chain.
- **The contract writes down a number only if it decides something**, and uses the same places again. New data costs 228,000 gas for each slot, which would leave too little for the callbacks.
- **A pot for new stake**, and not a price that already contains the rewards so far. That would have needed no new data, but 100 KISI would have been worth 99 right after delegating.
- **The limit for requests is not a guard against somebody with many contracts.** It keeps one busy contract from holding up the others. What makes throwing away impossible is rule 10.

## Effect on what exists

- **Names:** all stay, with their owners, targets and ends. Registering takes about a minute longer. Somebody who is between the two steps at the moment of the upgrade may have to wait, and can then go on.
- **Requests that wait** are answered. Blocks from before the upgrade are read from the old place.
- **Tools:** `kisi_getRules` has `revised`, and the delegations of `kisi_getStaker` have `waiting`, which is the part that earns nothing yet.
- **Delegations:** nothing changes for stake that is there already. New stake starts to earn up to an hour later.
- **Validators that replace the key of their account** lose their place for good, because the address of a validator belongs to its first key. Whoever wants to go on needs a new wallet. A wallet that offers to replace a key has to say that. The one of Kisinode does not offer it.
- **Nodes** need the new program before the slot of the upgrade, validators at least 24 hours before.

## Security

- **A validator can still leave out its turn** if it does not like the number that it is about to show. KIP-4 describes that, and it stays.
- **Numbers without a link are known one block earlier.** Everybody can calculate them from the one before. They were never safe against the builder, and now contracts can tell with rule 3.
- **Up to twice the votes of the stake.** Somebody with 1/3 of the votes who takes back just less than half stays above the limit in rule 5. At least half of the weight can still be punished.
- **The old key of a validator votes until the next election**, which is usually within an hour. A certificate needs the same list for every slot of a height, so it cannot be sooner. If the others do not have the smallest total stake of the network without it, the old list stays, as before this KIP.
- **More than 1/3 of the votes** can still keep the name of somebody else out of blocks.

## Tests

`core/tests/revised.rs` runs all tests of `staking.rs` and `services.rs` with these rules, and `chain/tests/network_revised.rs` all simulations of `network.rs`. Each of these tests shows the old behavior with the old rules, and the new one with the new rules:

| # | Test |
|---|---|
| 1 | `nobody_chooses_the_number_of_a_block_without_a_link`, `contracts_can_tell_new_numbers_from_old_ones` |
| 2 | `blocks_without_a_link_do_not_change_the_turns` |
| 3 | `nobody_keeps_votes_after_taking_back_the_stake`, `votes_without_stake_earn_nothing` |
| 4 | `whoever_replaces_the_key_stops_voting`, `an_account_with_another_key_cannot_check_in` |
| 5 | `nobody_takes_a_name_while_somebody_registers_it` |
| 6 | `a_result_that_is_known_is_always_delivered`, `one_requester_cannot_fill_the_queue`, `new_decisions_never_hold_up_the_queue` |
| 7 | `new_stake_earns_from_the_next_election_on`, `new_stake_can_be_taken_back_and_punished_like_any_other`, `new_stake_joins_even_if_nobody_looks` |
| 8 | `a_commission_never_rises_while_others_have_stake_there` |

For the upgrade itself: `nothing_is_lost_at_the_upgrade`, `no_order_of_events_creates_or_destroys_money` with the upgrade on the way, `older_nodes_recognize_the_upgrade`, and `stricter_rules_start_while_the_network_runs_and_some_are_late`. Every rule was broken on purpose, to see that one of them notices.
