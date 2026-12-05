pragma solcore;
enum Proxy<t> {
    Proxy
}
enum memory<t> {
    memory(word)
}
enum bytes {}
enum MemoryWordReader {}
function abi_decode(s: memory<bytes>, ty: Proxy<word>, r: Proxy<MemoryWordReader>) returns (word) {
    return 9;
}

// A local decoder exercises the bare-word storage lowering without std imports.
// #[deploy(0x) -> success]
// #[raw(0x, label = "field, earlier read, constructor argument") -> success(0x000000000000000000000000000000000000000000000000000000000000001100000000000000000000000000000000000000000000000000000000000000110000000000000000000000000000000000000000000000000000000000000009)]
contract C {
    x: word = 17;
    first: word = x;
    param: word;
    constructor(x: word) {
        param = x;
    }
    function main() {
        let a = x;
        let b = first;
        let c = param;
        assembly {
            mstore(0, a)
            mstore(32, b)
            mstore(64, c)
            return (0, 96)
        }
    }
}
