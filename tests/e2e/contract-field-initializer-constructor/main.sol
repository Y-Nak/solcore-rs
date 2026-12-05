pragma solcore;

import * from std;
import * from std.dispatch;

function seed() returns (uint256) {
    return 23;
}

// #[deploy(0x000000000000000000000000000000000000000000000000000000000000002800000000000000000000000000000000000000000000000000000000000000050000000000000000000000000000000000000000000000000000000000000004) -> success]
// #[raw(0x971217b7, label = "values()") -> success(0x0000000000000000000000000000000000000000000000000000000000000011000000000000000000000000000000000000000000000000000000000000001100000000000000000000000000000000000000000000000000000000000000170000000000000000000000000000000000000000000000000000000000000031)]
contract C {
    base: uint256 = 17;
    previous: uint256 = base;
    overwritten: uint256 = seed();
    saved: uint256;

    constructor(base: uint256, seed: (uint256, uint256)) {
        saved = overwritten;
        match (seed) {
            case (a, b) {
                overwritten = base + a + b;
            }
        }
    }

    function values() public returns (uint256, uint256, uint256, uint256) {
        return (base, previous, saved, overwritten);
    }
}
