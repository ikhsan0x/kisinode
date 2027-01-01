// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {SharedWallet} from "./SharedWallet.sol";
import {Clones} from "./lib/Clones.sol";
import {Owners} from "./lib/Owners.sol";

/// Makes shared wallets, see kips/kip-17.md. Nobody owns this contract, and it has no power
/// over the wallets.
contract SharedWalletFactory {
    address public immutable walletCode;
    /// Whether this contract has made a wallet. Others may have the same code and answer in
    /// the same way, but hide more owners: only this tells that there are none.
    mapping(address wallet => bool) public isWallet;

    event WalletCreated(address indexed wallet, address[] owners, uint8 threshold);

    error OwnersHaveChanged(address wallet);

    constructor(address wallet) {
        walletCode = wallet;
    }

    /// The address follows from the owners, so it does not matter who sends this, and
    /// money can wait there before. Does nothing if the wallet exists already, and fails if
    /// it belongs to others by now.
    function createWallet(address[] calldata owners, uint8 threshold, bytes32 salt) external returns (address wallet) {
        wallet = walletAddress(owners, threshold, salt);
        if (isWallet[wallet]) {
            if (SharedWallet(payable(wallet)).version() != 1) revert OwnersHaveChanged(wallet);
            return wallet;
        }
        isWallet[wallet] = true;
        Clones.create(walletCode, _salt(owners, threshold, salt));
        emit WalletCreated(wallet, owners, threshold);
        SharedWallet(payable(wallet)).initialize(owners, threshold);
    }

    /// Fails if there can be no such wallet, so nobody sends money there.
    function walletAddress(address[] calldata owners, uint8 threshold, bytes32 salt) public view returns (address) {
        Owners.check(owners, threshold);
        return Clones.addressOf(walletCode, _salt(owners, threshold, salt));
    }

    function _salt(address[] calldata owners, uint8 threshold, bytes32 salt) private pure returns (bytes32) {
        return keccak256(abi.encode(owners, threshold, salt));
    }
}
