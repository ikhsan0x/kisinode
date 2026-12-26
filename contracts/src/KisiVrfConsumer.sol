// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// The contract of kips/kip-11.md.
interface IKisiVrf {
    function requestRandomWords(uint32 numWords, uint32 callbackGasLimit, uint8 validators)
        external
        payable
        returns (uint256 id);
    function requestPrice(uint32 numWords, uint32 callbackGasLimit) external view returns (uint256);
    function refunds(address requester) external view returns (uint256);
    function claim(address to) external;
}

/// Base of a contract that asks for random numbers. Override `fulfillRandomWords`, which
/// is called once a few blocks after `VRF.requestRandomWords`.
///
/// Close all bets before you ask. Give the callback enough gas and do not let it fail,
/// because it is not called again. A request without an answer ends after 255 blocks, and
/// its price can then be fetched with `VRF.claim`. Send `VRF.requestPrice` exactly, or have a
/// `receive` function, because what is too much comes back at once.
abstract contract KisiVrfConsumer {
    IKisiVrf internal constant VRF = IKisiVrf(0x4B49534900000000000000000000000000000003);

    error OnlyVrf();

    /// Called by the network. Do not override.
    function rawFulfillRandomWords(uint256 id, uint256[] calldata words) external {
        if (msg.sender != address(VRF)) revert OnlyVrf();
        fulfillRandomWords(id, words);
    }

    function fulfillRandomWords(uint256 id, uint256[] calldata words) internal virtual;
}
