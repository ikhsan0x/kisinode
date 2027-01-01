// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

/// Does whatever its input says: pays, creates, calls, destroys itself and reverts, inside
/// of each other. Only for the tests, which look for a way to make KISI out of nothing.
contract Chaos {
	/// The same in every copy, because those delegate to this contract.
	address private immutable ORIGINAL = address(this);

	event Did(uint8 what);

	constructor() payable {}

	receive() external payable {}

	fallback() external payable {
		run(msg.data);
	}

	function run(bytes calldata program) private {
		uint256 place;
		while (place < program.length) {
			uint8 what = uint8(program[place++]) % 9;
			if (what == 0) {
				revert();
			} else if (what == 1) {
				(bool paid, ) = target(program, place).call{value: share(program, place + 1)}("");
				emit Did(paid ? 1 : 101);
				place += 2;
			} else if (what == 2) {
				create(uint8(program[place]) % 4, share(program, place + 1));
				place += 2;
			} else if (what == 3) {
				uint256 end = place + 3 + uint8(program[place + 2]);
				(bool done, ) = target(program, place).call{value: share(program, place + 1)}(program[place + 3:end]);
				emit Did(done ? 3 : 103);
				place = end;
			} else if (what == 4) {
				uint256 end = place + 1 + uint8(program[place]);
				(bool done, ) = ORIGINAL.delegatecall(program[place + 1:end]);
				emit Did(done ? 4 : 104);
				place = end;
			} else if (what == 5) {
				selfdestruct(payable(target(program, place)));
			} else if (what == 6) {
				(uint256 slot, uint256 value) = (uint8(program[place]) % 4, uint8(program[place + 1]) % 3);
				assembly {
					sstore(slot, value)
					tstore(slot, value)
				}
				place += 2;
			} else if (what == 7) {
				uint256 end = place + 2 + uint8(program[place + 1]);
				(bool done, ) = target(program, place).staticcall(program[place + 2:end]);
				emit Did(done ? 7 : 107);
				place = end;
			} else {
				emit Did(8);
			}
		}
	}

	/// A small contract that runs the code of this one. Made again at the same address, if
	/// the earlier one is gone. Every block has four addresses of its own.
	function create(uint8 salt, uint256 value) private {
		bytes memory code = abi.encodePacked(
			hex"3d602d80600a3d3981f3363d3d373d3d3d363d73",
			ORIGINAL,
			hex"5af43d82803e903d91602b57fd5bf3"
		);
		address made;
		assembly {
			made := create2(value, add(code, 32), mload(code), add(salt, shl(8, number())))
		}
		emit Did(made == address(0) ? 102 : 2);
	}

	function child(uint8 salt) private view returns (address) {
		bytes32 code = keccak256(
			abi.encodePacked(hex"3d602d80600a3d3981f3363d3d373d3d3d363d73", ORIGINAL, hex"5af43d82803e903d91602b57fd5bf3")
		);
		return address(uint160(uint256(keccak256(abi.encodePacked(hex"ff", address(this), uint256(salt) + (block.number << 8), code)))));
	}

	function target(bytes calldata program, uint256 place) private view returns (address) {
		uint8 who = uint8(program[place]) % 10;
		if (who < 4) return child(who);
		if (who == 4) return address(this);
		if (who == 5) return msg.sender;
		if (who == 6) return tx.origin;
		if (who == 7) return ORIGINAL;
		if (who == 8) return address(uint160(0x7777 + uint8(program[place])));
		return address(1);
	}

	/// A part of what this contract has.
	function share(bytes calldata program, uint256 place) private view returns (uint256) {
		return (address(this).balance * (uint8(program[place]) % 5)) / 4;
	}
}
