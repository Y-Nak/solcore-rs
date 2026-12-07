# std's proofs

Lean proofs of std's functions, checked against std's own SAIL document.

```bash
cd std/proofs
solcore prove
```

`solcore prove` reads `std/solcore.toml` (`library = "std"`), writes std's document and its
loader to `.solcore/Sol/`, and runs `lake build`. solcore-lean is the sibling checkout
`../solcore-lean` of this repository, or the directory `SOLCORE_LEAN` names.

`StdProofs.lean` imports one module for each topic. A theorem named `*_every` states what
every run of a call does: its result and final state, or its revert data.
