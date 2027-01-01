# Internal security audit

January 1, 2027, on the code before version 0.1.0. About 42,000 lines of Rust, 36,000 lines for the website, and 1,500 lines of Solidity.

**The same people and tools that wrote the code have checked it.** That finds mistakes, but it does not replace an independent audit. `ml-dsa`, the library behind every signature, has never been audited independently either. Kisinode remains a network for learning, without anything of value.

How we worked:

- Every file of a part was read completely, without trusting its comments.
- A problem only counts as a finding if a test fails because of it. All others are listed as suspicions.
- Every fix has a permanent test. Each new rule was then broken on purpose, to see that a test notices.
- Attacks only ran in networks on our own machine.

## Result

No way was found to steal, create or destroy the KISI of others, to forge a signature, to make two final blocks with the current validators, or to read a key. Several ways were found to stop or hinder nodes. **All of those are fixed, and all servers were updated before this page was published.** None of the fixes changes the rules of the chain or the messages between nodes.

| Part | High | Medium | Low |
|---|---|---|---|
| Money and rules of the chain | | | 4 |
| Consensus, snapshots and storage | 2 | 1 | 4 |
| Keys, signatures and sessions | | 1 | 2 |
| Messages between nodes | 7 | 3 | 1 |
| Public RPC | 2 | 2 | |
| Dashboard, installer and own domain | | | 3 |
| Contracts that every network has | | | 1 |
| KisiScan and faucet (shorter) | | | |

*High* means that one person could stop a node or the network.

## Fixed

**Messages between nodes**

- A height that no block can have stopped the node that received it. Such heights are now absent for the storage, and end the connection.
- Requests for transactions could repeat the same one, so that a short question needed gigabytes of memory for its answer. Each can be named once now, in order, and answers have a longest length.
- One peer could keep a node from catching up, keep relayed votes away from it, or take the place of a server that it had called itself. Peers now take turns, have limits of their own, and nobody can push out a connection that the node has opened.
- Honest nodes could be made to block each other with transactions that only one of them could judge.
- A full queue refused every payment, whatever it paid. Now the cheapest one leaves, and check-ins of validators have room of their own.
- Claims without a proof made a node count as behind. One address could take all places for connections, and bans did not cover the whole IPv6 network of a customer. The website compared two servers for its checkpoint, but then used a third value.

**Consensus and storage**

- Another copy of a block that was about to become final could make a validator forget the right one, and stop.
- A node that starts with a snapshot could be kept from it by one wrong table of contents. Everything now comes from one peer at a time, and only that one is blamed.
- Appointed validators that an upgrade has replaced could still vouch for blocks. The public network never had such an upgrade.
- Validators in browsers that started before their snapshot arrived did not vote until somebody restarted them. Early votes of one peer could take all room, reports of cheating could get lost when the queue was full, and a proposal could push out the one before.

**Public RPC**

- One small request could ask for an answer of hundreds of megabytes, and filters kept whatever a client had sent. Answers, batches and filters are limited now, and long answers count towards the limit of a visitor.
- `kisi_prepareTransaction` ran contracts while the node waited for it. It now works on a view of its own, like `eth_call`.
- One visitor could take all connections.

**Wallet and command line**

- The limit of tokens in a session only counts four functions, but the wallet showed it next to others too. It now names every function that the limit does not cover, and refuses requests that it could not show truly.
- Typed data is shown completely, and only what is really signed.
- The command line signed for whatever network and fee a remote node named. It now checks the network, and refuses fees above 10 KISI unless `--max-fee` allows them.
- Nodes do not take up transactions of more than 64 KiB.

**Dashboard and installer**

- Removing a fingerprint left the sessions open that it had started. Visitors could push out the login of the operator. An action could cost more than the dialog had shown.
- Root no longer follows links in the folder of the node, and programs of the node cannot reach the terminal of root.

## Known, and not fixed yet

These need a change of the rules of the chain or of a contract, so they wait for the next upgrade:

- **The commission of a validator can change** if it loses its place in a full list of 128 candidates and registers again. It only affects future rewards.
- **Whoever builds blocks could take a `.kisi` name** by holding back the registration of somebody else for one block. See [KIP-14](../kips/kip-14.md#security).
- **Calls with more than about 55 KB of input always fail**, because the input uses up all gas that a call may have. In a batch, that costs the whole gas limit.

What stays as it is:

- A contract that is made and destroyed in the same transaction, and names itself as the receiver, destroys its own KISI. Ethereum does the same.
- Somebody who knows the id of a node can keep that node from calling us, as long as we do not call it ourselves. Validators call each other.
- Many connections from many addresses still slow down catching up, and can fill the room for early votes.
- A check-in from before a snapshot can make a browser believe that another device validates. It then stops, which is the safe side.
- Passkeys of the dashboard use P-256, because browsers have nothing else. Votes and transactions do not depend on them.

## Suspicions without a proof

- The window for reports of cheating counts slots, and the time to withdraw counts periods. If the chain stands still for days, somebody might be able to cheat shortly before withdrawing without a penalty.
- If no election succeeds for a long time, the last validators stay, even those who have withdrawn meanwhile.
- After a restart of the network with a new genesis, a very old transaction of an account that is not in the genesis could be valid again.

## New tests

- `core/tests/money.rs` mixes payments, contracts, batches, sponsors, sessions, stakes and penalties at random, and counts all money after every block.
- `core/tests/decoding.rs` feeds random and damaged bytes to every decoder.
- About 50 more tests for the rules above, most of them in `chain/tests/network.rs`.

## Not checked

- The libraries that we use, apart from how we call them: `revm`, `ml-dsa`, SQLite, browsers and others
- The bytecode of CreateX, which is the one from Ethereum
- Attacks through timing, power or the hardware of a server
- Connections between browsers on real phones and networks
- The servers of Railway, Northflank and Cloudflare themselves
- Releases on GitHub use actions that are pinned to a version, not to a hash

Found something? Please read [SECURITY.md](../SECURITY.md).
