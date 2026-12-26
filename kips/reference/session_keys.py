"""The session keys of KIP-3 and the random numbers of KIP-4, in plain Python.

It shares no code with the node, and only needs the standard library. Run it to print
the values that the tests in `one_time.rs` and `randomness.rs` of `core/src` expect:

    python3 kips/reference/session_keys.py
"""

import hashlib
import struct


def sha3(*parts):
    return hashlib.sha3_256(b"".join(parts)).digest()


def tagged(tag, *parts):
    return sha3(sha3(tag.encode()), *parts)


def short(digest):
    return digest[:16]


CHAINS = 18
MAX_STEPS = 1_250


def prefix_of(owner, number):
    return short(tagged("KISI-v1/session-key", owner, struct.pack("<Q", number)))


def walk(prefix, key, chain, start, end, link):
    for position in range(start, end):
        link = short(sha3(prefix, bytes([0, key, chain, position]), link))
    return link


def leaf(prefix, key, ends):
    return short(sha3(prefix, bytes([1, key, 0, 0]), *ends))


def join(prefix, level, index, left, right):
    return short(sha3(prefix, bytes([2, index, level, 0]), left, right))


def digits(prefix, key, salt, message):
    digest = short(tagged("KISI-v1/session-message", prefix, bytes([key]), salt, message))
    left = sum(255 - digit for digit in digest)
    if left > MAX_STEPS:
        return None
    return list(digest) + [left >> 8, left & 255]


def secret(seed, key, chain):
    return short(tagged("KISI-v1/session-secret", seed, bytes([key, chain])))


def tree(prefix, seed):
    leaves = []
    for key in range(256):
        chains = (walk(prefix, key, c, 0, 255, secret(seed, key, c)) for c in range(CHAINS))
        leaves.append(leaf(prefix, key, list(chains)))
    levels = [leaves]
    for level in range(8):
        below = levels[-1]
        pairs = range(len(below) // 2)
        levels.append([join(prefix, level, i, below[2 * i], below[2 * i + 1]) for i in pairs])
    return levels


def sign(prefix, seed, levels, key, message):
    attempt = 0
    while True:
        salt = tagged("KISI-v1/session-salt", seed, bytes([key]), message, struct.pack("<I", attempt))
        salt = short(salt)
        found = digits(prefix, key, salt, message)
        if found:
            break
        attempt += 1
    chains = [walk(prefix, key, c, 0, found[c], secret(seed, key, c)) for c in range(CHAINS)]
    path = [levels[level][(key >> level) ^ 1] for level in range(8)]
    return bytes([key]) + salt + b"".join(chains) + b"".join(path)


def verify(root, owner, number, message, signature):
    prefix = prefix_of(owner, number)
    key, salt = signature[0], signature[1:17]
    nodes = [signature[i : i + 16] for i in range(17, len(signature), 16)]
    found = digits(prefix, key, salt, message)
    if len(signature) != 433 or found is None:
        return False
    ends = [walk(prefix, key, c, found[c], 255, nodes[c]) for c in range(CHAINS)]
    node, index = leaf(prefix, key, ends), key
    for level, other in enumerate(nodes[CHAINS:]):
        left, right = (node, other) if index % 2 == 0 else (other, node)
        index //= 2
        node = join(prefix, level, index, left, right)
    return node == root


def next_link(link):
    return tagged("KISI-v1/random-link", link)


def mix(parent_mix, reveal, parent_id, height):
    fresh = parent_id if reveal == bytes(32) else reveal
    return tagged("KISI-v1/random-mix", parent_mix, fresh, struct.pack("<Q", height))


def main():
    seed, owner, number = bytes([1] * 32), bytes([7] * 20), 5
    prefix = prefix_of(owner, number)
    levels = tree(prefix, seed)
    root = levels[8][0]
    print("root", root.hex())
    for key, byte in [(0, 0x11), (77, 0x22), (255, 0x33)]:
        message = bytes([byte] * 32)
        signature = sign(prefix, seed, levels, key, message)
        assert verify(root, owner, number, message, signature)
        assert not verify(root, owner, number, bytes(32), signature)
        print("signature", key, sha3(signature).hex())

    link = bytes([9] * 32)
    for _ in range(1_024):
        link = next_link(link)
    print("link", link.hex())
    print("mix", mix(bytes([1] * 32), bytes([2] * 32), bytes([3] * 32), 7).hex())
    print("mix without a reveal", mix(bytes([1] * 32), bytes(32), bytes([3] * 32), 7).hex())


if __name__ == "__main__":
    main()
