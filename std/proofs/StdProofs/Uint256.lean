import StdProofs.Word

/-! `std.panic`, the checked helpers `uAddChecked`, `uSubChecked`, and `uint256`'s
`Typedef` round trip and checked `add` and `sub`. -/

open Solcore Solcore.Prove

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

solcore_prepare Sol.Std.std.panic.definition as Panic
solcore_prepare Sol.Std.std.uAddChecked.definition as CheckedAdd
solcore_prepare Sol.Std.std.uSubChecked.definition as CheckedSub
solcore_prepare Sol.Std.std.«impl#Typedef<uint256,word>».abs.definition as UintAbs
solcore_prepare Sol.Std.std.«impl#Typedef<uint256,word>».rep.definition as UintRep
solcore_prepare Sol.Std.std.«impl#Add<uint256>».add.definition as UintAdd
solcore_prepare Sol.Std.std.«impl#Sub<uint256>».sub.definition as UintSub

/-- A value of a one-word nominal type, as its constructor builds it. -/
noncomputable abbrev wrapped (id : Resolved.DeclarationId) (w : Word) : Value :=
  .constructed ⟨⟨id, 0⟩, [], [.word], TypeSystem.Ty.nominal id []⟩ [.word w]

noncomputable abbrev uintValue (w : Word) : Value := wrapped Sol.Std.std.uint256.id w

/-- The unsigned sum fits in a word. -/
abbrev AddFits (a b : Word) : Prop := a ≤ a.add b
/-- The unsigned difference does not go below zero. -/
abbrev SubFits (a b : Word) : Prop := b ≤ a

def panicSelector : Word := (Word.ofNatModulo 0x4e487b71).shiftLeft (Word.ofNatModulo 224)
/-- Solidity's `Panic(uint256)` revert data. -/
def panicBytes (code : Word) : Evm.Bytes := [0x4e, 0x48, 0x7b, 0x71] ++ Evm.wordBytes code
/-- Memory after `panic` wrote its selector and code. -/
def panicState (code : Word) (s : Evm.State) : Evm.State :=
  { s with memory := Evm.writeWord (Evm.writeWord s.memory 0 panicSelector) 4 code,
           memorySize := max s.memorySize 64 }

def arithmeticCode := Word.ofNatModulo 17
def checkedResult (fits : Bool) (v : Value) : Except Stop Value :=
  if fits then .ok v else .error (.fault (.halted (.revert (panicBytes arithmeticCode))))
def checkedState (fits : Bool) (s : Evm.State) : Evm.State :=
  if fits then s else panicState arithmeticCode s

private theorem panic_read (mem : Nat → Evm.Byte) (code : Word) :
    Evm.readBytes (Evm.writeWord (Evm.writeWord mem 0 panicSelector) 4 code) 0 36 = panicBytes code := by
  have four : (Evm.wordBytes panicSelector).take 4 = [0x4e, 0x48, 0x7b, 0x71] := by decide +kernel
  unfold panicBytes
  rw [← four]
  apply List.ext_getElem
  · simp
  · intro i left _
    have inside : i < 36 := by simpa using left
    by_cases firstFour : i < 4
    · rw [List.getElem_append_left (by simpa using firstFour)]
      have first : i < 32 := by omega
      simp [Evm.readBytes, Evm.writeWord, Evm.writeBytes, Nat.not_le.mpr firstFour, first]
    · rw [List.getElem_append_right (by simpa using Nat.le_of_not_gt firstFour)]
      simp [Evm.readBytes, Evm.writeWord, Evm.writeBytes, Nat.le_of_not_gt firstFour, inside]

@[solcore_eval] theorem atMostMax (x : Word) : x ≤ Word.maximum := by
  have hx := x.isLt
  change x.val ≤ Core.wordModulus - 1
  omega

@[solcore_eval] theorem not_zero : Word.zero.bitNot = Word.maximum := rfl

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem mstore_zero (v : Word) (h : Heap) :
    CallOutcome (applyFunction p Mstore.instantiation [] [.word Word.zero, .word v]) h (.ok .unit)
      { h.evm with memory := Evm.writeWord h.evm.memory 0 v, memorySize := max h.evm.memorySize 32 } := by
  apply mstore_op ext
  rfl

@[solcore_law] theorem mstore_four (v : Word) (h : Heap) :
    CallOutcome (applyFunction p Mstore.instantiation [] [.word (Word.ofNatModulo 4), .word v]) h
      (.ok .unit) { h.evm with memory := Evm.writeWord h.evm.memory 4 v, memorySize := max h.evm.memorySize 64 } := by
  apply mstore_op ext
  rfl

