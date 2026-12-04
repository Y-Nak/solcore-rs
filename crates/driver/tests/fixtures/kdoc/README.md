# K document golden files

`ownable.k.json` and `128minierc20.k.json` are the respective `main.k.json`
outputs. Both entry files reach the same `std.k.json`, so they share one copy.
The CLI tests compare the files byte for byte.

Run these commands from the repository root to regenerate the files.

```sh
set -e
for fixture in ownable 128minierc20; do
    cargo run --offline -p solcore-driver -- --std-root std --emit-k \
        -o "target/kdoc-golden/$fixture" "tests/e2e/$fixture/main.sol"
done
cmp target/kdoc-golden/ownable/std.k.json target/kdoc-golden/128minierc20/std.k.json
cp target/kdoc-golden/ownable/std.k.json crates/driver/tests/fixtures/kdoc/std.k.json
for fixture in ownable 128minierc20; do
    cp "target/kdoc-golden/$fixture/main.k.json" "crates/driver/tests/fixtures/kdoc/$fixture.k.json"
done
```
