---
kip: 7
title: How websites talk to a wallet
kind: Interface
status: Final
created: 2026-12-26
requires: 3, 5
---

## Summary

A website opens a window of the wallet, sends one request into it, and gets one answer. The person sees which website asks and what for. No key ever leaves the wallet, except the small keys of a session, which the website makes itself.

## Reason

Wallets such as MetaMask sign with ECDSA and cannot be used here. The wallet of Kisinode is a website, so it cannot put anything into the pages of others. A window of its own is what remains, and it also shows the real address of the wallet, which nobody can imitate inside of their page.

## Rules

**The window.** The website opens `<wallet>/connect` from a click. Both sides send objects with `kisinode: 1` through `postMessage`.

| From | Message | |
|---|---|---|
| Wallet | `{type: "ready"}` | To anybody, also if this browser has no wallet. So it tells nothing |
| Website | `{type: "request", id, method, params}` | Only to the origin of the wallet |
| Wallet | `{type: "answer", id, result}` or `{…, error: {code, message}}` | Only to the origin that has asked. Then the window closes |

**Who asks** is the `origin` that the browser reports, never something that the website says. Only `https`, and `http` on the same computer, are allowed. One window answers one request.

| Method | `params` | Result |
|---|---|---|
| `connect` | | `{account}` |
| `send` | `{from, calls: [{to, value, data}]}`, 1 to 16 calls | Id of the transaction |
| `signMessage` | `{from, message}`, text or hexadecimal, hashed as in EIP-191 | Signature |
| `signTypedData` | `{from, data}`, JSON as in EIP-712 | Signature |
| `openSession` | `{from, number, root, expires, limit, payments, targets}`, see [KIP-3](kip-3.md) | `{hash, number}` |
| `closeSession` | `{from, number}` | Id of the transaction |

Addresses and amounts are hexadecimal. `connect` works for everybody. Everything else needs an account that is connected to this origin, or the answer is 4100. The other codes are those of EIP-1193, with 4001 if the person says no.

**What the wallet shows.** The origin, every single call with its amount and receiver, the most that the fee can be, and all limits of a session. Of a call that it cannot read, it shows all bytes, and in texts also characters that are invisible or change the direction. Before it closes a session, it says if another website has opened it. It asks the network first, and does not offer to sign what would be refused.

**Requests that the wallet refuses** with -32602, because a screen could not show them truly:

- `openSession` whose `targets` name the same contract twice. Each function is 4 bytes, and `tokens` is a hexadecimal number with `0x` in front, or `null`.
- `signTypedData` whose domain or message has a field that its type does not name, or lacks one that it names.

The wallet shows the primary type and the whole domain of typed data. The token limit of a session only covers `transfer`, `transferFrom`, `approve` and `increaseAllowance` ([KIP-3](kip-3.md)). The wallet warns about every other function of a target with a limit. The limit counts amounts, so for NFTs it means nothing.

**Signatures** use ML-DSA-44 with the context `KISI-v1/contract`, so none of them can be used as a transaction. A signature has 2,420 bytes, and contracts check it with `0x4b02`. An account that has never sent a transaction has no key on the chain. Then the wallet adds its public key of 1,312 bytes. Whoever checks this has to see that

1. the address belongs to this key,
2. the account has still not sent anything, or it could have another key by now,
3. `0x4b01` accepts the signature.

**Sessions.** The website makes the seed, sends only the root of the keys, and keeps the seed for itself. **Before a signature leaves the browser, the website must have stored for which transaction the key was used**, and must never use it for another one. Two sessions can have the same number, if the first one was never sent, so the keys are told apart by their root. The website should also refuse to sign a fee that is far higher than expected, because nobody looks at it.

**For other libraries**, `sdk/` turns this into a provider for EIP-1193, which announces itself with EIP-6963 and knows the calls of EIP-5792.

## Decisions

- **A window instead of an iframe.** The page of the wallet refuses to be shown inside of another one, or a website could put something over its buttons.
- **The window has no node.** It asks the public RPC for number and price, because a node needs time to catch up, and only one tab can have it. A node, or even a validator, in another tab keeps running.
- **The RPC cannot cheat much.** Number, gas and price come from it, but the calls come from the website and are signed as shown. A wrong price would be visible as the highest fee. The wallet knows the number of its network and refuses any other one, or somebody could use the signature there.
- **No contract creation.** Nobody can judge code in a small window. Developers have the wallet itself and the command line for that.
- **The button for connecting waits 0.6 seconds**, so that nobody can place the window under a double click. Everything else needs the password or the passkey.

## Effect on what exists

None. This adds one page. Accounts of the wallet can disconnect websites under Settings.

## Security

- A connected website knows address and balance of the account, and can link visits.
- A website with an open session can use all of its limits. Whoever breaks into the website can do that as well. Limits should be small, and the wallet shows them in full.
- Signed typed data can move tokens if a contract accepts it. The wallet shows all fields and warns.
- A website that sets `Cross-Origin-Opener-Policy: same-origin` cuts off the window. It needs `same-origin-allow-popups`.

## Tests

`checkConnect` in `web/tests/browsers.js`: another website connects, signs in with a new account, pays, plays in a session without any window, survives a reload, ends the session, and is refused after it was disconnected. The same with viem only.
