pragma solcore;
import * from std;
import * from std.dispatch;
import * from std.Generic;
import * from std.ABIGeneric;

enum Row {
    Row(uint256, ())
}

// Generic field spelling predates the ABI value rule.
// #[deploy(0x) -> success]
// #[raw(0x3303550f0000000000000000000000000000000000000000000000000000000000000007, label = "f(uint256,)") -> success(0x0000000000000000000000000000000000000000000000000000000000000007)]
// #[raw(0x5d7813b8000000000000000000000000000000000000000000000000000000000000002000000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000000007, label = "a(uint256,[])") -> success(0x0000000000000000000000000000000000000000000000000000000000000007)]
contract C {
    function f(row: Row) public returns (Row) {
        return row;
    }
    function a(rows: calldata<array<Row>>) public returns (Row) {
        return rows[0];
    }
}
