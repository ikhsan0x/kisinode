// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

/// What is signed names the contract and the network, so nobody can use a signature
/// elsewhere. Nothing is stored or immutable, because clones share their code.
abstract contract Eip712 {
    bytes32 private constant DOMAIN =
        keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)");
    bytes32 private constant VERSION = keccak256("1");

    /// Name of the contract, as wallets show it before somebody signs.
    function _domainName() internal view virtual returns (string memory);

    // The name is part of ERC-2612
    // solhint-disable-next-line func-name-mixedcase
    function DOMAIN_SEPARATOR() public view returns (bytes32) {
        return keccak256(abi.encode(DOMAIN, keccak256(bytes(_domainName())), VERSION, block.chainid, address(this)));
    }

    /// For tools, see ERC-5267.
    function eip712Domain()
        external
        view
        returns (
            bytes1 fields,
            string memory name,
            string memory version,
            uint256 chainId,
            address verifyingContract,
            bytes32 salt,
            uint256[] memory extensions
        )
    {
        return (0x0f, _domainName(), "1", block.chainid, address(this), 0, new uint256[](0));
    }

    function _digest(bytes32 structHash) internal view returns (bytes32) {
        return keccak256(abi.encodePacked(bytes2(0x1901), DOMAIN_SEPARATOR(), structHash));
    }
}
