// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

/// Post-quantum signatures of accounts. The chain knows the current key of each account
/// that has sent a transaction, and checks ML-DSA-44 by itself, see kips/kip-5.md. The
/// signatures of Ethereum (`v`, `r` and `s`) do not exist here.
library AccountSignature {
    error InvalidSignature();

    address private constant CHECK = address(0x4b02);
    uint256 private constant LENGTH = 2420;
    /// `isValidSignature(bytes32,bytes)` of ERC-1271, which is also its answer.
    bytes4 private constant VALID = 0x1626ba7e;

    /// Fails unless `signer` has signed `hash`.
    function check(address signer, bytes32 hash, bytes calldata signature) internal view {
        if (!isValid(signer, hash, signature)) revert InvalidSignature();
    }

    /// Contracts decide themselves what counts as their signature (ERC-1271).
    function isValid(address signer, bytes32 hash, bytes calldata signature) internal view returns (bool valid) {
        if (signer.code.length != 0) {
            (bool success, bytes memory answer) = signer.staticcall(abi.encodeWithSelector(VALID, hash, signature));
            return success && answer.length >= 32 && bytes32(answer) == bytes32(VALID);
        }
        if (signature.length != LENGTH) return false;
        address checker = CHECK;
        assembly ("memory-safe") {
            let input := mload(0x40)
            mstore(input, shr(96, shl(96, signer)))
            mstore(add(input, 32), hash)
            calldatacopy(add(input, 64), signature.offset, 2420)
            let success := staticcall(gas(), checker, input, 2484, 0, 32)
            // A network without this function answers nothing at all
            valid := and(and(success, eq(returndatasize(), 32)), eq(mload(0), 1))
        }
    }
}
