---
kip: 18
title: Proofs
kind: Interface
status: Last Call
created: 2027-01-01
requires: 5
---

## Summary

Somebody confirms something on the chain, and everybody can check it: a school its certificates, an organizer who was there, an author a document.

## Reason

Paper and pictures are easy to copy. What is missing is not a place for documents, but an answer to one question: has this address confirmed exactly this, and does it still count?

## Rules

Source: `contracts/src/kit/KisiProofs.sol`, compiled with Solidity 0.9.0. On the public network, it is at `0x4ac0a11B21c5d78602a0a9952D6A5c24D32cDCF4`. Nobody owns the contract.

A proof belongs to four values: the **issuer**, a **topic**, the **subject** whom it is about, and the **content**, which is the hash of a document. Either of the last two can be zero, but not both.

| Function | What it does |
|---|---|
| `issue(bytes32 topic, address subject, bytes32 content, uint40 expires, string note)` | Confirms it. `expires` is a Unix time, or 0 for no end. `note` is only in the event, such as a link |
| `issueMany(bytes32 topic, address[] subjects, bytes32[] contents, uint40 expires)` | The same for many. Leaves out those who have exactly this already |
| `issueFor(address issuer, bytes32 topic, address subject, bytes32 content, uint40 expires, uint256 deadline, bytes signature)` | The issuer has signed, and somebody else sends it |
| `revoke(bytes32 topic, address subject, bytes32 content)` | Takes it back, for good. Also ends a signature that nobody has sent yet |
| `isValid(address issuer, bytes32 topic, address subject, bytes32 content)` | Whether it counts now |
| `proofOf(…)` | When it was issued, when it ends, when it was taken back |
| `describe(string text)` | Tells in an event what the topic `keccak256(text)` means |

A proof that has ended can be issued again. One that was taken back cannot.

**Signatures** are about EIP-712 data with the domain `Kisi Proofs`, version `1`, chain and contract, and are checked as in [KIP-16](kip-16.md):

```
Proof(bytes32 topic,address subject,bytes32 content,uint40 expires,uint256 deadline)
```

They have no number, so they can be sent in any order. None works twice: while a proof counts it cannot be issued again, later `expires` has passed, and nothing comes back after `revoke`.

## What is confirmed

The chain cannot be asked what a hash stands for, but a guess can be compared with it. So the `content` that a wallet confirms is

```
content = keccak256(SHA-256(document) ‖ secret)
```

where `secret` is 16 random bytes, new for every proof. `document` is the bytes of a file, or a text in UTF-8, without white space at its ends and in normalization form C. The `topic` is `keccak256` of its UTF-8 text, which everybody can read.

## Links

Whoever should be able to check a proof gets a link such as `https://…/proof#1AcbZ…`. The link carries the data of the proof itself, behind `#`, which browsers send to no server. It is `1`, the version of this format, followed by these bytes in base64url without padding:

| Bytes | What |
|---|---|
| 1 | Flags: 1 = has a subject, 2 = is about a file. No others |
| 20 | Issuer |
| 16 | Secret |
| 20 | Subject, only with flag 1 |
| 2 + n | Topic: its length, big-endian, and UTF-8. At most 400 bytes, not empty |
| 32 | Only with flag 2: SHA-256 of the file |
| 2 + n | With flag 2: name of the file, only as a hint, at most 400 bytes. Without: the text, at most 4,000 bytes |
| 4 | The first 4 bytes of `keccak256` of all before |

A reader refuses the link as damaged if anything differs: another version, an unknown flag, bytes that are missing or left over, text that is not UTF-8 or too long, or a wrong checksum.

People who have no link type the same values by hand. The secret is then written as 22 characters: the 16 bytes as one big-endian number in Base58 (the alphabet of addresses), with `1` in front up to this length.

A link is not signed. Everything in it is what somebody claims, until the contract knows exactly that.

## Decisions

- **One slot per proof.** The values are in the key, so a proof costs 1.1 million gas alone, and 0.3 million as one of 30.
- **The question names everything.** A contract asks for one exact proof and does not search through lists that strangers can fill.
- **No documents on the chain.** They would be expensive, public and there forever.
- **The link has the data, not a number of it.** No server has to keep anything, and nobody learns who checks what.
- **Green only for known issuers.** Anybody can issue anything. A wallet or page shows a proof as trustworthy only if the issuer is a contact of the device, or has a `.kisi` name that leads back to it.

## Effect on what exists

None.

## Security

- **The contract does not know whether anything is true.** It only tells who has said it. Whoever checks a proof has to know the address of the issuer from somewhere else, such as the website of the school.
- **Everything is public forever.** The hash of a name, a birthday or a student number is easy to guess. That is why a secret goes into `content`. The topic and the subject have no secret, so no names belong into the topic.
- **Whoever has the link can read the proof.** It is as private as the document itself.
- If the key of an issuer is stolen, the thief can confirm anything. Replacing the key helps from then on. Proofs of the thief have to be taken back one by one, and real ones that the thief has taken back cannot be issued again with the same content.

## Tests

`core/tests/kit.rs`. The link format: `web/src/lib/kit/kit.test.ts` and `web/tests/kit/proofs.js`.
