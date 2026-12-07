import StdProofs.Bool
import StdProofs.Frame

/-! Word comparison: `gtWord`, `maxWord`, `minWord`. -/

open Solcore Solcore.Prove Solcore.Prove.StdLaws

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

solcore_prepare Sol.Std.std.gtWord.definition as GtWord
solcore_prepare Sol.Std.std.maxWord.definition as MaxWord
solcore_prepare Sol.Std.std.minWord.definition as MinWord

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem gtWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p GtWord.instantiation [] [.word a, .word b]) h
      (.ok (.bool (decide (a > b)))) h.evm := by
  solcore_run GtWord

@[solcore_law] theorem maxWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p MaxWord.instantiation [] [.word a, .word b]) h
      (.ok (.word (if a > b then a else b))) h.evm := by
  by_cases gt : a > b <;> solcore_run MaxWord [gt]

@[solcore_law] theorem minWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p MinWord.instantiation [] [.word a, .word b]) h
      (.ok (.word (if a > b then b else a))) h.evm := by
  by_cases gt : a > b <;> solcore_run MinWord [gt]

theorem maxWord_returns (a b : Word) (s : Evm.State) :
    Returns p (MaxWord.body p) [] [.word a, .word b] s (.word (if a > b then a else b)) s := by
  solcore_result MaxWord

theorem minWord_returns (a b : Word) (s : Evm.State) :
    Returns p (MinWord.body p) [] [.word a, .word b] s (.word (if a > b then b else a)) s := by
  solcore_result MinWord
end

open Determinism in
local instance : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program

/-- Every run of `maxWord(a, b)` returns the larger word, unsigned, and leaves the state. -/
theorem maxWord_every (a b : Word) (s : Evm.State) :
    EntryReturns std (MaxWord.body std) [] [.word a, .word b] s (.word (if a > b then a else b)) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame MaxWord) rfl (maxWord_returns (.refl _) a b s)

/-- Every run of `minWord(a, b)` returns the smaller word, unsigned, and leaves the state. -/
theorem minWord_every (a b : Word) (s : Evm.State) :
    EntryReturns std (MinWord.body std) [] [.word a, .word b] s (.word (if a > b then b else a)) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame MinWord) rfl (minWord_returns (.refl _) a b s)

end StdProofs
