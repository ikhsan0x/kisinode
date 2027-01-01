// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Random numbers on request, see kips/kip-11.md and kips/kip-20.md. The network installs
/// this code without running a constructor, and calls `run` before the transactions of a
/// block. It has replaced `first/KisiVrf.sol`, whose storage it goes on with, so nothing may
/// move.
///
/// There is one queue for 2, 3 and 4 validators. A request of a queue is answered with the
/// number of its deciding block: the first block with a link after the request until which
/// that many different builders have shown one. The number is written down in that block, so
/// it does not matter when the answer is delivered.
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
    /// Requests of one requester that can wait at once, so that one cannot hold up all others.
    uint256 private constant MOST_WAITING = 64;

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
        /// Only for requests from before this code: no block before this one decides any of
        /// them.
        uint64 cursor;
    }

    /// The blocks that have decided requests of one queue, in order.
    struct Decisions {
        /// Place of the oldest one that can still be needed, and of the next new one.
        uint64 head;
        uint64 tail;
        /// Every request that no block has decided yet is from this block or a later one.
        /// Zero if there is none.
        uint64 undecided;
        /// Block of the newest request.
        uint64 newest;
    }

    /// Decides all requests from before block `until` that no earlier one has decided.
    struct Decision {
        uint64 until;
        uint64 height;
        bytes32 mix;
    }

    /// The node reads this: it is slot 0.
    uint256 public waiting;
    /// The four builders that showed a link most recently, all different, newest first,
    /// 64 bits each. Two that share these bits count as one, which only delays answers.
    uint256 private _builders;
    /// Height of the newest such block of each of them. Zero for none.
    uint256 private _heights;
    /// Only from before this code. For each of the last blocks with a call of `run`: the
    /// heights after which 2, 3 and 4 builders had shown a link by then, 64 bits each from
    /// the lowest. An entry that is left over from 256 blocks before cannot decide a request
    /// that still waits, because its heights lie before that request.
    mapping(uint256 place => uint256) private _blocks;
    mapping(uint256 validators => Queue) private _queues;
    mapping(uint256 id => Request) private _requests;
    /// Prices of requests that were never answered.
    mapping(address requester => uint256) public refunds;
    /// The first block that has run this code.
    uint256 private _since;
    mapping(uint256 validators => Decisions) private _decisions;
    mapping(uint256 validators => mapping(uint256 place => Decision)) private _decided;
    /// One more than the requests that wait, since this code is there. Never zero again,
    /// because filling an empty slot costs much more.
    mapping(address requester => uint256) private _waitingOf;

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
    error TooManyRequests();
    error PaidTooLittle(uint256 price);
    error NothingToClaim();
    error PaymentRefused();

    /// What a request costs in this block.
    function requestPrice(uint32 numWords, uint32 callbackGasLimit) public view returns (uint256) {
        return (callbackGasLimit + BASE_GAS + WORD_GAS * numWords) * block.basefee;
    }

    /// How many requests of an address wait. At most 64 can.
    function waitingOf(address requester) public view returns (uint256) {
        uint256 kept = _waitingOf[requester];
        return kept == 0 ? 0 : kept - 1;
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

        uint256 own = waitingOf(msg.sender);
        if (own >= MOST_WAITING) revert TooManyRequests();
        _waitingOf[msg.sender] = own + 2;

        Decisions storage decisions = _decisions[validators];
        if (decisions.undecided == 0) decisions.undecided = uint64(block.number);
        decisions.newest = uint64(block.number);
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
        if (_since == 0) _takeOver();
        // A number that depends on no new link could be known already
        if (!fresh) return;
        // A network without elected validators needs one builder
        uint256 count = validators == 0 ? 1 : validators;
        bytes32 mix;
        for (uint256 wanted = FEWEST; wanted <= MOST; wanted++) {
            uint256 place = (wanted < count ? wanted : count) - 1;
            uint64 until = uint64(heights >> (64 * place));
            Decisions storage decisions = _decisions[wanted];
            uint64 undecided = decisions.undecided;
            if (undecided == 0 || until <= undecided) continue;
            if (mix == 0) mix = _number(block.number);
            // New slots cost much more than used ones. Every request that a block has decided
            // is answered if the oldest one is undecided, so the places are free again
            uint256 oldest = (wanted << 64) | _queues[wanted].head;
            if (_requests[oldest].height >= undecided) (decisions.head, decisions.tail) = (0, 0);
            _decided[wanted][decisions.tail++] = Decision(until, uint64(block.number), mix);
            decisions.undecided = decisions.newest < until ? 0 : until;
        }
    }

    /// Goes on with the requests that wait since before this code.
    function _takeOver() private {
        _since = block.number;
        for (uint256 wanted = FEWEST; wanted <= MOST; wanted++) {
            Queue storage queue = _queues[wanted];
            if (queue.head == queue.tail) continue;
            uint256 first = (wanted << 64) | queue.head;
            uint256 last = (wanted << 64) | (queue.tail - 1);
            _decisions[wanted].undecided = _requests[first].height;
            _decisions[wanted].newest = _requests[last].height;
        }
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

            (uint256 decidedBy, bytes32 mix, bool complete) = _decision(queue, validators, request.height);
            if (!complete) return (earned, true);
            // What is decided stays, and everything else ends after a while
            if (mix == 0) {
                if (block.number <= request.height + PATIENCE) return (earned, false);
                if (gasleft() < EXPIRE_GAS) return (earned, true);
                _remove(queue, id, request.requester);
                refunds[request.requester] += request.price;
                emit Expired(id, request.requester, request.price);
                continue;
            }
            // 64/63, because a call keeps a 64th of the gas back
            uint256 limit = request.callbackGasLimit;
            if (gasleft() < limit + limit / 63 + SERVE_GAS) return (earned, true);

            _remove(queue, id, request.requester);
            earned += request.price;
            bool success = _deliver(request, id, mix);
            emit Fulfilled(id, decidedBy, mix, success);
        }
    }

    function _remove(Queue storage queue, uint256 id, address requester) private {
        delete _requests[id];
        queue.head++;
        waiting--;
        // Those from before this code were not counted
        if (waitingOf(requester) > 0) _waitingOf[requester]--;
    }

    /// Which block has decided a request of block `height`, and its number. No number if
    /// there is none within the time of a request. `complete` is false if the gas did not
    /// suffice to find out.
    function _decision(Queue storage queue, uint256 validators, uint256 height)
        private
        returns (uint256 decidedBy, bytes32 mix, bool complete)
    {
        if (height + 1 < _since) {
            (decidedBy, mix, complete) = _earlierDecision(queue, validators, height);
            // Also if its number is forgotten by now. Another one would be a second draw
            if (!complete || decidedBy != 0) return (decidedBy, mix, complete);
        }
        Decisions storage decisions = _decisions[validators];
        mapping(uint256 => Decision) storage decided = _decided[validators];
        uint64 head = decisions.head;
        uint64 tail = decisions.tail;
        uint64 first = head;
        while (head != tail && gasleft() >= SCAN_GAS) {
            Decision storage decision = decided[head];
            if (decision.until > height) {
                decidedBy = decision.height;
                if (decidedBy <= height + PATIENCE) mix = decision.mix;
                break;
            }
            // Later requests need an even later one
            head++;
        }
        if (head != first) decisions.head = head;
        complete = head == tail || decidedBy != 0;
    }

    /// The same for a block from before this code, in which nobody has written its number
    /// down. The network knows it for 256 blocks.
    function _earlierDecision(Queue storage queue, uint256 validators, uint256 height)
        private
        returns (uint256 decidedBy, bytes32 mix, bool complete)
    {
        uint256 cursor = queue.cursor;
        uint256 next = cursor > height ? cursor : height + 1;
        uint256 end = _since;
        while (next < end && gasleft() >= SCAN_GAS) {
            if (uint64(_blocks[next % KEPT] >> (64 * (validators - FEWEST))) > height) {
                decidedBy = next;
                mix = _number(next);
                break;
            }
            next++;
        }
        if (next != cursor) queue.cursor = uint64(next);
        complete = next == end || decidedBy != 0;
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
