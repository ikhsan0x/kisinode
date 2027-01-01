// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

/// Copies of a contract with 45 bytes of code, which use the code of the original
/// (ERC-1167). Every byte of code costs 1,000 gas, so this is by far the cheapest way to
/// have the same contract many times.
library Clones {
    error AlreadyExists(address clone);
    /// There was too little gas.
    error NotCreated();

    function create(address original, bytes32 salt) internal returns (address clone) {
        bytes memory code = _code(original);
        assembly ("memory-safe") {
            clone := create2(0, add(code, 32), mload(code), salt)
        }
        if (clone == address(0)) {
            address existing = addressOf(original, salt);
            if (existing.code.length != 0) revert AlreadyExists(existing);
            revert NotCreated();
        }
    }

    /// Where `create` of the calling contract puts a copy.
    function addressOf(address original, bytes32 salt) internal view returns (address) {
        bytes32 hash = keccak256(abi.encodePacked(bytes1(0xff), address(this), salt, keccak256(_code(original))));
        return address(uint160(uint256(hash)));
    }

    function _code(address original) private pure returns (bytes memory) {
        return
            abi.encodePacked(
                hex"3d602d80600a3d3981f3363d3d373d3d3d363d73",
                original,
                hex"5af43d82803e903d91602b57fd5bf3"
            );
    }
}
