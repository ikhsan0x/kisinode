# Security

Kisinode is a network for learning. Its coins have no value, and it has not been audited by anybody independent. Please do not trust it with anything valuable. What we have checked ourselves, and what we have not, is in [docs/AUDIT.md](docs/AUDIT.md).

## Report a problem

**Please do not open a public issue for something that others could abuse.** Use [Report a vulnerability](https://github.com/ikhsan0x/kisinode/security/advisories/new) instead. Only the maintainers can read it.

Helpful:

- What somebody could do with it, and to whom
- The version or commit, and how to see the problem, best with a test
- Whether anybody else knows about it

We try to answer within a week. Problems that can stop the network, steal coins or reveal keys come first. Once all servers are updated, we describe the problem in `docs/AUDIT.md` and name you there if you like.

## What counts

- The node, the wallet, the SDK, the contracts that every network has, the installer and the dashboard in this repository
- [kisinode.kevincode.space](https://kisinode.kevincode.space), [KisiScan](https://kisiscan.kevincode.space), the [faucet](https://faucet.kevincode.space) and the RPC server

Please test attacks only on a network of your own. `kisinode init` starts one within a minute, see the [README](README.md). Flooding the public servers, or trying to double-sign on the public network, helps nobody.

## Versions

Only the newest release gets fixes. Validators should update soon after each one.
