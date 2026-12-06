pragma solcore;

// Bindings that are not of `comptime` type: an assignment to them is not
// refused by the comptime assignment rule (SC0257), and runs as before.
import * from std;
import * from std.dispatch;

enum Pair {
    Pair(word, word)
}

function takeStatic(comptime s: word) returns (word) {
    return s;
}

// A parameter of a function with a `comptime` result is not itself `comptime`.
function staticFrom(x: word) returns (comptime<word>) {
    x = 3;
    return x;
}

contract ComptimeAssignmentPins {
    // A name bound by a pattern over a `comptime` scrutinee is typed unstaged.
    // #[(5) -> 3]
    function patternWrite(input: uint256) public returns (uint256) {
        let b: comptime<Pair> = Pair(4, 5);
        match (b) {
            case (Pair(n, m)) {
                n = 3;
                return uint256(n);
            }
        }
    }

    // #[(5) -> 3]
    function patternAssemblyWrite(input: uint256) public returns (uint256) {
        let b: comptime<Pair> = Pair(4, 5);
        match (b) {
            case (Pair(n, m)) {
                assembly {
                    n := 3
                }
                return uint256(n);
            }
        }
    }

    // A runtime `let` that shadows a `comptime` name is its own binding.
    // #[(5) -> 7]
    function shadowWrite(input: uint256) public returns (uint256) {
        let p: comptime<word> = 1;
        {
            let p: word = 2;
            p = Typedef.rep(input);
            p += 2;
            return uint256(p);
        }
    }

    // #[(5) -> 4]
    function runtimeLocal(input: uint256) public returns (uint256) {
        let x: word = Typedef.rep(input);
        x = 3;
        x += 1;
        return uint256(x);
    }

    // A `let` without a `comptime` annotation, initialized from one.
    // #[(5) -> 3]
    function unannotatedCopy(input: uint256) public returns (uint256) {
        let p: comptime<word> = 1;
        let q = p;
        q = 3;
        return uint256(q);
    }

    // #[(5) -> 3]
    function staticResultParam(input: uint256) public returns (uint256) {
        return uint256(takeStatic(staticFrom(1)));
    }

    // A Yul `let` declares a new Yul variable; the source binding is unchanged.
    // #[(5) -> 4]
    function yulLetShadow(input: uint256) public returns (uint256) {
        let p: comptime<word> = 1;
        let r: word = 0;
        assembly {
            let p := 3
            r := add(p, 1)
        }
        return uint256(r);
    }
}
