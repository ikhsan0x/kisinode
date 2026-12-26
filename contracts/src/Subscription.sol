// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// Regular payments that the network makes, see docs/DAPPS.md. Whoever pays schedules a
/// job that calls `pay`, for example every 30 days. The job is theirs: it holds the
/// amount and the receiver, and only they can cancel it, at any time.
///
/// - KISI: the job sends `amount` with every call, from its deposit.
/// - A token: also allow this contract to take it, with `approve`. WKISI is one.
///
/// It holds no money, has no owner, and no storage.
contract Subscription {
    using SafeERC20 for IERC20;

    IScheduler private constant SCHEDULER = IScheduler(0x4b49534900000000000000000000000000000004);

    /// A receiver must check `token` and `amount`: everybody chooses their own.
    event Paid(address indexed payer, address indexed receiver, address indexed token, uint256 amount);

    error OnlyScheduler();
    error WrongValue();
    error PaymentRefused();

    /// `token` is zero for KISI.
    function pay(address receiver, address token, uint256 amount) external payable {
        if (msg.sender != address(SCHEDULER)) revert OnlyScheduler();
        if (msg.value != (token == address(0) ? amount : 0)) revert WrongValue();
        // Not the caller, but whoever has scheduled the call pays. Everybody can schedule
        // a call to this function, but only with their own money
        (, address payer) = SCHEDULER.currentJob();
        emit Paid(payer, receiver, token, amount);
        if (token == address(0)) {
            (bool sent, ) = receiver.call{value: amount}("");
            if (!sent) revert PaymentRefused();
        } else {
            IERC20(token).safeTransferFrom(payer, receiver, amount);
        }
    }
}

interface IScheduler {
    function currentJob() external view returns (uint256 id, address owner);
}
