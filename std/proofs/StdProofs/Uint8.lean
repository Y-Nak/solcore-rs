import StdProofs.Uint256

/-! `std.unsigned`'s `uint8`: its field read and its checked `+`. -/

open Solcore Solcore.Prove Solcore.Prove.StdLaws

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

solcore_prepare Sol.Std.unsigned.«impl#Typedef<uint8,word>».rep.definition as U8Rep
solcore_prepare Sol.Std.unsigned.«impl#Add<uint8>».add.definition as U8Add

/-- A `uint8` holding the word `w`. The public constructor `uint8(w)` checks the width; the
private one, used here, does not. -/
noncomputable abbrev u8Value (w : Word) : Value :=
  .constructed ⟨⟨Sol.Std.unsigned.uint8.id, 0⟩, [], [.word], TypeSystem.Ty.nominal Sol.Std.unsigned.uint8.id []⟩ [.word w]

def u8Max : Word := Word.ofNatModulo 0xff

/-- The sum is at most 255 and did not wrap. -/
abbrev U8Fits (a b : Word) : Prop := AddFits a b ∧ a.add b ≤ u8Max

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem u8Rep_law (x : Word) (h : Heap) :
    CallOutcome (invokeBody p (U8Rep.body p) [] [u8Value x]) h (.ok (.word x)) h.evm := by
  solcore_run U8Rep

@[solcore_law] theorem u8Add_law (a b : Word) (h : Heap) :
    CallOutcome (invokeBody p (U8Add.body p) [] [u8Value a, u8Value b]) h
      (checkedResult (decide (U8Fits a b)) (u8Value (a.add b))) (checkedState (decide (U8Fits a b)) h.evm) := by
  by_cases ok : U8Fits a b
  · have parts : AddFits a b ∧ a.add b ≤ Word.ofNatModulo 0xff := ok
    solcore_run U8Add [checkedResult, checkedState, ok, parts, u8Max]
  · have parts : ¬ (a ≤ a.add b ∧ a.add b ≤ Word.ofNatModulo 0xff) := ok
    solcore_run U8Add [checkedResult, checkedState, ok, parts, u8Max]

theorem u8Add_returns (a b : Word) (s : Evm.State) (ok : U8Fits a b) :
    Returns p (U8Add.body p) [] [u8Value a, u8Value b] s (u8Value (a.add b)) s := by
  solcore_result U8Add [checkedResult, checkedState, ok]

theorem u8Add_reverts (a b : Word) (s : Evm.State) (over : ¬ U8Fits a b) :
    Reverts p (U8Add.body p) [] [u8Value a, u8Value b] s (panicBytes arithmeticCode) := by
  solcore_result U8Add [checkedResult, checkedState, over]
end

open Determinism in
local instance : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program

private theorem addFrame : FrameAdmitted std (U8Add.body std).context (U8Add.body std).source :=
  std_method_frame Sol.Std.unsigned.«impl#Add<uint8>».signature Sol.Std.unsigned.«impl#Add<uint8>».add.signature
    Sol.Std.std.Add.signature Sol.Std.unsigned.«impl#Add<uint8>».add.definition 0

/-- When `a + b ≤ 255`, every run of `uint8`'s `+` returns the sum and leaves the state. -/
theorem u8Add_every (a b : Word) (s : Evm.State) (ok : U8Fits a b) :
    EntryReturns std (U8Add.body std) [] [u8Value a, u8Value b] s (u8Value (a.add b)) s :=
  Returns.atEntry Sol.Std.faultCatalog addFrame rfl (u8Add_returns (.refl _) a b s ok)

/-- Otherwise every run of `uint8`'s `+` reverts with `Panic(0x11)`. -/
theorem u8Add_overflow_every (a b : Word) (s : Evm.State) (over : ¬ U8Fits a b) :
    EntryRevertsExact std (U8Add.body std) [] [u8Value a, u8Value b] s (panicBytes arithmeticCode) :=
  Reverts.atEntryExact Sol.Std.faultCatalog addFrame rfl (u8Add_reverts (.refl _) a b s over)

end StdProofs
