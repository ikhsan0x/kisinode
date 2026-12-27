# Kisinode Improvement Proposals

Every change of the rules that nodes, wallets or contracts rely on starts here as a KIP. [KIP-1](kip-1.md) explains how. To propose something, copy the [template](template.md).

| KIP | Title | Kind | Status |
|---|---|---|---|
| [1](kip-1.md) | Purpose and process | Process | Final |
| [2](kip-2.md) | Batches and sponsored fees | Chain | Final |
| [3](kip-3.md) | Sessions with small signatures | Chain | Final |
| [4](kip-4.md) | Random numbers | Chain | Final |
| [5](kip-5.md) | Contracts and functions that are always there | Chain | Final |
| [6](kip-6.md) | A price for new data, and larger blocks | Chain | Final |
| [7](kip-7.md) | How websites talk to a wallet | Interface | Last Call |
| [8](kip-8.md) | RPC methods for developers | Interface | Last Call |
| [9](kip-9.md) | What a validator runs on | Interface | Last Call |
| [10](kip-10.md) | Calls that every block makes by itself | Chain | Review |
| [11](kip-11.md) | Random numbers on request | Chain | Review |
| [12](kip-12.md) | Scheduled calls | Chain | Review |
| [13](kip-13.md) | Payments to many, and CreateX | Chain | Review |
| [14](kip-14.md) | Names that end in .kisi | Chain | Review |

KIP-10 to KIP-14 start together with one entry `{"slot": …, "services": true}`, whose slot is not chosen yet.

KIP-2 to KIP-6 started together at slot 35400 (December 27, 2026, 08:20 UTC), with one entry in `upgrades` of `web/static/network.json`. The first block with these rules is block 286.
