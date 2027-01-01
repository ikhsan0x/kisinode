// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {AccountSignature} from "./lib/AccountSignature.sol";
import {Eip712} from "./lib/Eip712.sol";
import {Once} from "./lib/Once.sol";
import {Owned} from "./lib/Owned.sol";

/// A token (ERC-20) that `KisiFactory` copies, see kips/kip-16.md. It behaves like the one
/// of OpenZeppelin and has the same errors. `permit` allows somebody to spend tokens with
/// a post-quantum signature instead of a transaction (ERC-2612 in the form of ERC-7597).
contract KisiToken is Once, Owned, Eip712 {
    struct Config {
        string name;
        string symbol;
        /// 18 at most, because nobody can type more on the website.
        uint8 decimals;
        /// Goes to whoever creates the token.
        uint256 supply;
        /// There can never be more than this at the same time. Ignored without an owner.
        uint256 cap;
        /// May make more tokens. Zero if nobody may, ever.
        address owner;
    }

    bytes32 private constant PERMIT =
        keccak256("Permit(address owner,address spender,uint256 value,uint256 nonce,uint256 deadline)");

    uint8 public decimals;
    uint256 public totalSupply;
    uint256 private _cap;
    string public name;
    string public symbol;
    mapping(address account => uint256) public balanceOf;
    mapping(address owner => mapping(address spender => uint256)) public allowance;
    /// How many permits of an account were used.
    mapping(address owner => uint256) public nonces;

    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);

    error ERC20InsufficientBalance(address sender, uint256 balance, uint256 needed);
    error ERC20InvalidReceiver(address receiver);
    error ERC20InvalidSpender(address spender);
    error ERC20InvalidApprover(address approver);
    error ERC20InsufficientAllowance(address spender, uint256 allowance, uint256 needed);
    error ERC20ExceededCap(uint256 increasedSupply, uint256 cap);
    error ERC2612ExpiredSignature(uint256 deadline);
    error BadName();
    error BadDecimals();

    function initialize(Config calldata config, address creator) external once {
        uint256 nameLength = bytes(config.name).length;
        uint256 symbolLength = bytes(config.symbol).length;
        if (nameLength == 0 || nameLength > 64 || symbolLength == 0 || symbolLength > 16) revert BadName();
        if (config.decimals > 18) revert BadDecimals();
        name = config.name;
        symbol = config.symbol;
        decimals = config.decimals;
        if (config.owner != address(0)) {
            _cap = config.cap;
            _setOwner(config.owner);
        }
        if (config.supply != 0) _mint(creator, config.supply);
    }

    /// The most tokens that can ever exist at the same time.
    function cap() public view returns (uint256) {
        return owner() == address(0) ? totalSupply : _cap;
    }

    function transfer(address to, uint256 value) external returns (bool) {
        _transfer(msg.sender, to, value);
        return true;
    }

    function transferFrom(address from, address to, uint256 value) external returns (bool) {
        _spend(from, value);
        _transfer(from, to, value);
        return true;
    }

    function approve(address spender, uint256 value) external returns (bool) {
        _approve(msg.sender, spender, value);
        return true;
    }

    /// Allows `spender` to take tokens of `owner`, who has signed that. Anybody can send
    /// it. Each signature works once, and only in their order.
    function permit(address owner, address spender, uint256 value, uint256 deadline, bytes calldata signature) external {
        if (block.timestamp > deadline) revert ERC2612ExpiredSignature(deadline);
        uint256 nonce;
        unchecked {
            nonce = nonces[owner]++;
        }
        bytes32 hash = _digest(keccak256(abi.encode(PERMIT, owner, spender, value, nonce, deadline)));
        AccountSignature.check(owner, hash, signature);
        _approve(owner, spender, value);
    }

    function mint(address to, uint256 value) external onlyOwner {
        if (to == address(0)) revert ERC20InvalidReceiver(address(0));
        _mint(to, value);
    }

    function burn(uint256 value) external {
        _burn(msg.sender, value);
    }

    function burnFrom(address from, uint256 value) external {
        _spend(from, value);
        _burn(from, value);
    }

    function _domainName() internal view override returns (string memory) {
        return name;
    }

    function _mint(address to, uint256 value) private {
        uint256 supply = totalSupply + value;
        if (owner() != address(0) && supply > _cap) revert ERC20ExceededCap(supply, _cap);
        totalSupply = supply;
        unchecked {
            // All balances together are the supply, which has just been checked
            balanceOf[to] += value;
        }
        emit Transfer(address(0), to, value);
    }

    function _burn(address from, uint256 value) private {
        _take(from, value);
        unchecked {
            totalSupply -= value;
        }
        emit Transfer(from, address(0), value);
    }

    function _transfer(address from, address to, uint256 value) private {
        if (to == address(0)) revert ERC20InvalidReceiver(address(0));
        _take(from, value);
        unchecked {
            balanceOf[to] += value;
        }
        emit Transfer(from, to, value);
    }

    function _take(address from, uint256 value) private {
        uint256 balance = balanceOf[from];
        if (balance < value) revert ERC20InsufficientBalance(from, balance, value);
        unchecked {
            balanceOf[from] = balance - value;
        }
    }

    function _approve(address owner, address spender, uint256 value) private {
        if (spender == address(0)) revert ERC20InvalidSpender(address(0));
        allowance[owner][spender] = value;
        emit Approval(owner, spender, value);
    }

    function _spend(address from, uint256 value) private {
        // Or anybody could make events as if tokens came from nowhere
        if (from == address(0)) revert ERC20InvalidApprover(address(0));
        uint256 allowed = allowance[from][msg.sender];
        // The largest number means forever, as in most tokens
        if (allowed == type(uint256).max) return;
        if (allowed < value) revert ERC20InsufficientAllowance(msg.sender, allowed, value);
        unchecked {
            allowance[from][msg.sender] = allowed - value;
        }
    }
}
