// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

import {KisiVrfConsumer} from "./KisiVrfConsumer.sol";

/// Three people pay the same, and one of them gets everything, drawn by the network. An
/// example for KisiVrf, not a product.
contract VrfLottery is KisiVrfConsumer {
    uint256 public constant PRICE = 0.1 ether;
    uint256 public constant SEATS = 3;
    /// Enough for two new slots, which cost 230,000 each here (the prize, and the number of
    /// the round after the first one), and for clearing the seats. Measure this for your own
    /// contract: a callback that runs out of gas is not made again.
    uint32 public constant CALLBACK_GAS = 700_000;
    /// Blocks after which a request has ended without an answer.
    uint256 private constant PATIENCE = 255;

    uint256 public round;
    address[] private _players;
    /// Zero while nobody has asked for a number.
    uint256 public requestId;
    uint256 public requestedAt;
    mapping(address winner => uint256) public prizes;

    event Joined(uint256 indexed round, address indexed player, uint256 seat);
    event Drawing(uint256 indexed round, uint256 requestId);
    event Won(uint256 indexed round, address indexed winner, uint256 prize);

    error WrongPrice();
    error Full();
    error StillOpen();
    error AlreadyAsked();
    error NothingWon();
    error PaymentRefused();

    function players() external view returns (address[] memory) {
        return _players;
    }

    function join() external payable {
        if (msg.value != PRICE) revert WrongPrice();
        if (_players.length == SEATS) revert Full();
        _players.push(msg.sender);
        emit Joined(round, msg.sender, _players.length);
    }

    /// Asks for the number once all seats are taken. Whoever calls pays for it, and gets
    /// back what is too much. Can be called again if there was never an answer.
    function draw() external payable {
        if (_players.length != SEATS) revert StillOpen();
        if (requestId != 0 && block.number <= requestedAt + PATIENCE) revert AlreadyAsked();
        uint256 price = VRF.requestPrice(1, CALLBACK_GAS);
        if (msg.value < price) revert WrongPrice();
        requestedAt = block.number;
        requestId = VRF.requestRandomWords{value: price}(1, CALLBACK_GAS, 2);
        emit Drawing(round, requestId);
        // The price of an unanswered request goes to whoever pays for the next one
        if (VRF.refunds(address(this)) > 0) VRF.claim(msg.sender);
        if (msg.value > price) _send(msg.sender, msg.value - price);
    }

    function fulfillRandomWords(uint256 id, uint256[] calldata words) internal override {
        if (id != requestId) return;
        address winner = _players[words[0] % SEATS];
        uint256 prize = PRICE * SEATS;
        // Fetched by the winner, because sending could fail and lose the draw
        prizes[winner] += prize;
        emit Won(round, winner, prize);
        round++;
        requestId = 0;
        delete _players;
    }

    function claim() external {
        uint256 prize = prizes[msg.sender];
        if (prize == 0) revert NothingWon();
        prizes[msg.sender] = 0;
        _send(msg.sender, prize);
    }

    function _send(address to, uint256 amount) private {
        (bool sent, ) = to.call{value: amount}("");
        if (!sent) revert PaymentRefused();
    }
}
