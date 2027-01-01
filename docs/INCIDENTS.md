# When something goes wrong

What the people who run the public network do, in which order, and what nobody can do. Written after looking at how other chains have stopped or lost money ([audit](AUDIT.md#second-round-what-has-happened-to-other-chains)).

## What nobody can do

- **There is no button that stops the chain, freezes an account or takes KISI back.** Blocks are final at once, and nothing is ever undone.
- The chain stops by itself if validators with 1/3 of the stake or more are offline, and goes on by itself once they are back. So whoever runs that much can stop it by turning those validators off. At the moment, the project itself runs all four validators on servers.
- Rules only change with an upgrade that validators install ([KIP-1](../kips/kip-1.md)). Changing balances would be such an upgrade too, for everybody to see.

There is no bridge to another chain. That is the best protection that we have: nobody can carry away KISI that should not exist. **Before there is ever one, it needs a limit per day, a delay for large amounts, and a stop that works without people.** On ApeChain, the money was gone 85 seconds after it had been made, and the chain stopped 24 minutes later.

## Is something wrong?

`bun deploy/check-network.ts` looks at all of this in half a minute, and only reads: new blocks, the validators, whether two servers agree, and the sum of all KISI. During the test of 30 days it runs once per day.

| Sign | Check | Likely reason |
|---|---|---|
| No new blocks, and transactions wait | `kisi_getValidators`, and the validators on [KisiScan](https://kisiscan.kevincode.space/validators) | Two of the four validators are offline |
| No new blocks, and nothing waits | Send a payment | Normal. There are only blocks when there is something to do, and check-ins every hour |
| A validator is not present in the second half of a period | The log of that server | It is offline, its clock is wrong, or it has another version |
| KisiScan and RPC name different blocks at the same height | `/api/checkpoint` of the website answers nothing | One of them is wrong. Trust neither, and ask the validators |
| All KISI together are not genesis plus rewards | `bun scripts/audit.ts` of KisiScan | A mistake in the rules, or in KisiScan. Somewhat less is possible, see [CONTRACTS.md](CONTRACTS.md#differences-from-ethereum) |
| A node stops with `overflow` or another panic | The last lines of its log | A mistake in the program. It stops before it stores anything |

## What to do

**A validator is offline.** Restart it. Never start its wallet somewhere else before the old machine is surely off: two of them cost 5% of the stake. If its disk is lost, keep it off and bring the others up first.

**The chain stands still although three validators are on.** Collect the logs of all of them first. Compare version, height and clock. Then restart them one after the other. They remember what they have voted for, so this is safe.

**Somebody uses a mistake in the rules.**

1. Turn off two validators. The chain stops, and nothing gets worse. This is the one case in which stopping is right, and the owner of the network decides it.
2. Turn off the faucet and write on the website that the network stands still.
3. Keep a copy of the data of one node, and find the first wrong block.
4. Repair it, with a test that fails without the repair. If the repair changes what old blocks do, it needs a slot from which on it holds, or new nodes could not check the old ones anymore.
5. Put the new version on all validators while the chain stands still, then start them.
6. Write down what happened, in `AUDIT.md`.

**A problem that nobody uses yet.** Repair it with a commit message that does not give it away, update the validators one at a time, and describe it afterwards. See [SECURITY.md](../SECURITY.md). Never think that a mistake in counting money is harmless because nobody has found a way to use it: that is how six Cosmos chains were robbed in August 2026.

**The key of a validator has leaked.** Stop the validator, withdraw the stake, and wait seven days. Whoever has the key can do the same and then take the money, so be first. Make a new wallet for the next one.

## Updates

- One validator at a time. Each one has to propose a block again before the next one is touched.
- Try the new version together with the old one first, in a network on your own computer.
- `cargo audit` runs with every change. Look at the releases of `revm` and `ml-dsa` once a month, and read what they have repaired, not only whether there is a warning.
