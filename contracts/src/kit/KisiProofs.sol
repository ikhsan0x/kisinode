// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {AccountSignature} from "./lib/AccountSignature.sol";
import {Eip712} from "./lib/Eip712.sol";

/// Somebody confirms something about somebody or about a document, and everybody can check
/// that, see kips/kip-18.md. For example a school confirms a certificate. Nobody owns this
/// contract. It does not know whether anything is true, only who has said it.
contract KisiProofs is Eip712 {
    /// All of it fits into one slot.
    struct Proof {
        uint40 issued;
        /// Zero if it does not end.
        uint40 expires;
        /// Zero if it was not taken back.
        uint40 revoked;
    }

    bytes32 private constant PROOF =
        keccak256("Proof(bytes32 topic,address subject,bytes32 content,uint40 expires,uint256 deadline)");

    mapping(bytes32 id => Proof) private _proofs;

    event TopicDescribed(bytes32 indexed topic, string text);
    event Issued(
        address indexed issuer, bytes32 indexed topic, address indexed subject, bytes32 content, uint40 expires, string note
    );
    event Revoked(address indexed issuer, bytes32 indexed topic, address indexed subject, bytes32 content);

    error NothingToProve();
    error BadExpiry();
    error LengthsDiffer();
    error AlreadyIssued();
    error AlreadyRevoked();
    error ExpiredSignature(uint256 deadline);

    /// Tells everybody what the hash `topic` stands for. Stores nothing.
    function describe(string calldata text) external returns (bytes32 topic) {
        topic = topicOf(text);
        emit TopicDescribed(topic, text);
    }

    function topicOf(string calldata text) public pure returns (bytes32) {
        return keccak256(bytes(text));
    }

    /// `subject` is whom it is about, and `content` the hash of a document. One of them can
    /// be zero. Everybody can read this forever, so never hash a name or a number without
    /// adding a secret. `note` is only an event, such as a link.
    function issue(bytes32 topic, address subject, bytes32 content, uint40 expires, string calldata note) external {
        _issue(msg.sender, topic, subject, content, expires, note);
    }

    /// The same for many, such as all members of a class. Whoever has exactly this already
    /// does not stop it for the others.
    function issueMany(bytes32 topic, address[] calldata subjects, bytes32[] calldata contents, uint40 expires)
        external
    {
        if (subjects.length != contents.length) revert LengthsDiffer();
        for (uint256 i = 0; i < subjects.length; i++) {
            Proof memory proof = _proofs[idOf(msg.sender, topic, subjects[i], contents[i])];
            if (proof.expires == expires && _counts(proof)) continue;
            _issue(msg.sender, topic, subjects[i], contents[i], expires, "");
        }
    }

    /// The issuer has signed it, and somebody else pays for the transaction. A signature
    /// needs no number: while the proof counts, it cannot be issued again, afterwards
    /// `expires` has passed, and nothing comes back after `revoke`.
    function issueFor(
        address issuer,
        bytes32 topic,
        address subject,
        bytes32 content,
        uint40 expires,
        uint256 deadline,
        bytes calldata signature
    ) external {
        if (block.timestamp > deadline) revert ExpiredSignature(deadline);
        bytes32 hash = _digest(keccak256(abi.encode(PROOF, topic, subject, content, expires, deadline)));
        AccountSignature.check(issuer, hash, signature);
        _issue(issuer, topic, subject, content, expires, "");
    }

    /// Takes back what the caller has confirmed, for good. Also ends a signature that nobody
    /// has sent yet.
    function revoke(bytes32 topic, address subject, bytes32 content) external {
        Proof storage proof = _proofs[idOf(msg.sender, topic, subject, content)];
        if (proof.revoked != 0) revert AlreadyRevoked();
        proof.revoked = uint40(block.timestamp);
        emit Revoked(msg.sender, topic, subject, content);
    }

    /// Whether the issuer has confirmed exactly this, and it counts now.
    function isValid(address issuer, bytes32 topic, address subject, bytes32 content) external view returns (bool) {
        return _counts(_proofs[idOf(issuer, topic, subject, content)]);
    }

    /// Unix times. Zeros if there is nothing.
    function proofOf(address issuer, bytes32 topic, address subject, bytes32 content)
        external
        view
        returns (Proof memory)
    {
        return _proofs[idOf(issuer, topic, subject, content)];
    }

    function idOf(address issuer, bytes32 topic, address subject, bytes32 content) public pure returns (bytes32) {
        return keccak256(abi.encode(issuer, topic, subject, content));
    }

    function _domainName() internal pure override returns (string memory) {
        return "Kisi Proofs";
    }

    function _counts(Proof memory proof) private view returns (bool) {
        return proof.issued != 0 && proof.revoked == 0 && (proof.expires == 0 || block.timestamp <= proof.expires);
    }

    function _issue(
        address issuer,
        bytes32 topic,
        address subject,
        bytes32 content,
        uint40 expires,
        string memory note
    ) private {
        if (subject == address(0) && content == 0) revert NothingToProve();
        if (expires != 0 && expires <= block.timestamp) revert BadExpiry();
        Proof storage proof = _proofs[idOf(issuer, topic, subject, content)];
        if (proof.revoked != 0) revert AlreadyRevoked();
        // One that has ended can be renewed
        if (_counts(proof)) revert AlreadyIssued();
        proof.issued = uint40(block.timestamp);
        proof.expires = expires;
        emit Issued(issuer, topic, subject, content, expires, note);
    }
}
