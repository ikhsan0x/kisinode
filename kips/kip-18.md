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

## Decisions

- **One slot per proof.** The values are in the key, so a proof costs 1.1 million gas alone, and 0.3 million as one of 30.
- **The question names everything.** A contract asks for one exact proof and does not search through lists that strangers can fill.
- **No documents on the chain.** They would be expensive, public and there forever.

## Effect on what exists

None.

## Security

- **The contract does not know whether anything is true.** It only tells who has said it. Whoever checks a proof has to know the address of the issuer from somewhere else, such as the website of the school.
- **Everything is public forever.** The hash of a name, a birthday or a student number is easy to guess. Add a long secret before hashing, and give it only to the person.
- If the key of an issuer is stolen, the thief can confirm anything. Replacing the key helps from then on. Proofs of the thief have to be taken back one by one, and real ones that the thief has taken back cannot be issued again with the same content.

## Tests

`core/tests/kit.rs`.
