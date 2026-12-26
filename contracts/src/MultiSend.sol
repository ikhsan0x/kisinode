// SPDX-License-Identifier: MIT
pragma solidity ^0.8.30;

/// Payments to many with one signature, with the functions of Disperse, see
/// kips/kip-13.md. If one payment fails, none happens. Holds nothing and has no storage.
contract MultiSend {
    error LengthsDiffer();
    error PaymentRefused(address recipient);
    error NotAToken(address token);
    error TokenFailed(address token);

    /// Pays KISI. What is left comes back.
    function disperseEther(address[] calldata recipients, uint256[] calldata values) external payable {
        if (recipients.length != values.length) revert LengthsDiffer();
        uint256 left = msg.value;
        for (uint256 i = 0; i < recipients.length; i++) {
            // Fails before the payment if more was promised than sent
            left -= values[i];
            _pay(recipients[i], values[i]);
        }
        if (left > 0) _pay(msg.sender, left);
    }

    /// Takes the sum of the tokens once, then pays.
    function disperseToken(address token, address[] calldata recipients, uint256[] calldata values) external {
        _check(token, recipients.length, values.length);
        uint256 total = 0;
        for (uint256 i = 0; i < values.length; i++) {
            total += values[i];
        }
        _token(token, abi.encodeWithSignature("transferFrom(address,address,uint256)", msg.sender, address(this), total));
        for (uint256 i = 0; i < recipients.length; i++) {
            _token(token, abi.encodeWithSignature("transfer(address,uint256)", recipients[i], values[i]));
        }
    }

    /// Takes every payment from the sender directly, for tokens that keep a part.
    function disperseTokenSimple(address token, address[] calldata recipients, uint256[] calldata values) external {
        _check(token, recipients.length, values.length);
        for (uint256 i = 0; i < recipients.length; i++) {
            _token(
                token,
                abi.encodeWithSignature("transferFrom(address,address,uint256)", msg.sender, recipients[i], values[i])
            );
        }
    }

    function _check(address token, uint256 recipients, uint256 values) private view {
        if (recipients != values) revert LengthsDiffer();
        if (token.code.length == 0) revert NotAToken(token);
    }

    function _pay(address recipient, uint256 value) private {
        bool success;
        assembly ("memory-safe") {
            success := call(gas(), recipient, value, 0, 0, 0, 0)
        }
        if (!success) revert PaymentRefused(recipient);
    }

    /// Accepts an answer of `true` or no answer at all, as some old tokens give.
    function _token(address token, bytes memory data) private {
        bool success;
        uint256 length;
        uint256 answer;
        // Copies one word at most, so a long answer cannot cost anything
        assembly ("memory-safe") {
            success := call(gas(), token, 0, add(data, 32), mload(data), 0, 32)
            length := returndatasize()
            answer := mload(0)
        }
        if (!success || (length != 0 && (length < 32 || answer != 1))) revert TokenFailed(token);
    }
}
