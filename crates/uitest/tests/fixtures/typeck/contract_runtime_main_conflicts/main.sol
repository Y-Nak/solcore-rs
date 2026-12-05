pragma solcore;

contract Method {
    function main() {}
    function f() public {}
}

contract Fallback {
    fallback() {}
    function main() {}
}

contract Both {
    function f() public {}
    function main() {}
    fallback() payable {}
}
