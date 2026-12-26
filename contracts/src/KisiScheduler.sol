// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Calls that are paid in advance and made by the network, see kips/kip-12.md. The network
/// installs this code without running a constructor, and calls `run` before the
/// transactions of a block once the time in slot 0 has come.
///
/// The jobs wait in a binary heap of one slot each: the time in the upper bits, the number
/// of the job in the lower 64. A job is in the heap at most once (`queued`). Cancelled and
/// paused jobs stay in it, and are thrown away when their time comes.
contract KisiScheduler {
    address private constant SYSTEM = 0xffffFFFfFFffffffffffffffFfFFFfffFFFfFFfE;

    /// Gas that a call pays for, on top of what it uses.
    uint256 private constant BASE_GAS = 800_000;
    /// The most that the scheduler itself needs for one job, without its data.
    uint256 private constant JOB_GAS = 1_200_000;
    uint256 private constant DATA_BYTE_GAS = 400;
    /// Needed to take any entry out of the heap.
    uint256 private constant TAKE_GAS = 600_000;
    /// For what is written after the gas of a job was measured.
    uint256 private constant TAIL_GAS = 20_000;
    uint256 private constant MOST_JOBS = 100;
    uint256 private constant MOST_FAILURES = 3;
    uint256 private constant SHORTEST_INTERVAL = 60;
    uint256 private constant FURTHEST_START = 10 * 365 days;

    struct Job {
        address owner;
        uint96 value;
        address target;
        uint32 gasLimit;
        /// Zero for a single call.
        uint32 interval;
        /// Place in the list of the owner.
        uint8 index;
        uint8 failures;
        bool paused;
        /// Whether the heap holds an entry for `nextTime`.
        bool queued;
        uint128 deposit;
        uint64 nextTime;
        /// Calls that are left, or zero for no end.
        uint32 runs;
    }

    struct JobView {
        address owner;
        address target;
        bytes data;
        uint96 value;
        uint32 gasLimit;
        uint32 interval;
        uint32 runs;
        uint64 nextTime;
        uint128 deposit;
        uint8 failures;
        bool paused;
    }

    /// Time of the first entry of the heap, or zero. The node reads this: it is slot 0.
    uint256 public nextTime;
    uint64 private _lastId;
    uint64 private _size;
    /// Entries at `_size` and above are old. They are kept, so that using their slot
    /// again costs little.
    mapping(uint256 place => uint256) private _heap;
    mapping(uint256 id => Job) private _jobs;
    mapping(uint256 id => bytes) private _data;
    /// Jobs that are not over.
    mapping(address owner => uint64[]) private _owned;
    mapping(address owner => uint256) public refunds;

    uint256 private transient _runningId;
    address private transient _runningOwner;

    event Scheduled(
        uint256 indexed id,
        address indexed owner,
        address indexed target,
        uint256 start,
        uint256 interval,
        uint256 runs
    );
    event ToppedUp(uint256 indexed id, address indexed from, uint256 amount);
    event Ran(uint256 indexed id, bool success, uint256 fee);
    event Paused(uint256 indexed id);
    event Resumed(uint256 indexed id, uint256 nextTime);
    event Cancelled(uint256 indexed id, uint256 rest);
    event Ended(uint256 indexed id, uint256 rest);
    event Claimed(address indexed owner, address indexed to, uint256 amount);

    error NotSystem();
    error BadTarget();
    error BadStart();
    error BadInterval();
    error BadGasLimit();
    error DataTooLong();
    error DepositTooSmall(uint256 needed);
    error DepositTooLarge();
    error TooManyJobs();
    error NoSuchJob();
    error NotOwner();
    error Running();
    error NothingToClaim();
    error PaymentRefused();

    /// The sender of the scheduler's calls must check the owner that this returns.
    function currentJob() external view returns (uint256 id, address owner) {
        return (_runningId, _runningOwner);
    }

    function job(uint256 id) external view returns (JobView memory) {
        Job storage j = _jobs[id];
        if (j.owner == address(0)) revert NoSuchJob();
        return
            JobView(
                j.owner,
                j.target,
                _data[id],
                j.value,
                j.gasLimit,
                j.interval,
                j.runs,
                j.nextTime,
                j.deposit,
                j.failures,
                j.paused
            );
    }

    /// Numbers of the jobs of `owner` that are not over, in no particular order.
    function jobsOf(address owner, uint256 offset, uint256 limit) external view returns (uint256[] memory ids) {
        uint64[] storage owned = _owned[owner];
        uint256 left = offset < owned.length ? owned.length - offset : 0;
        ids = new uint256[](limit < left ? limit : left);
        for (uint256 i = 0; i < ids.length; i++) {
            ids[i] = owned[offset + i];
        }
    }

    /// The most that the next call of a job can take from its deposit, at the base fee of
    /// this block.
    function runCost(uint256 id) external view returns (uint256) {
        Job storage j = _jobs[id];
        if (j.owner == address(0)) revert NoSuchJob();
        return j.value + _highestFee(_highestGas(j.gasLimit, _data[id].length));
    }

    function schedule(
        address target,
        bytes calldata data,
        uint96 value,
        uint32 gasLimit,
        uint64 start,
        uint32 interval,
        uint32 runs
    ) external payable returns (uint256 id) {
        // As the target it would be the sender of its own functions
        if (target == address(0) || target == address(this)) revert BadTarget();
        if (start <= block.timestamp || start > block.timestamp + FURTHEST_START) revert BadStart();
        if (interval == 0 ? runs > 1 : interval < SHORTEST_INTERVAL) revert BadInterval();
        if (gasLimit < 20_000 || gasLimit > 2_500_000) revert BadGasLimit();
        if (data.length > 1024) revert DataTooLong();
        uint256 needed = value + _highestFee(_highestGas(gasLimit, data.length));
        if (msg.value < needed) revert DepositTooSmall(needed);
        if (msg.value > type(uint128).max) revert DepositTooLarge();
        uint64[] storage owned = _owned[msg.sender];
        if (owned.length >= MOST_JOBS) revert TooManyJobs();

        id = ++_lastId;
        _jobs[id] = Job({
            owner: msg.sender,
            value: value,
            target: target,
            gasLimit: gasLimit,
            interval: interval,
            index: uint8(owned.length),
            failures: 0,
            paused: false,
            queued: true,
            deposit: uint128(msg.value),
            nextTime: start,
            runs: interval == 0 ? 1 : runs
        });
        _data[id] = data;
        owned.push(uint64(id));
        _push(_entry(start, id));
        emit Scheduled(id, msg.sender, target, start, interval, runs);
    }

    /// Adds to the deposit. If the owner does it, a paused job goes on.
    function topUp(uint256 id) external payable {
        Job storage j = _jobs[id];
        if (j.owner == address(0)) revert NoSuchJob();
        uint256 deposit = j.deposit + msg.value;
        if (deposit > type(uint128).max) revert DepositTooLarge();
        j.deposit = uint128(deposit);
        emit ToppedUp(id, msg.sender, msg.value);
        // Else anybody could make a job go on that fails at the cost of its owner
        if (msg.sender != j.owner || !j.paused) return;

        j.paused = false;
        j.failures = 0;
        if (!j.queued) {
            uint256 next = j.nextTime;
            if (next <= block.timestamp) {
                next = j.interval == 0 ? block.timestamp + SHORTEST_INTERVAL : _after(next, j.interval);
                j.nextTime = uint64(next);
            }
            j.queued = true;
            _push(_entry(next, id));
        }
        emit Resumed(id, j.nextTime);
    }

    function cancel(uint256 id) external {
        Job storage j = _jobs[id];
        if (j.owner != msg.sender) revert NotOwner();
        if (_runningId == id) revert Running();
        uint256 rest = j.deposit;
        _forget(id, msg.sender);
        refunds[msg.sender] += rest;
        emit Cancelled(id, rest);
    }

    function claim(address to) external {
        uint256 amount = refunds[msg.sender];
        if (amount == 0) revert NothingToClaim();
        refunds[msg.sender] = 0;
        emit Claimed(msg.sender, to, amount);
        bool success;
        assembly ("memory-safe") {
            success := call(gas(), to, amount, 0, 0, 0, 0)
        }
        if (!success) revert PaymentRefused();
    }

    /// Makes the calls that are due, as far as the gas of this call reaches. Returns the
    /// fees, which belong to the block.
    function run() external returns (uint256 earned) {
        if (msg.sender != SYSTEM) revert NotSystem();
        while (_size != 0) {
            uint256 entry = _heap[0];
            if (entry >> 64 > block.timestamp) break;
            // Measured from here, so that the job also pays for being loaded
            uint256 gasBefore = gasleft();
            if (gasBefore < TAKE_GAS) break;
            uint256 id = uint64(entry);
            Job storage j = _jobs[id];
            if (j.owner == address(0)) {
                _pop();
                continue;
            }
            if (j.paused) {
                j.queued = false;
                _pop();
                continue;
            }
            uint256 gasNeeded = _highestGas(j.gasLimit, _data[id].length);
            // Everything that is due waits, so that the order stays
            if (gasBefore < gasNeeded) break;
            uint256 highestFee = _highestFee(gasNeeded);
            if (j.deposit < j.value + highestFee) {
                j.paused = true;
                j.queued = false;
                _pop();
                emit Paused(id);
                continue;
            }
            earned += _make(id, j, gasBefore, highestFee);
        }
    }

    /// Makes one call. Everything is planned and set aside before it, so that the target
    /// finds a finished state. The job cannot be cancelled during the call.
    function _make(uint256 id, Job storage j, uint256 gasBefore, uint256 highestFee) private returns (uint256 fee) {
        bool last = _plan(id, j, highestFee);
        bool success = _call(id, j);
        // Added to the deposit, which may have grown by a top-up during the call
        uint256 unused = highestFee + (success ? 0 : j.value);
        fee = last ? _end(id, j, unused, gasBefore, highestFee) : _keep(id, j, unused, success, gasBefore, highestFee);
        emit Ran(id, success, fee);
    }

    /// Sets the next time and reserves the value and the highest fee.
    function _plan(uint256 id, Job storage j, uint256 highestFee) private returns (bool last) {
        uint256 runs = j.runs;
        last = runs == 1;
        if (runs > 1) j.runs = uint32(runs - 1);
        j.deposit -= uint128(j.value + highestFee);
        if (last) {
            j.queued = false;
            _pop();
        } else {
            uint256 next = _after(j.nextTime, j.interval);
            j.nextTime = uint64(next);
            _sink(_entry(next, id));
        }
    }

    function _call(uint256 id, Job storage j) private returns (bool success) {
        _runningId = id;
        _runningOwner = j.owner;
        address target = j.target;
        uint256 value = j.value;
        uint256 gasLimit = j.gasLimit;
        bytes memory data = _data[id];
        // Copies nothing back, so a long answer cannot cost anything
        assembly ("memory-safe") {
            success := call(gasLimit, target, value, add(data, 32), mload(data), 0, 0)
        }
        _runningId = 0;
        _runningOwner = address(0);
    }

    /// The job is over, and the owner gets the rest.
    function _end(uint256 id, Job storage j, uint256 unused, uint256 gasBefore, uint256 highestFee)
        private
        returns (uint256 fee)
    {
        address owner = j.owner;
        uint256 rest = j.deposit + unused;
        _forget(id, owner);
        refunds[owner] += rest;
        fee = _fee(gasBefore, highestFee);
        refunds[owner] -= fee;
        emit Ended(id, rest - fee);
    }

    /// The job goes on, unless it has failed too often.
    function _keep(uint256 id, Job storage j, uint256 unused, bool success, uint256 gasBefore, uint256 highestFee)
        private
        returns (uint256 fee)
    {
        j.deposit += uint128(unused);
        if (success) {
            j.failures = 0;
        } else if (++j.failures >= MOST_FAILURES) {
            j.paused = true;
            emit Paused(id);
        }
        fee = _fee(gasBefore, highestFee);
        j.deposit -= uint128(fee);
    }

    function _fee(uint256 gasBefore, uint256 highestFee) private view returns (uint256) {
        uint256 fee = (gasBefore - gasleft() + TAIL_GAS + BASE_GAS) * block.basefee;
        return fee < highestFee ? fee : highestFee;
    }

    /// The most gas that one job can use. 64/63, because a call keeps a 64th back.
    function _highestGas(uint256 gasLimit, uint256 dataLength) private pure returns (uint256) {
        return gasLimit + gasLimit / 63 + JOB_GAS + DATA_BYTE_GAS * dataLength;
    }

    function _highestFee(uint256 highestGas) private view returns (uint256) {
        return (highestGas + BASE_GAS) * block.basefee;
    }

    /// The first time of the rhythm of `planned` that has not passed. `planned` has.
    function _after(uint256 planned, uint256 interval) private view returns (uint256) {
        return planned + ((block.timestamp - planned) / interval + 1) * interval;
    }

    function _forget(uint256 id, address owner) private {
        uint64[] storage owned = _owned[owner];
        uint256 index = _jobs[id].index;
        uint64 moved = owned[owned.length - 1];
        if (moved != id) {
            owned[index] = moved;
            _jobs[moved].index = uint8(index);
        }
        owned.pop();
        delete _data[id];
        delete _jobs[id];
    }

    function _entry(uint256 time, uint256 id) private pure returns (uint256) {
        return (time << 64) | id;
    }

    /// Adds an entry and moves it up to its place.
    function _push(uint256 entry) private {
        uint256 place = _size++;
        while (place > 0) {
            uint256 parent = (place - 1) / 2;
            uint256 above = _heap[parent];
            if (above < entry) break;
            _heap[place] = above;
            place = parent;
        }
        _heap[place] = entry;
        _first();
    }

    /// Removes the first entry.
    function _pop() private {
        uint256 size = --_size;
        if (size == 0) nextTime = 0;
        else _sink(_heap[size]);
    }

    /// Puts an entry in place of the first one and moves it down to its place.
    function _sink(uint256 entry) private {
        uint256 size = _size;
        uint256 place = 0;
        while (2 * place + 1 < size) {
            uint256 child = 2 * place + 1;
            uint256 below = _heap[child];
            if (child + 1 < size) {
                uint256 other = _heap[child + 1];
                if (other < below) (child, below) = (child + 1, other);
            }
            if (entry < below) break;
            _heap[place] = below;
            place = child;
        }
        _heap[place] = entry;
        _first();
    }

    function _first() private {
        nextTime = _heap[0] >> 64;
    }
}
