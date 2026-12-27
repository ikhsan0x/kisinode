---
kip: 13
title: Payments to many, and CreateX
kind: Chain
status: Last Call
created: 2026-12-26
requires: 5
---

## Summary

The next upgrade installs two more contracts: MultiSend, which pays hundreds of addresses with one signature, and CreateX, which tools for Ethereum use to deploy contracts to the same address on every chain.

## Reason

- A plain transfer costs 782,700 gas, most of it for the signature. A batch (KIP-2) shares one signature between at most 16 payments.
- Multicall3 cannot send the tokens of somebody else, unless they allow **everybody** to take them.
- CreateX offers CREATE3, where the address does not depend on the code. Hardhat Ignition uses it for its `create2` strategy. Elsewhere, its author deploys it with a transaction signed with ECDSA. That is impossible here.

## Rules

The first block after the upgrade writes their code. Nothing changes if there is code already.

| Address | Contract | Hash of the code (Keccak-256) |
|---|---|---|
| `0x4b49534900000000000000000000000000000002` | MultiSend, `contracts/src/MultiSend.sol` | `0x2357f3288b466dcd7e03d95854115667ee46bd6903bbf0c33b6c7c98edeac063` |
| `0xba5Ed099633D3B313e4D5F7bdc1305d3c28ba5Ed` | CreateX, byte for byte as on Ethereum | `0xbd8a7ea8cfca7b4e5f5041d7d4b17bc317c5ce42cfbc42066a00cf26b43eb53f` |

MultiSend has the functions that are known from Disperse:

| Function | What it does |
|---|---|
| `disperseEther(address[] recipients, uint256[] values)` | Pays KISI. What is left comes back |
| `disperseToken(address token, address[] recipients, uint256[] values)` | Takes the sum once, then pays |
| `disperseTokenSimple(address token, address[] recipients, uint256[] values)` | Takes every payment from the sender directly. For tokens that keep a part of each transfer |

If one payment fails, nothing happens at all. Both lists must have the same length. Tokens that answer nothing instead of `true` work too. An address without code is not a token. A sender that cannot take KISI has to send the exact sum.

## Decisions

- **No Permit2.** It checks signatures of ECDSA, which no account here has. Batches and sessions do the same with one signature.
- **No registries like ERC-1820 or ERC-6551.** Whoever needs the second one can deploy it with the CREATE2 factory, at the same address as elsewhere.
- **CreateX as it is**, although nobody has audited it. Changing it would make it useless for tools. It holds no money.

## Effect on what exists

None. Nobody can have a key for these addresses.

## Security

MultiSend holds nothing between two transactions, and has no owner. A recipient that refuses KISI stops the whole payment, so a list for strangers should be tried out first, which wallets do anyway.

## Tests

`core/src/system.rs`: `the_code_of_the_services_never_changes`; `core/tests/services.rs`: `the_first_block_after_the_upgrade_installs_the_contracts`, `multisend_pays_all_or_nobody`, `createx_deploys_to_the_address_that_it_predicts`.
