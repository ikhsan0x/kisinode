// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

/// Who can own a shared wallet together.
library Owners {
    error BadOwner(address owner);
    error BadThreshold();

    uint256 private constant MOST = 16;

    /// Fails unless there are 1 to 16 different owners, and enough of them to agree.
    function check(address[] calldata owners, uint8 threshold) internal pure {
        if (owners.length > MOST || threshold == 0 || threshold > owners.length) revert BadThreshold();
        for (uint256 i = 0; i < owners.length; i++) {
            address owner = owners[i];
            if (owner == address(0)) revert BadOwner(owner);
            for (uint256 j = 0; j < i; j++) {
                if (owners[j] == owner) revert BadOwner(owner);
            }
        }
    }
}