@[solcore_law] theorem revert_36 (h : Heap) :
    CallOutcome (applyFunction p RevertOp.instantiation [] [.word Word.zero, .word (Word.ofNatModulo 36)]) h
      (.error (.fault (.halted (.revert (Evm.readBytes h.evm.memory 0 36)))))
      {h.evm with memorySize := max h.evm.memorySize 64} := by
  apply revert_op ext
  rfl

@[solcore_law] theorem panic_law (code : Word) (h : Heap) :
    CallOutcome (applyFunction p Panic.instantiation [] [.word code]) h
      (.error (.fault (.halted (.revert (panicBytes code))))) (panicState code h.evm) := by
  solcore_run Panic [← panicSelector.eq_def, panic_read, panicState, Nat.max_assoc]

@[solcore_law] theorem checkedAdd_law (a b m : Word) (h : Heap) :
    let fits := decide (AddFits a b ∧ a.add b ≤ m)
    CallOutcome (applyFunction p CheckedAdd.instantiation [] [.word a, .word b, .word m]) h
      (checkedResult fits (.word (a.add b))) (checkedState fits h.evm) := by
  dsimp only
  have branch : ((decide (a.add b < a)) || (decide (m < a.add b))) =
      !(decide (AddFits a b ∧ a.add b ≤ m)) := by
    simp [AddFits, Bool.not_and, ← decide_not, Fin.not_le]
  by_cases ok : AddFits a b ∧ a.add b ≤ m <;>
    solcore_run CheckedAdd [branch, ok, checkedResult, checkedState, arithmeticCode]

@[solcore_law] theorem checkedSub_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p CheckedSub.instantiation [] [.word a, .word b]) h
      (checkedResult (decide (SubFits a b)) (.word (a.sub b))) (checkedState (decide (SubFits a b)) h.evm) := by
  by_cases low : a < b <;>
    solcore_run CheckedSub [low, SubFits, checkedResult, checkedState, arithmeticCode,
      show (b ≤ a) ↔ ¬ (a < b) from Iff.symm Fin.not_lt]

@[solcore_law] theorem uintAbs_law (x : Word) (h : Heap) :
    CallOutcome (invokeBody p (UintAbs.body p) [] [.word x]) h (.ok (uintValue x)) h.evm := by
  solcore_run UintAbs [wrapped]

@[solcore_law] theorem uintRep_law (x : Word) (h : Heap) :
    CallOutcome (invokeBody p (UintRep.body p) [] [uintValue x]) h (.ok (.word x)) h.evm := by
  solcore_run UintRep

@[solcore_law] theorem uintAdd_law (a b : Word) (h : Heap) :
    CallOutcome (invokeBody p (UintAdd.body p) [] [uintValue a, uintValue b]) h
      (checkedResult (decide (AddFits a b)) (uintValue (a.add b))) (checkedState (decide (AddFits a b)) h.evm) := by
  by_cases ok : AddFits a b <;>
    solcore_run UintAdd [checkedResult, checkedState, ok]

@[solcore_law] theorem uintSub_law (a b : Word) (h : Heap) :
    CallOutcome (invokeBody p (UintSub.body p) [] [uintValue a, uintValue b]) h
      (checkedResult (decide (SubFits a b)) (uintValue (a.sub b))) (checkedState (decide (SubFits a b)) h.evm) := by
  by_cases ok : SubFits a b <;> solcore_run UintSub [checkedResult, checkedState, ok]

theorem uintAdd_returns (a b : Word) (s : Evm.State) (ok : AddFits a b) :
    Returns p (UintAdd.body p) [] [uintValue a, uintValue b] s (uintValue (a.add b)) s := by
  solcore_result UintAdd [checkedResult, checkedState, ok]

theorem uintAdd_reverts (a b : Word) (s : Evm.State) (over : ¬ AddFits a b) :
    Reverts p (UintAdd.body p) [] [uintValue a, uintValue b] s (panicBytes arithmeticCode) := by
  solcore_result UintAdd [checkedResult, checkedState, over]

theorem uintSub_returns (a b : Word) (s : Evm.State) (ok : SubFits a b) :
    Returns p (UintSub.body p) [] [uintValue a, uintValue b] s (uintValue (a.sub b)) s := by
  solcore_result UintSub [checkedResult, checkedState, ok]

theorem uintSub_reverts (a b : Word) (s : Evm.State) (under : ¬ SubFits a b) :
    Reverts p (UintSub.body p) [] [uintValue a, uintValue b] s (panicBytes arithmeticCode) := by
  solcore_result UintSub [checkedResult, checkedState, under]

theorem panic_reverts (code : Word) (s : Evm.State) :
    Reverts p (Panic.body p) [] [.word code] s (panicBytes code) := by
  solcore_result Panic

theorem uintRep_returns (x : Word) (s : Evm.State) :
    Returns p (UintRep.body p) [] [uintValue x] s (.word x) s := by
  solcore_result UintRep

