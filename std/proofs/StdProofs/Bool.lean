import StdProofs.Comparison
import StdProofs.Frame

/-! The booleans of `std`: `not`, `and`, `or`, `tobool`, `frombool`. -/

open Solcore Solcore.Prove Solcore.Prove.StdLaws

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

solcore_prepare Sol.Std.std.not.definition as NotB
solcore_prepare Sol.Std.std.and.definition as AndB
solcore_prepare Sol.Std.std.or.definition as OrB
solcore_prepare Sol.Std.std.tobool.definition as ToBool
solcore_prepare Sol.Std.std.frombool.definition as FromBool

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem not_law (b : Bool) (h : Heap) :
    CallOutcome (applyFunction p NotB.instantiation [] [.bool b]) h (.ok (.bool (!b))) h.evm := by
  cases b <;> solcore_run NotB

@[solcore_law] theorem and_law (x y : Bool) (h : Heap) :
    CallOutcome (applyFunction p AndB.instantiation [] [.bool x, .bool y]) h (.ok (.bool (x && y))) h.evm := by
  cases x <;> cases y <;> solcore_run AndB

@[solcore_law] theorem or_law (x y : Bool) (h : Heap) :
    CallOutcome (applyFunction p OrB.instantiation [] [.bool x, .bool y]) h (.ok (.bool (x || y))) h.evm := by
  cases x <;> cases y <;> solcore_run OrB

@[solcore_law] theorem tobool_law (w : Word) (h : Heap) :
    CallOutcome (applyFunction p ToBool.instantiation [] [.word w]) h
      (.ok (.bool (decide (w ≠ Word.zero)))) h.evm := by
  by_cases zero : w = Word.zero <;> solcore_run ToBool [zero]

@[solcore_law] theorem frombool_law (b : Bool) (h : Heap) :
    CallOutcome (applyFunction p FromBool.instantiation [] [.bool b]) h (.ok (.word (flagWord b))) h.evm := by
  cases b <;> solcore_run FromBool [flagWord]

theorem not_returns (b : Bool) (s : Evm.State) :
    Returns p (NotB.body p) [] [.bool b] s (.bool (!b)) s := by
  solcore_result NotB

theorem and_returns (x y : Bool) (s : Evm.State) :
    Returns p (AndB.body p) [] [.bool x, .bool y] s (.bool (x && y)) s := by
  solcore_result AndB

theorem or_returns (x y : Bool) (s : Evm.State) :
    Returns p (OrB.body p) [] [.bool x, .bool y] s (.bool (x || y)) s := by
  solcore_result OrB

theorem tobool_returns (w : Word) (s : Evm.State) :
    Returns p (ToBool.body p) [] [.word w] s (.bool (decide (w ≠ Word.zero))) s := by
  solcore_result ToBool

theorem frombool_returns (b : Bool) (s : Evm.State) :
    Returns p (FromBool.body p) [] [.bool b] s (.word (flagWord b)) s := by
  solcore_result FromBool
end

open Determinism in
local instance : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program
private abbrev catalog := Sol.Std.faultCatalog

/-- Every run of `not(b)` returns `!b` and leaves the state as it was. -/
theorem not_every (b : Bool) (s : Evm.State) :
    EntryReturns std (NotB.body std) [] [.bool b] s (.bool (!b)) s :=
  Returns.atEntry catalog (function_frame catalog.bodies (functionInstance?_sound (NotB.instance_eq _ (.refl _))))
    rfl (not_returns (.refl _) b s)

/-- Every run of `and(x, y)` returns `x && y` and leaves the state as it was. -/
theorem and_every (x y : Bool) (s : Evm.State) :
    EntryReturns std (AndB.body std) [] [.bool x, .bool y] s (.bool (x && y)) s :=
  Returns.atEntry catalog (function_frame catalog.bodies (functionInstance?_sound (AndB.instance_eq _ (.refl _))))
    rfl (and_returns (.refl _) x y s)

/-- Every run of `or(x, y)` returns `x || y` and leaves the state as it was. -/
theorem or_every (x y : Bool) (s : Evm.State) :
    EntryReturns std (OrB.body std) [] [.bool x, .bool y] s (.bool (x || y)) s :=
  Returns.atEntry catalog (function_frame catalog.bodies (functionInstance?_sound (OrB.instance_eq _ (.refl _))))
    rfl (or_returns (.refl _) x y s)

/-- Every run of `tobool(w)` returns whether `w` is not zero. -/
theorem tobool_every (w : Word) (s : Evm.State) :
    EntryReturns std (ToBool.body std) [] [.word w] s (.bool (decide (w ≠ Word.zero))) s :=
  Returns.atEntry catalog (function_frame catalog.bodies (functionInstance?_sound (ToBool.instance_eq _ (.refl _))))
    rfl (tobool_returns (.refl _) w s)

/-- Every run of `frombool(b)` returns 1 for `true` and 0 for `false`. -/
theorem frombool_every (b : Bool) (s : Evm.State) :
    EntryReturns std (FromBool.body std) [] [.bool b] s (.word (flagWord b)) s :=
  Returns.atEntry catalog (function_frame catalog.bodies (functionInstance?_sound (FromBool.instance_eq _ (.refl _))))
    rfl (frombool_returns (.refl _) b s)

end StdProofs
