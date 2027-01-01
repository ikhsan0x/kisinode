// SPDX-License-Identifier: MIT
pragma solidity =0.9.0;

/// Clones have no constructor, so a function sets them up, and only once.
abstract contract Once {
    bool private _done;

    error InvalidInitialization();

    /// Nobody should use the original itself.
    constructor() {
        _done = true;
    }

    modifier once() {
        if (_done) revert InvalidInitialization();
        _done = true;
        _;
    }
}