theorem uintAbs_returns (x : Word) (s : Evm.State) :
    Returns p (UintAbs.body p) [] [.word x] s (uintValue x) s := by
  solcore_result UintAbs
end

open Determinism in
local instance : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program
private abbrev catalog := Sol.Std.faultCatalog

private theorem addFrame : FrameAdmitted std (UintAdd.body std).context (UintAdd.body std).source :=
  std_method_frame Sol.Std.std.«impl#Add<uint256>».signature Sol.Std.std.«impl#Add<uint256>».add.signature
    Sol.Std.std.Add.signature Sol.Std.std.«impl#Add<uint256>».add.definition 0

private theorem subFrame : FrameAdmitted std (UintSub.body std).context (UintSub.body std).source :=
  std_method_frame Sol.Std.std.«impl#Sub<uint256>».signature Sol.Std.std.«impl#Sub<uint256>».sub.signature
    Sol.Std.std.Sub.signature Sol.Std.std.«impl#Sub<uint256>».sub.definition 0

private theorem repFrame : FrameAdmitted std (UintRep.body std).context (UintRep.body std).source :=
  std_method_frame Sol.Std.std.«impl#Typedef<uint256,word>».signature
    Sol.Std.std.«impl#Typedef<uint256,word>».rep.signature Sol.Std.std.Typedef.signature
    Sol.Std.std.«impl#Typedef<uint256,word>».rep.definition 1

private theorem absFrame : FrameAdmitted std (UintAbs.body std).context (UintAbs.body std).source :=
  std_method_frame Sol.Std.std.«impl#Typedef<uint256,word>».signature
    Sol.Std.std.«impl#Typedef<uint256,word>».abs.signature Sol.Std.std.Typedef.signature
    Sol.Std.std.«impl#Typedef<uint256,word>».abs.definition 0

/-- Every run of `panic(code)` reverts with Solidity's `Panic(code)` data. -/
theorem panic_every (code : Word) (s : Evm.State) :
    EntryRevertsExact std (Panic.body std) [] [.word code] s (panicBytes code) :=
  Reverts.atEntryExact catalog (std_function_frame Panic) rfl (panic_reverts (.refl _) code s)

/-- When `a + b` fits in 256 bits, every run of `uint256`'s `+` returns the sum and leaves
the state as it was. -/
theorem uintAdd_every (a b : Word) (s : Evm.State) (ok : AddFits a b) :
    EntryReturns std (UintAdd.body std) [] [uintValue a, uintValue b] s (uintValue (a.add b)) s :=
  Returns.atEntry catalog addFrame rfl (uintAdd_returns (.refl _) a b s ok)

/-- When `a + b` does not fit, every run of `uint256`'s `+` reverts with `Panic(0x11)`. -/
theorem uintAdd_overflow_every (a b : Word) (s : Evm.State) (over : ¬ AddFits a b) :
    EntryRevertsExact std (UintAdd.body std) [] [uintValue a, uintValue b] s (panicBytes arithmeticCode) :=
  Reverts.atEntryExact catalog addFrame rfl (uintAdd_reverts (.refl _) a b s over)

/-- When `b ≤ a`, every run of `uint256`'s `-` returns `a - b` and leaves the state. -/
theorem uintSub_every (a b : Word) (s : Evm.State) (ok : SubFits a b) :
    EntryReturns std (UintSub.body std) [] [uintValue a, uintValue b] s (uintValue (a.sub b)) s :=
  Returns.atEntry catalog subFrame rfl (uintSub_returns (.refl _) a b s ok)

/-- When `a < b`, every run of `uint256`'s `-` reverts with `Panic(0x11)`. -/
theorem uintSub_underflow_every (a b : Word) (s : Evm.State) (under : ¬ SubFits a b) :
    EntryRevertsExact std (UintSub.body std) [] [uintValue a, uintValue b] s (panicBytes arithmeticCode) :=
  Reverts.atEntryExact catalog subFrame rfl (uintSub_reverts (.refl _) a b s under)

/-- Every run of `Typedef.rep` on `uint256(x)` returns `x`. -/
theorem uintRep_every (x : Word) (s : Evm.State) :
    EntryReturns std (UintRep.body std) [] [uintValue x] s (.word x) s :=
  Returns.atEntry catalog repFrame rfl (uintRep_returns (.refl _) x s)

/-- Every run of `Typedef.abs` on a word `x` returns `uint256(x)`: with `uintRep_every`,
`rep (abs x) = x` on every run. -/
theorem uintAbs_every (x : Word) (s : Evm.State) :
    EntryReturns std (UintAbs.body std) [] [.word x] s (uintValue x) s :=
  Returns.atEntry catalog absFrame rfl (uintAbs_returns (.refl _) x s)

end StdProofs
