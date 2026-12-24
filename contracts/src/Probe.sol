// SPDX-License-Identifier: MIT OR Apache-2.0
pragma solidity ^0.8.30;

/// Exercises the parts of the EVM that Kisinode depends on. Only for tests.
contract Probe {
    /// Kisinode precompile. Input: 32-byte message, signature, public key.
    address constant ML_DSA_44 = address(0x4b01);

    mapping(address => uint256) public deposits;
    mapping(uint256 => uint256) public slots;
    bytes32 public digest;

    event Stored(address indexed by, uint256 indexed key, uint256 value);

    error TooLow(uint256 wanted, uint256 given);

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

    function store(uint256 key, uint256 value) external {
        slots[key] = value;
        emit Stored(msg.sender, key, value);
    }

    /// Writes and announces something first, which must not have any effect.
    function fail(uint256 given) external {
        slots[1] = given;
        emit Stored(msg.sender, 1, given);
        revert TooLow(5, given);
    }

    struct Surroundings {
        uint256 chain;
        uint256 height;
        uint256 time;
        address proposer;
        uint256 baseFee;
        uint256 gasPrice;
        uint256 gasLimit;
        bytes32 parent;
        bytes32 grandparent;
        uint256 random;
        address sender;
        address origin;
    }

    function surroundings() external view returns (Surroundings memory) {
        return
            Surroundings(
                block.chainid,
                block.number,
                block.timestamp,
                block.coinbase,
                block.basefee,
                tx.gasprice,
                block.gaslimit,
                blockhash(block.number - 1),
                block.number > 1 ? blockhash(block.number - 2) : bytes32(0),
                block.prevrandao,
                msg.sender,
                tx.origin
            );
    }

    /// The same, but in a transaction, where the price is a real one.
    function remember() external {
        slots[100] = tx.gasprice;
        slots[101] = block.basefee;
        slots[102] = uint256(blockhash(block.number - 1));
        slots[103] = block.timestamp;
    }

    function pay(address payable to) external payable {
        (bool ok, ) = to.call{value: msg.value}("");
        require(ok, "refused");
    }

    /// A contract that lives for only one transaction and leaves no trace.
    function flash() external payable {
        Child child = new Child{value: msg.value}();
        child.end(payable(msg.sender));
    }

    function spawn(bytes32 salt) external returns (address) {
        return address(new Child{salt: salt}());
    }
}

contract Child {
    uint256 public born = block.number;

    constructor() payable {}

    function end(address payable to) external {
        selfdestruct(to);
    }
}
