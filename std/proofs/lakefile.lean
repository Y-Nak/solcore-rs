import Lake
open Lake DSL

package StdProofs where
  leanOptions := #[⟨`warningAsError, true⟩]

/-- solcore-lean is the sibling checkout of this solcore-rs checkout, unless `SOLCORE_LEAN`
names it (absolute, or relative to this directory). Lake reads the variable when it
configures the package and keeps the path in `lake-manifest.json`: after changing it,
remove that file and run `lake build -R` once. -/
require «solcore-lean» from run_io do
  return System.FilePath.mk ((← IO.getEnv "SOLCORE_LEAN").getD "../../../solcore-lean")

@[default_target]
lean_lib StdProofs where
  globs := #[.andSubmodules `StdProofs]

-- The generated loader; `solcore prove` writes it.
@[default_target]
lean_lib Sol where
  srcDir := ".solcore"
  globs := #[.submodules `Sol]
