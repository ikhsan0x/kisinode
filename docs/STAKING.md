# Staking

Who becomes a validator, where rewards come from, and when stake is lost.

| Code | Content |
|---|---|
| `core/src/staking/` | All rules about money: delegations, elections, rewards, penalties, schedule of the emission. `waiting.rs` has the stake that is new |
| `core/src/validators.rs` | Weight of the votes, and whose turn it is to propose |
| `chain/src/duties.rs` | Check-ins and reports that a validator node sends by itself |
| `chain/src/claim.rs` | Which one of several devices with the same wallet may vote |
| `chain/src/stakes.rs` | Numbers for the website, RPC and the command line |

## In short

- Votes and turns follow the **stake**. It comes from the owner of the validator and from anybody who **delegates** KISI to it.
- Time is divided into **periods** of one hour. The first block of a period pays the rewards of the one before, and elects the validators for the blocks after it.
- A validator that cheats loses 5% of its stake, including what others have delegated, and can never be a validator again. One that is offline pays no penalty, but gets no rewards.

## Numbers

| What | Value | Place |
|---|---|---|
| Period | 600 slots (1 hour) | upgrade |
| Active validators | 16 at most, those with the largest stake | upgrade |
| Smallest stake of a validator | 1,000 KISI, delegations count | upgrade |
| First election | 4 validators that have checked in, with 100,000 KISI together | upgrade |
| Withdrawing | Takes 168 periods (7 days) | upgrade |
| Refilling the faucet | Up to 5,000 KISI every period, from the pool | upgrade |
| Fee for registering | 10 KISI, for the pool | code |
| Smallest delegation | 1 KISI | code |
| Commission | 0-50%, fixed when registering. Somebody who had to leave a full list and registers again cannot ask for more while others have stake there ([KIP-20](../kips/kip-20.md)) | code |
| Per account | 16 validators, and 16 withdrawals that wait | code |
| Candidates | 128. If the list is full, the smallest stake makes room | code |
| Rewards | 70% for validators and delegators, 30% for the community pool | code |
| Penalty | 5%. A tenth of it goes to the reporter, the rest to the pool | code |

"Upgrade" means that the number is in `staking` of `web/static/network.json` and can differ on other networks.

## Delegations

- All stake of one validator is in one **pot**. Every owner holds a number of shares. Rewards raise the value of all shares and penalties lower it, so neither has to touch every owner.
- Rewards are added to the delegation right away. The commission goes to the balance of the validator.
- KISI that is taken back moves to another pot (one per validator and period), and can still be punished until its waiting time is over. Otherwise people could cheat and leave.
- If less than 1 KISI of a delegation would remain, all of it is taken back.

### New stake

From the upgrade with [KIP-20](../kips/kip-20.md) on, what somebody delegates earns nothing in the period that is running. Before, KISI from its last slot got the rewards of the whole period.

- New stake lies in **a pot of its own**, one for each validator. It can be punished and taken back like the rest, and a withdrawal takes from it first.
- At the next election, the pot becomes a part of the others, before the votes are counted. So it adds votes as early as before.
- Nobody knows all of its owners at that moment. So a **note** stays in the state: how many shares the whole pot has become. Each account reads it when something happens to its stake, and the last one deletes it. `Settled` shows others what an account has, as if it had read all of its notes.

## Changing the validators

In the first block of every period, before its transactions:

1. **Rewards** are paid by the weight in the period that has just ended. The part of validators that did not check in goes to the pool. From the upgrade with [KIP-20](../kips/kip-20.md) on, a validator whose stake is smaller than its weight by now gets only what the stake earns.
2. **Election.** Candidates that have checked in and have enough stake are sorted by stake, and the first 16 are taken. The weight of their votes is their stake in whole KISI.
3. **The faucet** is refilled from the pool.

The old validators still decide on this block. The new ones begin with the next one, so one height always uses one list.

The old list **stays** in any of these cases:

- The owners of 1/3 of the weight or more have not checked in. Otherwise somebody who can hold back the check-ins of others could take over the chain. Validators that have taken back their stake or were banned count as agreeing to leave. From the upgrade with [KIP-20](../kips/kip-20.md) on, so does one whose stake is below half of its votes, and one that is no longer a candidate.
- The total stake of the new list is below the limit of the first election.
- The people are the same, and the share of nobody has changed by 0.1% or more. Every change makes nodes that catch up ask one more time.

**Whose turn it is** comes from a hash of a seed and the number of the slot, divided by weight. The seed is a hash of the id of the last block in the period before. Whoever builds that block can influence the order a little by choosing its content. That gives no additional votes. From the upgrade with [KIP-4](../kips/kip-4.md) on, the seed is the random number of that block, so its content no longer matters. That was not true if its builder had no link to show. From the upgrade with [KIP-20](../kips/kip-20.md) on, the seed is the number of the newest block with a link.

