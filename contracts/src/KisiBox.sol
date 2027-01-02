// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

import {KisiVrfConsumer} from "./KisiVrfConsumer.sol";

interface IRequests {
    function getRequest(uint256 id) external view returns (address requester, uint64, uint32, uint32, uint256);
}

/// A game: people pay KISI for a box, and the network draws how much KISI is inside. It is
/// made for a test coin without value, to show how KisiVrf is used. See docs/BOX.md.
///
/// There are three boxes, which cost 1, 5 and 25 KISI. What they hold, and how likely, can
/// never change, and nobody can choose it: a player has paid before two validators show the
/// numbers that decide. The last of them can refuse, as kips/kip-11.md explains.
///
/// The money here belongs to four parts, which always add up to the balance:
/// - `pots`: one jackpot for each box,
/// - what waiting openings could win, which nobody can take away,
/// - `owed`: prizes that could not be sent,
/// - the bank, which is the rest. Only this part belongs to the owner.
contract KisiBox is KisiVrfConsumer {
    uint256 public constant BOXES = 3;
    /// Boxes of one opening.
    uint256 public constant MOST = 10;
    /// Everybody finds something epic or better at the latest in this many boxes of a kind.
    uint256 public constant SURE = 50;
    /// Chances in a thousand.
    uint256 private constant COMMON = 550;
    uint256 private constant FAIR = 270;
    uint256 private constant RARE = 120;
    uint256 private constant EPIC = 49;
    uint256 private constant LEGENDARY = 10;
    /// What goes from each box into its pot, in hundredths of the price, and where it ends.
    uint256 private constant POT_SHARE = 4;
    uint256 private constant FULLEST_POT = 100;
    /// The most that a box without the jackpot can hold, and what it adds to the pot, rounded
    /// up, in prices.
    uint256 private constant WORST = 16;
    /// Measured for the first ten boxes of all, whose player cannot take the money, which needs
    /// 831,000. Later ones need less. See the tests.
    uint32 public constant CALLBACK_GAS = 1_000_000;
    /// For the receiver of a prize, if it is a contract.
    uint256 private constant PAY_GAS = 30_000;

    struct Player {
        /// Zero while no box of this player waits.
        uint72 request;
        uint8 box;
        uint8 count;
        /// Boxes of each kind since the last one that was epic or better.
        uint8[3] misses;
        /// What the random number has cost.
        uint96 fee;
    }

    struct Draw {
        uint256 misses;
        uint256 pot;
        uint256 ranks;
        uint256 won;
    }

    address public owner;
    address public nextOwner;
    /// Which boxes can be bought now.
    bool[3] public forSale;
    uint80[3] public pots;
    /// What waiting openings could win at most, without jackpots.
    uint128 public reserved;
    uint128 public owedToAll;
    mapping(address player => Player) private _players;
    mapping(uint256 request => address player) private _playerOf;
    mapping(address player => uint256) public owed;

    event Opening(address indexed player, uint256 indexed request, uint8 box, uint8 count);
    /// The random number, and what counted before the first box. Everybody can calculate
    /// the event `Found` from this, which always comes next.
    event Opened(
        address indexed player, uint256 indexed request, uint8 box, uint8 count, uint8 misses, uint80 pot, uint256 word
    );
    /// `ranks` has 4 bits for each box, the first one lowest: 0 common, 1 fair, 2 rare,
    /// 3 epic, 4 legendary, 5 jackpot.
    event Found(address indexed player, uint256 indexed request, uint40 ranks, uint256 won);
    event Recovered(address indexed player, uint256 indexed request, uint256 amount);
    /// A prize that could not be sent. `claim` fetches it.
    event Kept(address indexed player, uint256 amount);
    event ForSale(uint8 indexed box, bool open);
    event Withdrawn(address indexed to, uint256 amount);
    event OwnerChanged(address indexed owner);

    error NotOwner();
    error NoSuchBox();
    error BadCount();
    error NotForSale();
    /// The boxes that this player has paid for come first.
    error StillWaiting();
    error PaidTooLittle(uint256 price);
    /// The bank could not pay the best prizes.
    error BankTooSmall();
    error NothingToRecover();
    error NothingToClaim();
    error PaymentRefused();

    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    /// Money for the bank can come along. No box is for sale yet.
    constructor() payable {
        owner = msg.sender;
        emit OwnerChanged(msg.sender);
    }

    /// Everybody can fill the bank. The price of an unanswered request also comes here.
    receive() external payable {}

    function priceOf(uint256 box) public pure returns (uint256) {
        if (box >= BOXES) revert NoSuchBox();
        return box == 0 ? 1 ether : box == 1 ? 5 ether : 25 ether;
    }

    /// What the random number costs in this block, on top of the boxes.
    function fee() public view returns (uint256) {
        return VRF.requestPrice(1, CALLBACK_GAS);
    }

    /// What belongs to nobody else.
    function bank() public view returns (uint256) {
        return address(this).balance - _promised();
    }

    /// All that a website needs to show.
    function state(address player)
        external
        view
        returns (
            bool[3] memory sale,
            uint80[3] memory pot,
            uint256 inBank,
            uint256 numberFee,
            Player memory own,
            uint256 kept
        )
    {
        return (forSale, pots, bank(), fee(), _players[player], owed[player]);
    }

    /// Buys `count` boxes and asks for the number that opens them. Costs `count` prices and
    /// `fee`. What is too much comes back, so send a little more, because `fee` can rise.
    function open(uint8 box, uint8 count) external payable {
        uint256 price = priceOf(box) * count;
        if (count == 0 || count > MOST) revert BadCount();
        if (!forSale[box]) revert NotForSale();
        Player storage player = _players[msg.sender];
        if (player.request != 0) revert StillWaiting();
        uint256 numberFee = fee();
        uint256 total = price + numberFee;
        if (msg.value < total) revert PaidTooLittle(total);

        // At least two validators, because one could know its own number before
        uint256 request = VRF.requestRandomWords{value: numberFee}(1, CALLBACK_GAS, 2);
        (player.request, player.box, player.count, player.fee) =
            (uint72(request), box, count, uint96(numberFee));
        _playerOf[request] = msg.sender;
        reserved += uint128(price * WORST);
        uint256 change = msg.value - total;
        if (address(this).balance < _promised() + change) revert BankTooSmall();
        emit Opening(msg.sender, request, box, count);
        if (change > 0 && !_send(msg.sender, change, gasleft())) revert PaymentRefused();
    }

    /// Called by the network. Nothing here may fail or need more than `CALLBACK_GAS`.
    function fulfillRandomWords(uint256 request, uint256[] calldata words) internal override {
        address who = _playerOf[request];
        if (who == address(0)) return;
        Player storage player = _players[who];
        (uint8 box, uint8 count) = (player.box, player.count);
        uint256 price = priceOf(box);
        Draw memory draw = Draw(player.misses[box], pots[box], 0, 0);
        emit Opened(who, request, box, count, uint8(draw.misses), uint80(draw.pot), words[0]);
        _draw(draw, words[0], price, count);

        _close(player, request, price * count);
        player.misses[box] = uint8(draw.misses);
        pots[box] = uint80(draw.pot);
        emit Found(who, request, uint40(draw.ranks), draw.won);
        _pay(who, draw.won);
    }

    /// Gives the money back if there was never an answer. Everybody can call this.
    function recover(address who) external {
        Player storage player = _players[who];
        uint256 request = player.request;
        if (request == 0) revert NothingToRecover();
        (address waiting, , , , ) = IRequests(address(VRF)).getRequest(request);
        if (waiting != address(0)) revert StillWaiting();
        uint256 price = priceOf(player.box) * player.count;
        uint256 amount = price + player.fee;
        _close(player, request, price);
        // The request was never answered, so its price came back
        if (VRF.refunds(address(this)) > 0) VRF.claim(address(this));
        emit Recovered(who, request, amount);
        _pay(who, amount);
    }

    /// Fetches prizes that could not be sent.
    function claim(address to) external {
        uint256 amount = owed[msg.sender];
        if (amount == 0) revert NothingToClaim();
        owed[msg.sender] = 0;
        owedToAll -= uint128(amount);
        if (!_send(to, amount, gasleft())) revert PaymentRefused();
    }

    /// Only stops or starts new sales. Boxes that are paid for are always opened.
    function setForSale(uint8 box, bool sale) external onlyOwner {
        if (box >= BOXES) revert NoSuchBox();
        forSale[box] = sale;
        emit ForSale(box, sale);
    }

    /// Takes money out of the bank, and never more than that.
    function withdraw(address to, uint256 amount) external onlyOwner {
        if (amount > bank()) revert BankTooSmall();
        emit Withdrawn(to, amount);
        if (!_send(to, amount, gasleft())) revert PaymentRefused();
    }

    /// The new owner has to accept, so that a wrong address changes nothing.
    function offerOwnership(address to) external onlyOwner {
        nextOwner = to;
    }

    function acceptOwnership() external {
        if (msg.sender != nextOwner) revert NotOwner();
        owner = msg.sender;
        nextOwner = address(0);
        emit OwnerChanged(msg.sender);
    }

    /// Opens the boxes one after another.
    function _draw(Draw memory draw, uint256 word, uint256 price, uint256 count) private pure {
        uint256 best = COMMON + FAIR + RARE;
        for (uint256 i = 0; i < count; i++) {
            uint256 pot = draw.pot + price * POT_SHARE / 100;
            // What is too much stays in the bank
            if (pot > price * FULLEST_POT) pot = price * FULLEST_POT;
            uint256 number = uint256(keccak256(abi.encode(word, i)));
            // The last box of the promise only draws among the best
            number = draw.misses + 1 >= SURE ? best + number % (1000 - best) : number % 1000;
            uint256 rank;
            uint256 prize;
            if (number < COMMON) (rank, prize) = (0, price / 5);
            else if (number < COMMON + FAIR) (rank, prize) = (1, price * 4 / 5);
            else if (number < best) (rank, prize) = (2, price * 2);
            else if (number < best + EPIC) (rank, prize) = (3, price * 4);
            else if (number < best + EPIC + LEGENDARY) (rank, prize) = (4, price * 15);
            else (rank, prize, pot) = (5, pot, 0);
            draw.misses = rank > 2 ? 0 : draw.misses + 1;
            draw.pot = pot;
            draw.ranks |= rank << (4 * i);
            draw.won += prize;
        }
    }

    function _close(Player storage player, uint256 request, uint256 price) private {
        player.request = 0;
        delete _playerOf[request];
        reserved -= uint128(price * WORST);
    }

    function _promised() private view returns (uint256) {
        return uint256(pots[0]) + pots[1] + pots[2] + reserved + owedToAll;
    }

    /// Sends a prize, or keeps it for whoever could not take it.
    function _pay(address to, uint256 amount) private {
        if (_send(to, amount, PAY_GAS)) return;
        owed[to] += amount;
        owedToAll += uint128(amount);
        emit Kept(to, amount);
    }

    /// Copies nothing back, so a long answer cannot cost anything.
    function _send(address to, uint256 amount, uint256 gasLimit) private returns (bool sent) {
        assembly ("memory-safe") {
            sent := call(gasLimit, to, amount, 0, 0, 0, 0)
        }
    }
}
