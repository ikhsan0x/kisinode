# Kisi Box

A game for a test coin without value, and the largest example of how a contract uses [random numbers on request](../kips/kip-11.md). People pay for a box, and two validators decide together how much KISI is inside. The contract is [`KisiBox.sol`](../contracts/src/KisiBox.sol), the website is in [kisinode-games](https://github.com/ikhsan0x/kisinode-games).

**It is gambling in its form.** That is fine as long as KISI is worth nothing. If it ever has a price, close the game first, and ask somebody who knows the law.

## Rules

Three boxes cost 1, 5 and 25 KISI, and hold the same in proportion. Up to 10 can be opened at once. One player can only have one opening at a time.

| Rank | Chance | Prize |
|---|---|---|
| Common | 55% | 0.2 × price |
| Fair | 27% | 0.8 × |
| Rare | 12% | 2 × |
| Epic | 4.9% | 4 × |
| Legendary | 1% | 15 × |
| Jackpot | 0.1% | The whole pot of this kind of box |

- **Pots.** 4% of each price goes into the pot of its kind, up to 100 prices. What is too much stays in the bank. Each kind has its own, or people would buy the cheapest box to win what the expensive ones have paid in.
- **Promise.** After 49 boxes of a kind without an epic one or better, the 50th is one. This is counted for each kind, or people would collect the 49 with cheap boxes.
- **In the long run** 96.4% go back to the players, with the promise and the full pots: 92.7% as fixed prizes and 3.7% as jackpots. About 18 of 100 boxes hold more than they cost.

## Money

The balance of the contract always is the sum of four parts:

| Part | Whose it is |
|---|---|
| Pots | Of whoever finds a jackpot |
| `reserved` | 16 prices for each box that waits: the best prize without the jackpot is 15, and one for the pot |
| `owedToAll` | Prizes that could not be sent. `claim` fetches them |
| Bank, the rest | The owner can take it |

- **A box is only sold if the bank can pay its best prize.** Ten boxes for 25 KISI need 3,750 KISI in the bank. With 10,000 KISI, the bank runs dry with a chance of about 1 in 10,000, even if everybody only buys that box.
- **The prize is sent in the same call** that brings the number. If the receiver is a contract that refuses it, the prize waits for it.
- **The owner** can fill the bank, stop new sales, and take the bank. Chances and prices cannot change: other rules need another contract.
- **Without an answer** within 255 blocks, `recover` gives back everything that was paid. Everybody can call it, and the money only goes to the player.

## Limits

- **The last validator can refuse its turn** if it does not like the result, so it can sometimes choose between two ([KIP-11](../kips/kip-11.md)). That is why the pots end at 100 prices. While one person runs most validators, players have to trust that person, and the website says so.
- **At most 64 openings wait at the same time** for all players together, because KisiVrf allows that many for one contract. Each one takes 10 to 25 seconds.
- **The callback gets 1,000,000 gas.** The worst case needs 831,000: the first opening of all, with ten boxes, by a contract that wastes its gas and refuses the prize. If a change needs more, raise it, because a callback that fails is not repeated. The player would get the price back, and could hope for a better result.

## Tests

`core/tests/parts/box.rs` runs in `core/tests/revised.rs`, with the rules of the public network:

- 33,000 boxes against a second calculation, which was written from the table above and not from the contract
- 2,000,000 boxes of that calculation against the chances above
- a random mix of players, kinds and withdrawals with real validators, in which all four parts are counted after every block
- contracts that refuse the money, waste gas or call back, false answers, and boxes without an answer

After a change, run `bun mutate.ts KisiBox` in `contracts`. It breaks every line on purpose. What it may leave are changes without an effect: a comparison with a full pot, and unused bytes of a call.