### From appointed to elected validators

On the public test network, stake can be delegated since slot 4800 (December 25, 2026, 05:20 UTC).

From the slot of the upgrade on, stake can be locked and validators can register, but the validators of the genesis still decide. They are registered automatically with a commission of 0%. The first election happens at the start of the first period in which its conditions are met, without anybody restarting a program. Rewards are counted from then on. On the public network that was block 149 on December 25, 2026, with 900,000 KISI delegated to four validators.

## Another key

A validator votes with the first key of its account, since its address belongs to that one. From the upgrade with [KIP-20](../kips/kip-20.md) on, an account that has replaced its key loses its place at the next election, for good: somebody else may know the old one. Until then, the old key still votes. The stake can be taken back as usual.

## Checking in

Validators send one transaction per period to check in, from the middle of the period on. It is free, because the balance of a validator may be zero, and possible only once per period.

Why not just record who has voted? The certificate is not a part of the block. Adding it would make every block up to 53 KB larger, and a list of names without signatures could be made up by the proposer.

The highest price of a check-in names what the validator runs on: a server, a browser on a computer or a phone, or the app ([KIP-9](../kips/kip-9.md)). KisiScan and the wallet show that, and the share of hours with a check-in as the uptime.

From the upgrade with [KIP-4](../kips/kip-4.md) on, a check-in also shows the last link of the secrets of that validator. They become the random numbers of the blocks that it builds later. The program does all of this by itself, and needs nothing but the wallet for it.

Checking in also gives a quiet chain a few blocks per hour. So if there is no block for more than about one and a half hours, something is wrong.

## Penalties

Only one thing is punished: **two different votes** with the same key, for the same kind, height and slot. The proof is two signatures, so nobody can forge it. Validator nodes report it by themselves, for free.

- 5% of the stake, and of everything on its way back, is lost. The validator is banned forever. Delegators can take back the rest.
- A proof is valid for 7 days, as long as withdrawing takes.
- Proposing a wrong block is not punished, only ignored.

An honest program never votes twice, not even after a crash. There is only one danger: **the same wallet running on two machines**. Therefore:

- A node with an empty data folder only listens for one and a half periods before it votes, if its validator is elected.
- A node that sees a vote with its own key that it did not make stops voting at once.

Both help, but neither is a guarantee. Turn off the old machine before you start the new one.

### Validators in browsers

The web app also runs validators (`/app/validator/run`). There, the same wallet is easily open on a computer and a phone, and the storage can vanish at any time. So the rules are stricter, and **the chain decides which device may vote**:

1. A key can check in only once per period, and every device adds a random number to its check-ins. So everybody sees whose check-in was included.
2. A device only votes if the validator was elected because of **its own** check-in. If its storage is gone, it does not know its check-ins anymore, and has to wait for the next election.
3. As soon as the check-in of another device follows, it stops. The device that votes already checks in first, so a newcomer does not push it out.
4. Every vote is on the disk (`durability: 'strict'`) before any message leaves the device. If writing fails, the validator stops.
5. Whoever opens the storage takes it over (`chain()` in `web/src/lib/node/storage.ts`). A tab that was asleep meanwhile cannot write anymore, and so cannot vote.

At most one device can satisfy rule 2 for any block, so two of them never vote against each other. This does not include servers: they follow the simpler rules above, so do not use the wallet of a server in a browser.

**Stopping** has two ways. *Properly*: the validator does not check in anymore, but votes until it is out of the list. That takes until the end of the period, or of the next one if it has checked in already. A quiet chain adds up to half a period, because the next election needs a block. *At once*: no penalty, but its votes are missing and the rewards of that period are lost. A validator with 1/3 of the votes or more cannot leave properly, because no election succeeds without it.

If the page closes, the others wait for its votes until the next election. After it is opened again, the user has to unlock the wallet, because the key is never stored.

## Emission

- 101,500,000 KISI in the first year, then 10% less every year for 40 years. A year has 365 days, counted in slots, so a network that stops does not make the schedule longer.
- The last year pays everything that is left. The balances of the genesis and the whole emission are exactly 1,000,000,000 KISI together.
- The total emission is always calculated from the start (`emitted_after`), so rounding never adds up. What rounding leaves goes to the pool.
- Rewards are large at first: about 278,000 KISI per day, while the genesis has only 1,000,000 KISI. That is why the website shows KISI per day, and not percent per year.

### Validators on servers

