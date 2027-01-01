<img src="web/src/lib/assets/logo.svg" alt="" width="96" height="96">

# Kisinode

**Post-quantum blockchain in your hand**

[Documentation](https://kisinode.kevincode.space/docs) ([in Indonesian](https://kisinode.kevincode.space/id/docs))

Kisinode (KISI) is a post-quantum blockchain for education, with nodes that run in browsers and on phones. It is not an investment.

**Status:** The public test network runs at [kisinode.kevincode.space/app](https://kisinode.kevincode.space/app) with four validators. More than two thirds of the votes accept every block before it is recorded, so transactions are final at once. Browsers are nodes that connect to each other directly, and send coins with a wallet of their own. Anybody can deploy Solidity contracts from the website, create ERC-20 tokens without writing code, delegate stake, or become a validator. There is no Android app yet.

- [Plan of the project](docs/PLAN.md)
- [How validators agree on blocks](docs/CONSENSUS.md)
- [Staking, rewards and penalties](docs/STAKING.md)
- [Smart contracts and RPC](docs/CONTRACTS.md)
- [Building apps that use the wallet](docs/DAPPS.md)
- [Proposals for changes (KIPs)](kips/README.md)
- [Benchmarks](docs/BENCHMARK.md), which you can repeat at [kisinode.kevincode.space/bench](https://kisinode.kevincode.space/bench)
- [Our own security audit](docs/AUDIT.md), and [how to report a problem](SECURITY.md)
- [What to do when something goes wrong](docs/INCIDENTS.md)
- [Early tests of the largest risks](docs/PHASE-0B.md)

> The signature library has never been audited independently. Do not use Kisinode for anything of real value.

## Running it

Needs [rustup](https://rustup.rs), which installs the right version of Rust from `rust-toolchain.toml`, [Bun](https://bun.sh) 1.5 or later, and `wasm-bindgen`. Node.js is not needed.

```bash
cargo install --locked wasm-bindgen-cli@0.2.130
```

### Joining the test network

Install the program with Rust, or download it from the [Actions](https://github.com/ikhsan0x/kisinode/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+is%3Asuccess) page: open the newest run of this list, which only has those of `main`, and choose `kisinode-Windows-X64`, `kisinode-Linux-X64` or `kisinode-macOS-ARM64`.

```bash
cargo install --path node
kisinode join
```

This node keeps all blocks in the folder `kisinode-data`, but does not vote. If the folder holds an older network, use another one: `kisinode join new-folder`. To start in seconds instead, without the old blocks: `kisinode join new-folder --snapshot` ([how that is safe](docs/CONSENSUS.md#new-nodes)). With Docker: `docker build -f deploy/Dockerfile -t kisinode .`, then `docker run kisinode join-network`.

### Delegating stake, or becoming a validator

Delegate on the **Stake** page of the website, or with:

```bash
kisinode stake show                         # all validators
kisinode stake delegate mine.kisi 100       # equal parts for all active ones
kisinode stake withdraw mine.kisi kisi...   # can be claimed after 7 days
kisinode stake claim mine.kisi
```

A validator needs a stake of 1,000 KISI and a device that is always on. The web app can be one, under *Explore, Validators, Run a validator*. On a PC or a server:

```bash
kisinode join --wallet validator.kisi       # leave it running
kisinode stake register validator.kisi 1000 --commission 5
```

**Never run the same validator wallet on two machines.** They could vote against each other, which costs 5% of the stake. More in [STAKING.md](docs/STAKING.md).

On a Linux server with systemd, one line installs the node as a service with a dashboard, step by step in [Run a validator on a server](https://kisinode.kevincode.space/run-validator) ([in Indonesian](https://kisinode.kevincode.space/id/run-validator)):

```bash
curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh
```

### Smart contracts

Leave `kisinode join` running, then in another terminal:

```bash
kisinode contract deploy mine.kisi Token.json "Kopi Susu" KOPI "1000000 ether"
kisinode contract read kisi... "name() returns (string)"
```

`viem`, `ethers` and other Ethereum tools can read the chain at `https://rpc.kevincode.space` (network number 5474). MetaMask cannot send, because its signatures are not post-quantum. Websites use the Kisinode wallet instead, see [DAPPS.md](docs/DAPPS.md). More about contracts in [CONTRACTS.md](docs/CONTRACTS.md).

On a network of your own, activate contracts first with a file `upgrades.json` next to `genesis.json`: `[{"slot": 1, "contracts": true}]`.

### Measuring the network

Leave `kisinode join` running, then in another terminal:

```bash
kisinode wallet restore source.kisi        # type the 24 words of the wallet that pays
kisinode bench --wallet source.kisi        # 50 new addresses, 1 KISI each, there and back once
```

| Option | Meaning |
|---|---|
| `--accounts 200` | Number of new addresses, 1,000 at most |
| `--rounds 5` | How many times to send there and back |
| `--amount 2` | KISI for every address. Almost all of it comes back |
| `--collect` | Only take back the coins that were left behind |

Do not send from the same wallet meanwhile. You can stop at any time with Ctrl+C, and run `--collect` afterwards.

### A test network on your own computer

```bash
cargo install --path node

# The first wallet becomes the validator and holds the starting balance
kisinode wallet create mine.kisi
kisinode init testnet --wallet mine.kisi
kisinode run testnet --wallet mine.kisi
```

In another terminal:

```bash
kisinode wallet create friend.kisi
kisinode wallet send mine.kisi kisi... 1.5
kisinode wallet show friend.kisi
```

### Several validators

Every validator has a wallet of its own. Collect their public keys in one genesis, and give everybody the same `genesis.json`:

```bash
kisinode wallet key friend.kisi                                   # prints the public key
kisinode init four --wallet mine.kisi --validator 01ab... --validator 01cd... --validator 01ef...
kisinode run four --wallet mine.kisi --p2p 0.0.0.0:5475
kisinode run folder-of-friend --wallet friend.kisi --p2p 0.0.0.0:5475 --peer ws://192.168.1.5:5475
```

With four validators, one may be offline. Never run the same validator wallet in two places.

### Moving balances to a new network

```bash
kisinode export old-network > balances.json     # while its node is not running
kisinode init new-network --wallet mine.kisi --state balances.json
```

The nonces move too, so nobody can repeat old transactions on the new network. If it replaces the old one for good, also give it a number of its own with `--chain-id`: then no old transaction counts there, also not of an account that is missing in the file. The history does not move.

### The wallet in a browser

Run a node with `--p2p`, then build the website:

```bash
kisinode run testnet --wallet mine.kisi --p2p 127.0.0.1:5475
```

```bash
cd web
bun install
bun run wasm && bun run build
bun run local ../testnet/genesis.json
```

Open `http://localhost:8787/app`. A second browser, or a private window, connects directly to the first one with WebRTC. Send the first coins with `kisinode wallet send`.

### Adding a node

The first node accepts connections:

```bash
kisinode run testnet --wallet mine.kisi --p2p 0.0.0.0:5475
```

On another computer, copy `genesis.json` of the first node into a new folder, then:

```bash
kisinode run second-node --peer ws://ADDRESS-OF-THE-FIRST:5475
```

Connections between nodes are not encrypted yet. Their content is public anyway, and the signatures of every block and transaction are checked.

These coins exist only on your test network and have no value. The API of the node is at `http://127.0.0.1:5474`, for example `/status` and `/blocks/latest`.

### Benchmark

On this computer, for signatures and for full blocks:

```bash
cargo run --release -p kisi-bench
kisinode speed          # also tells whether it is fast enough for a validator
```

In a browser:

```bash
cd web
bun install
bun run wasm
bun run dev --host
```

Open the address that it shows, and go to `/bench`. With `--host`, phones in the same Wi-Fi can open it too.

## Tests

```bash
cargo test --workspace
cargo test -p kisi-core --target wasm32-unknown-unknown
```

The tests of the cryptography use the official vectors of NIST and Wycheproof, compare the results with `fips204`, a second and independent implementation of ML-DSA, and run in exactly the same way on this computer and in WASM.

## License

- Everything here is under the [GNU Affero General Public License, version 3](LICENSE), except for the folders below. Whoever shares a changed version, or lets others use one over a network, has to publish its source code under the same license. Commercial use is allowed.
- [`contracts/`](contracts/LICENSE) is under the MIT license, so that anybody can build on it freely.
- [`kips/`](kips/README.md) belongs to nobody ([CC0](https://creativecommons.org/publicdomain/zero/1.0/)).

The license is about the code. It gives no right to the name Kisinode or its logo: call a changed version something else.
