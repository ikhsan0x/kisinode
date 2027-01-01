// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {AccountSignature} from "./lib/AccountSignature.sol";
import {Eip712} from "./lib/Eip712.sol";
import {Once} from "./lib/Once.sol";
import {Owners} from "./lib/Owners.sol";

/// Money that belongs to several people, see kips/kip-17.md. One owner proposes calls, and
/// they can happen once enough of them have agreed. `SharedWalletFactory` copies this code.
contract SharedWallet is Once, Eip712 {
    struct Call {
        address to;
        uint256 value;
        bytes data;
    }

    enum State {
        None,
        /// Waits for more owners.
        Open,
        /// Enough owners have agreed.
        Ready,
        Executed,
        Cancelled,
        Expired,
        /// The owners have changed since then, so nobody knows who has agreed.
        Outdated
    }

    struct Proposal {
        /// Hash of the calls. They are in the event, because new data is expensive.
        bytes32 callsHash;
        uint40 deadline;
        uint32 version;
        /// Bits of the owners, in the order of `owners`.
        uint16 approvals;
        /// Owners who have changed their mind. Their signatures do not count anymore.
        uint16 revoked;
        uint8 proposer;
        bool executed;
        bool cancelled;
    }

    uint256 private constant LONGEST = 90 days;
    bytes32 private constant APPROVAL = 
        keccak256("Approval(uint256 id,bytes32 callsHash,uint256 deadline,uint256 version)");

    address[] private _owners;
    uint8 public threshold;
    /// Changes together with the owners.
    uint32 public version;
    uint256 public proposals;
    /// One more than the place in `_owners`. Zero for everybody else.
    mapping(address account => uint256) private _places;
    mapping(uint256 id => Proposal) private _proposals;

    event OwnersChanged(address[] owners, uint8 threshold);
    event Proposed(uint256 indexed id, address indexed owner, bytes32 callsHash, uint40 deadline, Call[] calls);
    event Approved(uint256 indexed id, address indexed owner);
    event Revoked(uint256 indexed id, address indexed owner);
    event Cancelled(uint256 indexed id);
    event Executed(uint256 indexed id);
    event Received(address indexed from, uint256 value);

    error NotAnOwner(address account);
    error OnlyTheWalletItself();
    error NoCalls();
    error BadDeadline();
    error WrongState(State state);
    error AlreadyApproved();
    error HasRevoked();
    error NotTheProposer();
    error OtherCalls();
    error NotAContract(address to);
    error CallFailed(uint256 index, bytes reason);

    function initialize(address[] calldata newOwners, uint8 newThreshold) external once {
        _setOwners(newOwners, newThreshold);
    }

    receive() external payable {
        emit Received(msg.sender, msg.value);
    }

    /// Takes unique tokens that are sent safely.
    function onERC721Received(address, address, uint256, bytes calldata) external pure returns (bytes4) {
        return this.onERC721Received.selector;
    }

    function owners() external view returns (address[] memory) {
        return _owners;
    }

    function isOwner(address account) public view returns (bool) {
        return _places[account] != 0;
    }

    function stateOf(uint256 id) public view returns (State) {
        Proposal storage p = _proposals[id];
        if (p.deadline == 0) return State.None;
        if (p.executed) return State.Executed;
        if (p.cancelled) return State.Cancelled;
        if (p.version != version) return State.Outdated;
        if (block.timestamp > p.deadline) return State.Expired;
        return _count(p.approvals) >= threshold ? State.Ready : State.Open;
    }

    /// Whether an owner has agreed. Only says something while the proposal can still happen.
    function hasApproved(uint256 id, address owner) external view returns (bool) {
        uint256 place = _places[owner];
        return place != 0 && _proposals[id].approvals & _bit(place) != 0;
    }

    function proposal(uint256 id)
        external
        view
        returns (State state, bytes32 callsHash, uint40 deadline, uint256 approvals)
    {
        Proposal storage p = _proposals[id];
        return (stateOf(id), p.callsHash, p.deadline, _count(p.approvals));
    }

    /// What `execute` compares, and what an owner signs for `approveFor`.
    function hashOf(Call[] calldata calls) public pure returns (bytes32) {
        return keccak256(abi.encode(calls));
    }

    /// Whoever proposes agrees as well.
    function propose(Call[] calldata calls, uint40 deadline) external returns (uint256 id) {
        uint256 place = _placeOf(msg.sender);
        if (calls.length == 0) revert NoCalls();
        if (deadline <= block.timestamp || deadline > block.timestamp + LONGEST) revert BadDeadline();
        id = ++proposals;
        bytes32 callsHash = hashOf(calls);
        _proposals[id] = Proposal({
            callsHash: callsHash,
            deadline: deadline,
            version: version,
            approvals: _bit(place),
            revoked: 0,
            proposer: uint8(place),
            executed: false,
            cancelled: false
        });
        emit Proposed(id, msg.sender, callsHash, deadline, calls);
        emit Approved(id, msg.sender);
    }

    function approve(uint256 id) external {
        _approve(id, msg.sender, _placeOf(msg.sender));
    }

    /// The same for an owner who has signed instead of sending a transaction.
    function approveFor(uint256 id, address owner, bytes calldata signature) external {
        uint256 place = _placeOf(owner);
        Proposal storage p = _proposals[id];
        if (p.revoked & _bit(place) != 0) revert HasRevoked();
        bytes32 hash = _digest(keccak256(abi.encode(APPROVAL, id, p.callsHash, p.deadline, p.version)));
        AccountSignature.check(owner, hash, signature);
        _approve(id, owner, place);
    }

    /// Takes an approval back, until the calls have happened. Also ends a signature that
    /// nobody has sent yet. The owner can still agree with `approve`.
    function revoke(uint256 id) external {
        uint16 bit = _bit(_placeOf(msg.sender));
        Proposal storage p = _waiting(id);
        p.approvals &= ~bit;
        p.revoked |= bit;
        emit Revoked(id, msg.sender);
    }

    function cancel(uint256 id) external {
        uint256 place = _placeOf(msg.sender);
        Proposal storage p = _waiting(id);
        if (p.proposer != place) revert NotTheProposer();
        p.cancelled = true;
        emit Cancelled(id);
    }

    /// Makes all calls, or none of them. They must be the same as in the proposal.
    function execute(uint256 id, Call[] calldata calls) external {
        _placeOf(msg.sender);
        State state = stateOf(id);
        if (state != State.Ready) revert WrongState(state);
        Proposal storage p = _proposals[id];
        if (hashOf(calls) != p.callsHash) revert OtherCalls();
        // Before the calls, or one of them could do all of this again
        p.executed = true;
        emit Executed(id);
        for (uint256 i = 0; i < calls.length; i++) {
            Call calldata c = calls[i];
            // Such a call would do nothing, and look like a success
            if (c.data.length != 0 && c.to.code.length == 0) revert NotAContract(c.to);
            (bool success, bytes memory reason) = c.to.call{value: c.value}(c.data);
            if (!success) revert CallFailed(i, reason);
        }
    }

    /// Only through a proposal. All others that wait end with it.
    function setOwners(address[] calldata newOwners, uint8 newThreshold) external {
        if (msg.sender != address(this)) revert OnlyTheWalletItself();
        for (uint256 i = 0; i < _owners.length; i++) delete _places[_owners[i]];
        _setOwners(newOwners, newThreshold);
    }

    function _domainName() internal pure override returns (string memory) {
        return "Kisi Shared Wallet";
    }

    function _setOwners(address[] calldata newOwners, uint8 newThreshold) private {
        Owners.check(newOwners, newThreshold);
        for (uint256 i = 0; i < newOwners.length; i++) _places[newOwners[i]] = i + 1;
        // It could never agree
        if (_places[address(this)] != 0) revert Owners.BadOwner(address(this));
        _owners = newOwners;
        threshold = newThreshold;
        version++;
        emit OwnersChanged(newOwners, newThreshold);
    }

    function _approve(uint256 id, address owner, uint256 place) private {
        uint16 bit = _bit(place);
        Proposal storage p = _waiting(id);
        if (p.approvals & bit != 0) revert AlreadyApproved();
        p.approvals |= bit;
        emit Approved(id, owner);
    }

    /// A proposal that can still happen.
    function _waiting(uint256 id) private view returns (Proposal storage) {
        State state = stateOf(id);
        if (state != State.Open && state != State.Ready) revert WrongState(state);
        return _proposals[id];
    }

    function _placeOf(address account) private view returns (uint256 place) {
        place = _places[account];
        if (place == 0) revert NotAnOwner(account);
    }

    function _bit(uint256 place) private pure returns (uint16) {
        return uint16(1 << (place - 1));
    }

    function _count(uint256 bits) private pure returns (uint256 count) {
        for (; bits != 0; bits &= bits - 1) count++;
    }
}