`web/static/install.sh` sets up the program as a systemd service with a user of its own. The node opens no port to the internet. `--dashboard` adds a page for the operator, on this machine only (`127.0.0.1:5476`), which is part of the program (`dashboard/`, `node/src/dashboard/`).

- **The wallet is on the server together with its password**, or it could not start by itself after a restart. Whoever becomes root there can take it. So use a wallet that is only for the validator.
- **The dashboard cannot send KISI to anybody, and never shows the words.** It can only register, add, withdraw and claim stake of this wallet, and stop or start the validator. Somebody who breaks in could stop it or withdraw the stake, but not steal it.
- A login code of 128 random bits, of which only the hash is stored. Wrong ones are refused after five tries per minute, and the right one always works, so that strangers cannot lock the operator out. Sessions last 12 hours. Browsers send cookies to every port of `localhost`, so the page also sends a second secret that only it can read. Fingerprints (passkeys) are optional, and adding one needs the code.
- **A passkey only guards the name that it was added under**, such as `localhost` or the public name. Under a name that has one, every action and the removal of a passkey need a fingerprint or the code. Under a name without one, a session is enough, and so it is at `127.0.0.1` and `[::1]`, which can have none. Removing a passkey ends every other session.
- An action is not signed with a higher fee than the one that was shown.
- Passkeys use P-256, because browsers have nothing else, so they are not safe from quantum computers. Votes and transactions do not depend on them.
- It only answers to `localhost` and to one name of the operator, and only to pages from there. It offers nothing of the API of the node.
- `kisinode dashboard connect` puts it under a name at Cloudflare, through a tunnel from the inside: first the login of Cloudflare Access, then the tunnel, and the DNS record last, so it is never open without a guard. The API token is only kept in memory. Cloudflare can see what the page shows. **The routes of the tunnel are kept at Cloudflare**, so whoever gets into that account can lead it to any program that listens on this machine only. Protect the account with a second factor. Connecting again with other email addresses ends all open logins at Cloudflare. Make a new login code too if somebody is no longer on the list.
- *Stop* leaves properly, like in browsers, and stays that way after a restart.

## Becoming a validator

Takes 1,000 KISI, your own or delegated, and a device that is always on: a browser with the page "Run a validator" of the web app, or a PC or server with this program. For a Linux server, there is a [tutorial](https://kisinode.kevincode.space/run-validator) with an installer (`web/static/install.sh`).

```bash
kisinode wallet create validator.kisi          # keep its 24 words
kisinode join data --wallet validator.kisi     # leave it running
# in another terminal, once the wallet has KISI:
kisinode stake register validator.kisi 1000 --commission 5
kisinode stake show
```

The validator joins in the period after its first check-in, which takes about two hours at most. If the PC is turned off, it leaves the list in the next period, and comes back by itself afterwards.

Other commands are `kisinode stake delegate`, `withdraw` and `claim`. Without an address, `delegate` gives all active validators the same. If `--node` names another computer, it only lists them, since that node could name whomever it likes.

## RPC

| Method | Content |
|---|---|
| `kisi_getValidators` | All candidates, the next period, rewards per day |
| `kisi_getStaker(address)` | Delegations and withdrawals of one account. `waiting` is the part of a delegation that earns nothing before the next election |
| `kisi_getBlock(block)` | Everything about a block: who signed it, every transaction with its kind, stakes and events, and the new balance of every account that it has touched |
| `kisi_getCheckpoint` | The newest block that a new node can start from ([why](CONSENSUS.md#new-nodes)) |
| `kisi_prepareTransaction({from, action})` | Fee and nonce. `action` is encoded with Borsh, in hex |

Contracts cannot delegate stake yet.

## How it is tested

- `core/tests/staking.rs` counts **all money after every block**: balances, stakes and withdrawals must be exactly the genesis plus the emission. That includes a simulation of 40 years and hundreds of blocks with random actions. `core/tests/revised.rs` runs all of it again with the rules of KIP-20, and lets them start in the middle.
- `chain/tests/network.rs` runs networks with validators that join, leave, crash and cheat. For browsers, it adds slow disks and three devices with the same wallet that come and go, and checks every vote that leaves them.
- `node/tests/cli.rs` and `web/tests/browsers.js` use the real programs, from registering to getting the stake back. One part runs a validator in Chromium whose vote is needed for every block.

## What is missing

- **Spending the pool** on anything but the faucet, and votes about it.
- **Changing the commission**, and moving a delegation to another validator without waiting.
- **Deposits for accounts** and **rewards for nodes without stake.** Nobody knows a way yet that keeps fake nodes out.
- **Recovery** if 1/3 of the weight or more is lost forever. The chain stops and needs a new version of the program.
