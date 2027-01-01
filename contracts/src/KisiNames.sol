// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Names that end in .kisi, see kips/kip-14.md and kips/kip-20.md. A name is a word of 32 bytes: its
/// characters without ".kisi", then zeros. Nobody owns this contract. The network installs
/// this code without running a constructor, and writes the community pool into slot 0. It has
/// replaced `first/KisiNames.sol`, whose storage it goes on with, so nothing may move.
contract KisiNames {
    uint256 private constant YEAR = 365 days;
    uint256 private constant MOST_YEARS = 10;
    uint256 private constant GRACE = 30 days;
    uint256 private constant COMMITMENT_LASTS = 1 days;
    /// Age of a commitment that counts. Whoever builds a block sees the name in a waiting
    /// `register`, and would have to keep it out of all blocks for this long to take it.
    uint256 private constant COMMITMENT_AGE = 60 seconds;

    struct Record {
        address owner;
        uint64 end;
        /// Whether the address that the name leads to has picked it with `setPrimary`.
        bool picked;
    }

    struct Commitment {
        uint64 height;
        uint64 time;
    }

    /// Gets the rent. The node writes it: it is slot 0.
    address public communityPool;
    mapping(bytes32 name => Record) private _records;
    /// Only for names that lead elsewhere than to their owner.
    mapping(bytes32 name => address) private _targets;
    mapping(address => bytes32) private _primary;
    mapping(bytes32 commitment => Commitment) private _commitments;

    event Committed(bytes32 indexed commitment);
    event Registered(bytes32 indexed name, address indexed owner, uint256 end, uint256 paid);
    event Renewed(bytes32 indexed name, uint256 end, uint256 paid);
    event TargetSet(bytes32 indexed name, address indexed target);
    event Transferred(bytes32 indexed name, address indexed from, address indexed to);
    event PrimarySet(address indexed account, bytes32 indexed name);

    error BadName();
    error Reserved();
    error BadYears();
    error BadOwner();
    error AlreadyCommitted();
    error NoCommitment();
    error CommitmentTooNew(uint256 readyAt);
    error Taken();
    error NotRegistered();
    error TooFarAhead();
    error PaidTooLittle(uint256 cost);
    error NotOwner();
    error NotYourName();
    error NoPool();
    error PaymentRefused();

    /// Owner of a name and until when it is paid. Zeros if it is free.
    function record(bytes32 name) external view returns (address owner, uint256 end) {
        if (available(name)) return (address(0), 0);
        return (_records[name].owner, _records[name].end);
    }

    function available(bytes32 name) public view returns (bool) {
        Record storage r = _records[name];
        return r.owner == address(0) || block.timestamp >= r.end + GRACE;
    }

    /// Address that a name leads to, or zero.
    function resolve(bytes32 name) public view returns (address) {
        Record storage r = _records[name];
        if (block.timestamp >= r.end) return address(0);
        address target = _targets[name];
        return target == address(0) ? r.owner : target;
    }

    /// Name that others should see for an address, or zero.
    function nameOf(address account) external view returns (bytes32) {
        bytes32 name = _primary[account];
        if (name == 0 || !_records[name].picked || resolve(name) != account) return 0;
        return name;
    }

    /// Rent of a name with a valid form.
    function price(bytes32 name, uint8 numYears) public pure returns (uint256) {
        uint256 length = _length(name);
        uint256 perYear = length == 3 ? 500 ether : length == 4 ? 100 ether : 5 ether;
        return perYear * numYears;
    }

    function commitmentOf(bytes32 name, address owner, bytes32 secret) public pure returns (bytes32) {
        return keccak256(abi.encode(name, owner, secret));
    }

    /// First step of a registration, which does not tell the name.
    function commit(bytes32 commitment) external {
        Commitment storage c = _commitments[commitment];
        // Else somebody who has seen `register` waiting could make it fail by committing anew
        if (c.time != 0 && block.timestamp <= c.time + COMMITMENT_LASTS) revert AlreadyCommitted();
        _commitments[commitment] = Commitment(uint64(block.number), uint64(block.timestamp));
        emit Committed(commitment);
    }

    function register(bytes32 name, address owner, uint8 numYears, bytes32 secret) external payable {
        _length(name);
        if (_reserved(name)) revert Reserved();
        if (numYears < 1 || numYears > MOST_YEARS) revert BadYears();
        if (owner == address(0)) revert BadOwner();
        bytes32 commitment = commitmentOf(name, owner, secret);
        Commitment storage c = _commitments[commitment];
        if (c.time == 0 || c.height >= block.number || block.timestamp > c.time + COMMITMENT_LASTS) {
            revert NoCommitment();
        }
        if (block.timestamp < c.time + COMMITMENT_AGE) revert CommitmentTooNew(c.time + COMMITMENT_AGE);
        if (!available(name)) revert Taken();

        delete _commitments[commitment];
        uint256 end = block.timestamp + numYears * YEAR;
        // Nothing of an earlier owner stays
        _records[name] = Record(owner, uint64(end), false);
        delete _targets[name];
        uint256 cost = price(name, numYears);
        emit Registered(name, owner, end, cost);
        _collect(cost);
    }

    /// Everybody can pay for a name, also in the 30 days after its end.
    function renew(bytes32 name, uint8 numYears) external payable {
        if (available(name)) revert NotRegistered();
        if (numYears < 1 || numYears > MOST_YEARS) revert BadYears();
        Record storage r = _records[name];
        uint256 end = r.end + numYears * YEAR;
        if (end > block.timestamp + MOST_YEARS * YEAR) revert TooFarAhead();
        r.end = uint64(end);
        uint256 cost = price(name, numYears);
        emit Renewed(name, end, cost);
        _collect(cost);
    }

    /// Zero and the owner both mean that the name leads to the owner.
    function setTarget(bytes32 name, address target) external {
        Record storage r = _ownRecord(name);
        address chosen = target == r.owner ? address(0) : target;
        if (chosen != _targets[name]) {
            _targets[name] = chosen;
            r.picked = false;
        }
        emit TargetSet(name, chosen == address(0) ? r.owner : chosen);
    }

    function transfer(bytes32 name, address to) external {
        Record storage r = _ownRecord(name);
        if (to == address(0)) revert BadOwner();
        r.owner = to;
        r.picked = false;
        delete _targets[name];
        emit Transferred(name, msg.sender, to);
    }

    /// Picks the name that others see for the sender. It has to lead to the sender. Zero
    /// picks none.
    function setPrimary(bytes32 name) external {
        if (name != 0) {
            if (resolve(name) != msg.sender) revert NotYourName();
            _records[name].picked = true;
        }
        _primary[msg.sender] = name;
        emit PrimarySet(msg.sender, name);
    }

    function _ownRecord(bytes32 name) private view returns (Record storage r) {
        r = _records[name];
        if (r.owner != msg.sender || block.timestamp >= r.end) revert NotOwner();
    }

    /// Passes the rent to the community pool and gives back the rest.
    function _collect(uint256 cost) private {
        if (msg.value < cost) revert PaidTooLittle(cost);
        address pool = communityPool;
        if (pool == address(0)) revert NoPool();
        _send(pool, cost);
        if (msg.value > cost) _send(msg.sender, msg.value - cost);
    }

    function _send(address to, uint256 amount) private {
        bool success;
        assembly ("memory-safe") {
            success := call(gas(), to, amount, 0, 0, 0, 0)
        }
        if (!success) revert PaymentRefused();
    }

    /// Number of characters, if the name has a valid form: 3 to 32 of a-z, 0-9 and "-",
    /// with no hyphen at an end or next to another one, followed by zeros only.
    function _length(bytes32 name) private pure returns (uint256 length) {
        bytes1 previous = "-";
        while (length < 32 && name[length] != 0) {
            bytes1 next = name[length];
            if (next == "-") {
                if (previous == "-") revert BadName();
            } else if (!((next >= "a" && next <= "z") || (next >= "0" && next <= "9"))) {
                revert BadName();
            }
            previous = next;
            length++;
        }
        if (length < 3 || previous == "-") revert BadName();
        if (length < 32 && name << (8 * length) != 0) revert BadName();
    }

    /// Names that would help thieves.
    function _reserved(bytes32 name) private pure returns (bool) {
        return
            name == "admin" ||
            name == "administrator" ||
            name == "community" ||
            name == "explorer" ||
            name == "faucet" ||
            name == "foundation" ||
            name == "help" ||
            name == "kisi" ||
            name == "kisinode" ||
            name == "kisiscan" ||
            name == "node" ||
            name == "official" ||
            name == "root" ||
            name == "security" ||
            name == "staking" ||
            name == "support" ||
            name == "system" ||
            name == "team" ||
            name == "treasury" ||
            name == "validator" ||
            name == "wallet";
    }
}
