// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

import {KisiCollection} from "./KisiCollection.sol";
import {KisiToken} from "./KisiToken.sol";
import {Clones} from "./lib/Clones.sol";

/// Makes tokens and collections with one cheap transaction, see kips/kip-16.md. Nobody owns
/// this contract, and it has no power over what it has made.
contract KisiFactory {
    address public immutable tokenCode;
    address public immutable collectionCode;
    /// Who has made a token or a collection with this contract. Zero for all others, which
    /// may have the same code but hide something: only this tells where they come from.
    mapping(address made => address) public creatorOf;

    event TokenCreated(address indexed token, address indexed creator, string name, string symbol);
    event CollectionCreated(address indexed collection, address indexed creator, string name, string symbol);

    constructor(address token, address collection) {
        tokenCode = token;
        collectionCode = collection;
    }

    /// `salt` can be any number that the caller has not used yet for a token.
    function createToken(KisiToken.Config calldata config, bytes32 salt) external returns (address token) {
        token = Clones.create(tokenCode, _salt(msg.sender, salt));
        creatorOf[token] = msg.sender;
        emit TokenCreated(token, msg.sender, config.name, config.symbol);
        KisiToken(token).initialize(config, msg.sender);
    }

    function createCollection(KisiCollection.Config calldata config, bytes32 salt)
        external
        returns (address collection)
    {
        collection = Clones.create(collectionCode, _salt(msg.sender, salt));
        creatorOf[collection] = msg.sender;
        emit CollectionCreated(collection, msg.sender, config.name, config.symbol);
        KisiCollection(collection).initialize(config);
    }

    /// The address is known before. Nobody else can take it.
    function tokenAddress(address creator, bytes32 salt) external view returns (address) {
        return Clones.addressOf(tokenCode, _salt(creator, salt));
    }

    function collectionAddress(address creator, bytes32 salt) external view returns (address) {
        return Clones.addressOf(collectionCode, _salt(creator, salt));
    }

    function _salt(address creator, bytes32 salt) private pure returns (bytes32) {
        return keccak256(abi.encode(creator, salt));
    }
}
