// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.9.0;

/// Exercises the parts of the EVM that Kisinode depends on.
contract Probe {
    /// Kisinode precompile. Input: 32-byte message, signature, public key.
    address constant ML_DSA_44 = address(0x4b01);

    mapping(address => uint256) public deposits;
    mapping(uint256 => uint256) public slots;
    bytes32 public digest;

    /// Accepts exactly 1 KISI, written the way every Solidity tutorial does.
    function deposit() external payable {
        require(msg.value == 1 ether, "send exactly 1 KISI");
        deposits[msg.sender] += msg.value;
    }

    function verify(bytes calldata input) external view returns (bool) {
        (bool ok, bytes memory output) = ML_DSA_44.staticcall(input);
        return ok && output.length == 32 && abi.decode(output, (bool));
    }

    /// CPU-bound work: arithmetic and hashing.
    function burn(uint256 rounds) external {
        bytes32 value = digest;
        for (uint256 i = 0; i < rounds; i++) {
            // Scratch space, because abi.encode would allocate new memory every
            // round and the cost of memory grows quadratically
            assembly ("memory-safe") {
                mstore(0x00, value)
                mstore(0x20, i)
                value := keccak256(0x00, 0x40)
            }
        }
        digest = value;
    }

    /// State-bound work: writes `count` storage slots that were empty before.
    function fill(uint256 start, uint256 count) external {
        for (uint256 i = start; i < start + count; i++) {
            slots[i] = i + 1;
        }
    }

    /// Clears slots again, which must remove them from the state tree.
    function clear(uint256 start, uint256 count) external {
        for (uint256 i = start; i < start + count; i++) {
            delete slots[i];
        }
    }
}
