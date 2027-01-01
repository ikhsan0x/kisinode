// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {AccountSignature} from "./lib/AccountSignature.sol";
import {Eip712} from "./lib/Eip712.sol";
import {Once} from "./lib/Once.sol";
import {Owned} from "./lib/Owned.sol";

interface IERC721Receiver {
    function onERC721Received(address operator, address from, uint256 tokenId, bytes calldata data)
        external
        returns (bytes4);
}

/// Unique tokens (ERC-721) that `KisiFactory` copies, see kips/kip-16.md. They behave like
/// those of OpenZeppelin and have the same errors. `permit` allows somebody to take one
/// with a post-quantum signature (ERC-4494). What a token links to never changes.
contract KisiCollection is Once, Owned, Eip712 {
    struct Config {
        string name;
        string symbol;
        /// Comes before the link of every token. Can be empty.
        string baseUri;
        /// There can never be more than this.
        uint256 maxSupply;
        /// Makes the tokens.
        address owner;
    }

    /// In one slot. A transfer writes the owner anyway, so the nonce costs nothing.
    struct Holding {
        address owner;
        uint96 nonce;
    }

    bytes32 private constant PERMIT =
        keccak256("Permit(address spender,uint256 tokenId,uint256 nonce,uint256 deadline)");

    string public name;
    string public symbol;
    string public baseUri;
    uint256 public maxSupply;
    /// How many were ever made, which is also the number of the newest one.
    uint256 public minted;
    uint256 public totalSupply;
    mapping(uint256 tokenId => Holding) private _holdings;
    mapping(address owner => uint256) private _balances;
    mapping(uint256 tokenId => address) private _approved;
    mapping(uint256 tokenId => string) private _uris;
    mapping(address owner => mapping(address operator => bool)) public isApprovedForAll;

    event Transfer(address indexed from, address indexed to, uint256 indexed tokenId);
    event Approval(address indexed owner, address indexed approved, uint256 indexed tokenId);
    event ApprovalForAll(address indexed owner, address indexed operator, bool approved);

    error ERC721InvalidOwner(address owner);
    error ERC721NonexistentToken(uint256 tokenId);
    error ERC721IncorrectOwner(address sender, uint256 tokenId, address owner);
    error ERC721InvalidReceiver(address receiver);
    error ERC721InsufficientApproval(address operator, uint256 tokenId);
    error ERC721InvalidApprover(address approver);
    error ERC721InvalidOperator(address operator);
    error ERC2612ExpiredSignature(uint256 deadline);
    error BadName();
    error LengthsDiffer();
    error SoldOut(uint256 maxSupply);

    function initialize(Config calldata config) external once {
        uint256 nameLength = bytes(config.name).length;
        uint256 symbolLength = bytes(config.symbol).length;
        if (nameLength == 0 || nameLength > 64 || symbolLength == 0 || symbolLength > 16) revert BadName();
        if (config.owner == address(0)) revert OwnableInvalidOwner(address(0));
        name = config.name;
        symbol = config.symbol;
        baseUri = config.baseUri;
        maxSupply = config.maxSupply;
        _setOwner(config.owner);
    }

    function supportsInterface(bytes4 id) external pure returns (bool) {
        return
            id == 0x01ffc9a7 || // ERC-165
            id == 0x80ac58cd || // ERC-721
            id == 0x5b5e139f || // Its names and links
            id == 0x5604e225; // ERC-4494, `permit`
    }

    function balanceOf(address holder) external view returns (uint256) {
        if (holder == address(0)) revert ERC721InvalidOwner(address(0));
        return _balances[holder];
    }

    function ownerOf(uint256 tokenId) public view returns (address holder) {
        holder = _holdings[tokenId].owner;
        if (holder == address(0)) revert ERC721NonexistentToken(tokenId);
    }

    function tokenURI(uint256 tokenId) external view returns (string memory) {
        ownerOf(tokenId);
        string memory own = _uris[tokenId];
        if (bytes(own).length == 0) {
            if (bytes(baseUri).length == 0) return "";
            own = _decimal(tokenId);
        }
        return string.concat(baseUri, own);
    }

    function getApproved(uint256 tokenId) external view returns (address) {
        ownerOf(tokenId);
        return _approved[tokenId];
    }

    /// Changes with every transfer, every approval and every used permit, so older
    /// signatures end.
    function nonces(uint256 tokenId) external view returns (uint256) {
        ownerOf(tokenId);
        return _holdings[tokenId].nonce;
    }

    function approve(address spender, uint256 tokenId) external {
        address holder = ownerOf(tokenId);
        if (msg.sender != holder && !isApprovedForAll[holder][msg.sender]) revert ERC721InvalidApprover(msg.sender);
        _nextNonce(tokenId);
        _approve(holder, spender, tokenId);
    }

    function setApprovalForAll(address operator, bool approved) external {
        if (operator == address(0)) revert ERC721InvalidOperator(address(0));
        isApprovedForAll[msg.sender][operator] = approved;
        emit ApprovalForAll(msg.sender, operator, approved);
    }

    /// Allows `spender` to take this token, as its owner has signed. Anybody can send it.
    function permit(address spender, uint256 tokenId, uint256 deadline, bytes calldata signature) external {
        if (block.timestamp > deadline) revert ERC2612ExpiredSignature(deadline);
        address holder = ownerOf(tokenId);
        bytes32 hash = _digest(keccak256(abi.encode(PERMIT, spender, tokenId, _nextNonce(tokenId), deadline)));
        AccountSignature.check(holder, hash, signature);
        _approve(holder, spender, tokenId);
    }

    function transferFrom(address from, address to, uint256 tokenId) public {
        if (to == address(0)) revert ERC721InvalidReceiver(address(0));
        _leave(from, tokenId);
        unchecked {
            _balances[to]++;
        }
        _holdings[tokenId].owner = to;
        emit Transfer(from, to, tokenId);
    }

    function safeTransferFrom(address from, address to, uint256 tokenId) external {
        safeTransferFrom(from, to, tokenId, "");
    }

    /// Fails if a contract does not say that it can handle such tokens.
    function safeTransferFrom(address from, address to, uint256 tokenId, bytes memory data) public {
        transferFrom(from, to, tokenId);
        _ask(from, to, tokenId, data);
    }

    /// Makes the next token. An empty link means the number of the token. Fails if a
    /// contract does not say that it can handle such tokens.
    function mint(address to, string calldata uri) external onlyOwner returns (uint256 tokenId) {
        tokenId = _mint(to, uri);
        _ask(address(0), to, tokenId, "");
    }

    /// For example one certificate for each member of a class. Does not ask contracts, or
    /// one of them could stop it for all others.
    function mintMany(address[] calldata to, string[] calldata uris) external onlyOwner {
        if (to.length != uris.length) revert LengthsDiffer();
        for (uint256 i = 0; i < to.length; i++) _mint(to[i], uris[i]);
    }

    /// The number of a destroyed token is never used again.
    function burn(uint256 tokenId) external {
        address holder = ownerOf(tokenId);
        _leave(holder, tokenId);
        unchecked {
            totalSupply--;
        }
        delete _holdings[tokenId];
        delete _uris[tokenId];
        emit Transfer(holder, address(0), tokenId);
    }

    function _domainName() internal view override returns (string memory) {
        return name;
    }

    function _mint(address to, string calldata uri) private returns (uint256 tokenId) {
        if (to == address(0)) revert ERC721InvalidReceiver(address(0));
        if (minted >= maxSupply) revert SoldOut(maxSupply);
        unchecked {
            tokenId = ++minted;
            totalSupply++;
            _balances[to]++;
        }
        _holdings[tokenId].owner = to;
        if (bytes(uri).length != 0) _uris[tokenId] = uri;
        emit Transfer(address(0), to, tokenId);
    }

    /// Takes a token from its owner, if the caller may do that. The next owner is missing
    /// afterwards.
    function _leave(address from, uint256 tokenId) private {
        address holder = ownerOf(tokenId);
        if (holder != from) revert ERC721IncorrectOwner(from, tokenId, holder);
        address approved = _approved[tokenId];
        if (msg.sender != holder && msg.sender != approved && !isApprovedForAll[holder][msg.sender]) {
            revert ERC721InsufficientApproval(msg.sender, tokenId);
        }
        if (approved != address(0)) delete _approved[tokenId];
        _nextNonce(tokenId);
        unchecked {
            _balances[from]--;
        }
    }

    /// The one of now, which counts no longer afterwards.
    function _nextNonce(uint256 tokenId) private returns (uint256) {
        unchecked {
            return _holdings[tokenId].nonce++;
        }
    }

    function _approve(address holder, address spender, uint256 tokenId) private {
        _approved[tokenId] = spender;
        emit Approval(holder, spender, tokenId);
    }

    function _ask(address from, address to, uint256 tokenId, bytes memory data) private {
        if (to.code.length == 0) return;
        bytes4 yes = IERC721Receiver.onERC721Received.selector;
        (bool success, bytes memory answer) =
            to.call(abi.encodeCall(IERC721Receiver.onERC721Received, (msg.sender, from, tokenId, data)));
        if (!success && answer.length != 0) {
            // The contract has told why
            assembly ("memory-safe") {
                revert(add(answer, 32), mload(answer))
            }
        }
        if (!success || answer.length < 32 || bytes32(answer) != bytes32(yes)) revert ERC721InvalidReceiver(to);
    }

    function _decimal(uint256 number) private pure returns (string memory) {
        uint256 length = 0;
        for (uint256 rest = number; rest != 0; rest /= 10) length++;
        bytes memory text = new bytes(length);
        for (; number != 0; number /= 10) text[--length] = bytes1(uint8(48 + (number % 10)));
        return string(text);
    }
}
