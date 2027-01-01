# Run your own node

The program `kisinode` runs a node on a computer or a server. It keeps all blocks and checks them, but does not vote unless you give it the wallet of a validator.

## Get the program

Install it with [Rust](https://rustup.rs), from a copy of the [source code](https://github.com/ikhsan0x/kisinode):

```bash
cargo install --path node
```

Or download a ready program from the [Actions](https://github.com/ikhsan0x/kisinode/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush+is%3Asuccess) page: open the newest run of this list, which only has those of `main`, and choose `kisinode-Windows-X64`, `kisinode-Linux-X64` or `kisinode-macOS-ARM64`. Do not use a run of a pull request: anybody can start one with a program of their own.

For Linux there are also finished [releases](https://github.com/ikhsan0x/kisinode/releases), without an account at GitHub.

## Join the test network

```bash
kisinode join
```

The blocks are stored in the folder `kisinode-data`. Leave the program running. It answers on your own computer at `http://127.0.0.1:5474`, for example `/status`.

To start in seconds, without the older blocks, use a new folder:

```bash
kisinode join new-folder --snapshot
```

Such a node cannot tell others about older blocks.

## The checkpoint

A node that was never connected cannot tell a real history from a forged one by itself. It needs one block from somebody you trust: a **checkpoint**. The program brings one with it. If your program is old, or your node was off for more than 5 days, look up a recent block at [KisiScan](https://kisiscan.kevincode.space/checkpoint) and give it to the node:

```bash
kisinode join --checkpoint HEIGHT:ID
```

Why this is needed is explained under [New nodes](../../CONSENSUS.md#new-nodes).

## Look inside

[KisiScan](https://kisiscan.kevincode.space) shows every block, payment and contract of the network. In the terminal, `kisinode --help` lists everything else the program can do, such as wallets, stake and contracts.
