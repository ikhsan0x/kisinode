// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Random numbers of Kisinode for contracts, in the way that nobody but a validator can
/// cheat with. If validators may take part, use `KisiVrfConsumer.sol` instead.
///
/// Whoever sends a transaction can look at the number of its block, and undo everything
/// if they do not like it. So a contract must first write down which **later** block
/// decides, and only use the number afterwards:
///
/// 1. `decidedBy = KisiRandom.next();` once nobody can change their bet anymore.
/// 2. After that block, anybody may call a function that uses `KisiRandom.read`.
///
/// There are only blocks when somebody sends a transaction, so in a quiet hour it can take
/// a while. Numbers are kept for 256 blocks. Let everybody finish a game, not only the
/// players, or whoever has lost could wait until the number is gone.
///
/// The validator that builds the deciding block knows the number a little earlier, and can
/// leave its turn to the next one. If it builds the block before as well, it even knows the
/// number while bets are still open. Do not use this for more money than the fees of a few
/// blocks are worth. See kips/kip-4.md.
library KisiRandom {
    address private constant NUMBERS = address(0x4b03);
    address private constant NEWEST = address(0x4b04);
    uint256 private constant KEPT = 256;

    /// This block does not exist yet.
    error NotYet(uint256 height);
    /// The number is too old, or the network has no random numbers.
    error Gone(uint256 height);

    /// Height of the block that decides if the bets are closed now.
    function next() internal view returns (uint64) {
        return uint64(block.number + 1);
    }

    /// Whether the number can be used now.
    function isReady(uint256 height) internal view returns (bool) {
        return block.number > height && !isGone(height);
    }

    /// Whether it is too late, so that another block has to decide.
    function isGone(uint256 height) internal view returns (bool) {
        return block.number >= height + KEPT;
    }

    /// Whether the builder of that block has shown a link, so that nobody else knew its
    /// number before. If not, it follows from the one of the block before. Always false on a
    /// network without the rules of kips/kip-20.md.
    function isNew(uint256 height) internal view returns (bool) {
        if (!isReady(height)) return false;
        (bool ok, bytes memory answer) = NEWEST.staticcall(abi.encode(height));
        return ok && answer.length == 32 && abi.decode(answer, (uint256)) == height;
    }

    /// A number that belongs to this contract and to `purpose`, such as the number of a
    /// game. The same question always gets the same answer.
    function read(uint256 height, uint256 purpose) internal view returns (uint256) {
        if (block.number <= height) revert NotYet(height);
        (bool ok, bytes memory answer) = NUMBERS.staticcall(abi.encode(height));
        bytes32 number = ok && answer.length == 32 ? abi.decode(answer, (bytes32)) : bytes32(0);
        if (number == 0) revert Gone(height);
        return uint256(keccak256(abi.encode(number, address(this), purpose)));
    }
}
