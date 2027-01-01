// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Random numbers on request, see kips/kip-11.md. The network installs this code without
/// running a constructor, and calls `run` before the transactions of a block.
///
/// There is one queue for 2, 3 and 4 validators. A request of a queue is answered with the
/// number of its deciding block: the first block after the request until which that many
/// different builders have shown a link. When the answer is delivered does not matter.
/// The code until the upgrade of kips/kip-20.md, which replaced it. Kept, because nodes still
/// need it for the blocks before.
contract KisiVrf {
    address private constant SYSTEM = 0xffffFFFfFFffffffffffffffFfFFFfffFFFfFFfE;
    address private constant NUMBERS = address(0x4b03);

    uint256 private constant FEWEST = 2;
    uint256 private constant MOST = 4;
    /// Gas that a request pays for, on top of its callback.
    uint256 private constant BASE_GAS = 800_000;
    uint256 private constant WORD_GAS = 1_000;
    /// Blocks after the one of a request in which it can still be answered.
    uint256 private constant PATIENCE = 255;
    /// Blocks whose builders are kept, as many as have a known number.
    uint256 private constant KEPT = 256;
    /// What `run` needs around one callback.
    uint256 private constant SERVE_GAS = 150_000;
    /// What ending a request may cost, with a new slot for its refund.
    uint256 private constant EXPIRE_GAS = 350_000;
    /// What looking at one more block must leave over.
    uint256 private constant SCAN_GAS = 50_000;

    struct Request {
        address requester;
        uint64 height;
        uint8 numWords;
        uint24 callbackGasLimit;
        uint256 price;
    }

    struct Queue {
        /// Place of the oldest waiting request, and of the next new one.
        uint64 head;
        uint64 tail;
        /// No block before this one decides any waiting request of the queue.
        uint64 cursor;
    }

    /// The node reads this: it is slot 0.
    uint256 public waiting;
    /// The four builders that showed a link most recently, all different, newest first,
    /// 64 bits each. Two that share these bits count as one, which only delays answers.
    uint256 private _builders;
    /// Height of the newest such block of each of them. Zero for none.
    uint256 private _heights;
    /// For each of the last blocks with a call of `run`: the heights after which 2, 3 and
    /// 4 builders had shown a link by then, 64 bits each from the lowest. An entry that is
    /// left over from 256 blocks before cannot decide a request that still waits, because
    /// its heights lie before that request.
    mapping(uint256 place => uint256) private _blocks;
    mapping(uint256 validators => Queue) private _queues;
    mapping(uint256 id => Request) private _requests;
    /// Prices of requests that were never answered.
    mapping(address requester => uint256) public refunds;

    event Requested(
        uint256 indexed id,
        address indexed requester,
        uint32 numWords,
        uint32 callbackGasLimit,
        uint8 validators,
        uint256 price
    );
    event Fulfilled(uint256 indexed id, uint256 decidedBy, bytes32 mix, bool success);
    event Expired(uint256 indexed id, address indexed requester, uint256 price);
    event Claimed(address indexed requester, address indexed to, uint256 amount);

    error NotSystem();
    error BadNumWords();
    error BadGasLimit();
    error BadValidators();
    error PaidTooLittle(uint256 price);
    error NothingToClaim();
    error PaymentRefused();

    /// What a request costs in this block.
    function requestPrice(uint32 numWords, uint32 callbackGasLimit) public view returns (uint256) {
        return (callbackGasLimit + BASE_GAS + WORD_GAS * numWords) * block.basefee;
    }

    /// Zeros if the request does not wait.
    function getRequest(uint256 id)
        external
        view
        returns (address requester, uint64 height, uint32 numWords, uint32 callbackGasLimit, uint256 price)
    {
        Request storage request = _requests[id];
        return (request.requester, request.height, request.numWords, request.callbackGasLimit, request.price);
    }

    function requestRandomWords(uint32 numWords, uint32 callbackGasLimit, uint8 validators)
        external
        payable
        returns (uint256 id)
    {
        if (numWords < 1 || numWords > 16) revert BadNumWords();
        if (callbackGasLimit < 20_000 || callbackGasLimit > 2_500_000) revert BadGasLimit();
        if (validators < FEWEST || validators > MOST) revert BadValidators();
        uint256 price = requestPrice(numWords, callbackGasLimit);
        if (msg.value < price) revert PaidTooLittle(price);

        // The id names the queue and the place in it
        id = (uint256(validators) << 64) | _queues[validators].tail++;
        _requests[id] = Request(msg.sender, uint64(block.number), uint8(numWords), uint24(callbackGasLimit), price);
        waiting++;
        emit Requested(id, msg.sender, numWords, callbackGasLimit, validators, price);
        if (msg.value > price) _send(msg.sender, msg.value - price);
    }

    function claim(address to) external {
        uint256 amount = refunds[msg.sender];
        if (amount == 0) revert NothingToClaim();
        refunds[msg.sender] = 0;
        emit Claimed(msg.sender, to, amount);
        _send(to, amount);
    }

    /// Answers what can be answered with the gas of this call. `fresh` tells whether the
    /// builder of this block has shown a link. Returns the prices of the answered
    /// requests, which belong to the block.
    function run(bool fresh, uint256 validators) external returns (uint256 earned) {
        if (msg.sender != SYSTEM) revert NotSystem();
        _record(fresh, validators);
        // Another queue goes first in every block, so none can starve the others
        for (uint256 i = 0; i < MOST - FEWEST + 1; i++) {
            uint256 queue = FEWEST + ((block.number + i) % (MOST - FEWEST + 1));
            (uint256 served, bool full) = _serve(queue);
            earned += served;
            if (full) break;
        }
    }

    /// Writes down who has shown a link until this block.
    function _record(bool fresh, uint256 validators) private {
        uint256 builders = _builders;
        uint256 heights = _heights;
        if (fresh) {
            uint64 builder = uint64(uint160(address(block.coinbase)));
            // Its old entry, or the oldest one, makes room at the front
            uint256 old = 0;
            while (old < MOST - 1 && (uint64(builders >> (64 * old)) != builder || uint64(heights >> (64 * old)) == 0)) {
                old++;
            }
            builders = _toFront(builders, old, builder);
            heights = _toFront(heights, old, uint64(block.number));
            _builders = builders;
            _heights = heights;
        }
        // A network without elected validators needs one builder
        uint256 count = validators == 0 ? 1 : validators;
        uint256 entry = 0;
        for (uint256 wanted = FEWEST; wanted <= MOST; wanted++) {
            uint256 place = (wanted < count ? wanted : count) - 1;
            entry |= uint256(uint64(heights >> (64 * place))) << (64 * (wanted - FEWEST));
        }
        _blocks[block.number % KEPT] = entry;
    }

    /// Puts `value` in front of the four parts of `list`, in place of the part `old`.
    function _toFront(uint256 list, uint256 old, uint64 value) private pure returns (uint256) {
        uint256 before = list & ~(type(uint256).max << (64 * old));
        uint256 after_ = list & (type(uint256).max << (64 * (old + 1)));
        return after_ | (before << 64) | value;
    }

    /// Serves one queue in order. `full` tells that the gas is used up.
    function _serve(uint256 validators) private returns (uint256 earned, bool full) {
        Queue storage queue = _queues[validators];
        // Read again each time, because callbacks add requests
        while (queue.head != queue.tail) {
            uint256 id = (validators << 64) | queue.head;
            Request memory request = _requests[id];

            if (block.number > request.height + PATIENCE) {
                if (gasleft() < EXPIRE_GAS) return (earned, true);
                _remove(queue, id);
                refunds[request.requester] += request.price;
                emit Expired(id, request.requester, request.price);
                continue;
            }

            (uint256 decidedBy, bool found) = _decidingBlock(queue, validators, request.height);
            if (!found) return (earned, gasleft() < SCAN_GAS);
            // 64/63, because a call keeps a 64th of the gas back
            uint256 limit = request.callbackGasLimit;
            if (gasleft() < limit + limit / 63 + SERVE_GAS) return (earned, true);
            bytes32 mix = _number(decidedBy);
            // Cannot happen with the rules of the chain. Never answer with a known number
            if (mix == 0) return (earned, false);

            _remove(queue, id);
            earned += request.price;
            bool success = _deliver(request, id, mix);
            emit Fulfilled(id, decidedBy, mix, success);
        }
    }

    function _remove(Queue storage queue, uint256 id) private {
        delete _requests[id];
        queue.head++;
        waiting--;
    }

    /// Looks for the first block after `height` that decides, and remembers how far it
    /// came. Later requests of a queue are never decided earlier, so no block is read
    /// twice for nothing.
    function _decidingBlock(Queue storage queue, uint256 validators, uint256 height)
        private
        returns (uint256 next, bool found)
    {
        uint256 cursor = queue.cursor;
        next = cursor > height ? cursor : height + 1;
        for (; next <= block.number && gasleft() >= SCAN_GAS; next++) {
            uint256 entry = _blocks[next % KEPT];
            if (uint64(entry >> (64 * (validators - FEWEST))) > height) {
                found = true;
                break;
            }
        }
        if (next != cursor) queue.cursor = uint64(next);
    }

    function _number(uint256 height) private view returns (bytes32) {
        (bool ok, bytes memory answer) = NUMBERS.staticcall(abi.encode(height));
        return ok && answer.length == 32 ? abi.decode(answer, (bytes32)) : bytes32(0);
    }

    function _deliver(Request memory request, uint256 id, bytes32 mix) private returns (bool success) {
        uint256[] memory words = new uint256[](request.numWords);
        for (uint256 i = 0; i < words.length; i++) {
            words[i] = uint256(keccak256(abi.encode(mix, id, i)));
        }
        bytes memory data = abi.encodeWithSignature("rawFulfillRandomWords(uint256,uint256[])", id, words);
        address requester = request.requester;
        uint256 limit = request.callbackGasLimit;
        // Copies nothing back, so a long answer cannot cost anything
        assembly ("memory-safe") {
            success := call(limit, requester, 0, add(data, 32), mload(data), 0, 0)
        }
    }

    function _send(address to, uint256 amount) private {
        bool success;
        assembly ("memory-safe") {
            success := call(gas(), to, amount, 0, 0, 0, 0)
        }
        if (!success) revert PaymentRefused();
    }
}
