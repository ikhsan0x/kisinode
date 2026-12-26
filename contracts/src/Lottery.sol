// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

import {KisiRandom} from "./KisiRandom.sol";

/// Three people pay the same, and one of them gets everything. An example for
/// docs/DAPPS.md, not a product.
contract Lottery {
    uint256 public constant PRICE = 0.1 ether;
    uint256 public constant SEATS = 3;

    uint256 public round;
    /// Height of the block whose random number decides. Zero while there are free seats.
    uint64 public decidedBy;
    address[] private _players;
    mapping(address winner => uint256) public prizes;

    event Joined(uint256 indexed round, address indexed player, uint256 seat);
    event Closed(uint256 indexed round, uint256 decidedBy);
    event Won(uint256 indexed round, address indexed winner, uint256 prize);

    error WrongPrice();
    error Full();
    error StillOpen();
    error NothingWon();
    error PaymentRefused();

    function players() external view returns (address[] memory) {
        return _players;
    }

    function join() external payable {
        if (msg.value != PRICE) revert WrongPrice();
        if (decidedBy != 0) revert Full();
        _players.push(msg.sender);
        emit Joined(round, msg.sender, _players.length);
        if (_players.length == SEATS) _close();
    }

    /// Finds the winner, if the deciding block exists. Anybody can call this. If it is too
    /// early, nothing happens except that there is a block more, which is what a quiet
    /// network waits for.
    function finish() external returns (bool) {
        if (decidedBy == 0) revert StillOpen();
        if (KisiRandom.isGone(decidedBy)) _close();
        if (!KisiRandom.isReady(decidedBy)) return false;
        address winner = _players[KisiRandom.read(decidedBy, round) % SEATS];
        uint256 prize = PRICE * SEATS;
        // Fetched by the winner, because sending could fail and stop the game for everybody
        prizes[winner] += prize;
        emit Won(round, winner, prize);
        round++;
        decidedBy = 0;
        delete _players;
        return true;
    }

    function claim() external {
        uint256 prize = prizes[msg.sender];
        if (prize == 0) revert NothingWon();
        prizes[msg.sender] = 0;
        (bool ok, ) = msg.sender.call{value: prize}("");
        if (!ok) revert PaymentRefused();
    }

    function _close() private {
        decidedBy = KisiRandom.next();
        emit Closed(round, decidedBy);
    }
}
