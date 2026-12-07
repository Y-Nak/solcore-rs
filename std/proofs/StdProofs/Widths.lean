import StdProofs.Uint8
import StdProofs.Frame

/-! The width-checking constructors `uint8(w)`, `int8(w)`, `address(w)` and `bytes4(w)`: a
clean word gives the value, a dirty one reverts with the four bytes of the custom error. Each
shares its name with its type, and loads under `….function`. -/

open Solcore Solcore.Prove

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

/-- Evidence by impl `sig` at `types`, with the evidence of its assumptions. -/
def byImpl (sig : ProgramImplementationSignature) (types : List TypeSystem.Ty)
    (children : List TraitEvidence) : TraitEvidence :=
  .implementation (sig.head.applyParameters (sig.parameters.zip types)) (.declaration sig.id) children

/-- The evidence a body's dictionary holds, each by its goal. -/
def dictionary (entries : List TraitEvidence) : EvidenceEnvironment :=
  entries.map fun e => (e.goal, e)

set_option quotPrecheck false
local notation "eqWordEvidence" => byImpl Sol.Std.std.«impl#Eq<word>».signature [] []

solcore_prepare Sol.Std.opcodes.eq.definition as EqOp
solcore_prepare Sol.Std.opcodes.and.definition as AndOp
solcore_prepare Sol.Std.opcodes.signextend.definition as SignExtendOp
solcore_prepare Sol.Std.opcodes.shr.definition as ShrOp
solcore_prepare Sol.Std.std.eqWord.definition as EqWord
solcore_prepare Sol.Std.std.bandWord.definition as BandWord
solcore_prepare Sol.Std.std.«impl#Eq<word>».eq.definition as WordEq
solcore_prepare Sol.Std.std.«impl#BitAnd<word>».band.definition as WordBand
solcore_prepare Sol.Std.std.ne.definition as NeWord at [.word] with dictionary [eqWordEvidence]
solcore_prepare Sol.Std.std.revertWithError.definition as RevertWithError
solcore_prepare Sol.Std.std.require.definition as Require
solcore_prepare Sol.Std.unsigned.uint8.function.definition as U8Of
solcore_prepare Sol.Std.signed.int8.function.definition as I8Of
solcore_prepare Sol.Std.std.address.function.definition as AddressOf
solcore_prepare Sol.Std.std.bytes4.function.definition as Bytes4Of

/-- `Error(selector)`, with its types as a body builds them. -/
noncomputable abbrev errorValue (selector : Word) : Value :=
  .constructed ⟨⟨Sol.Std.std.Error.id, 0⟩, [], [.constructor (.builtin .word)],
    .constructor (.declaration Sol.Std.std.Error.id)⟩ [.word selector]

/-- The revert data of `revertWithError(Error(selector))`: the word's last four bytes. -/
def errorBytes (selector : Word) : Evm.Bytes := (Evm.wordBytes selector).drop 28

/-- Memory after `revertWithError` wrote the selector's word at 0. -/
def errorState (selector : Word) (s : Evm.State) : Evm.State :=
  { s with memory := Evm.writeWord s.memory 0 selector, memorySize := max s.memorySize 32 }

private theorem error_read (mem : Nat → Evm.Byte) (selector : Word) :
    Evm.readBytes (Evm.writeWord mem 0 selector) 28 4 = errorBytes selector := by
  apply List.ext_getElem
  · simp [errorBytes, Evm.readBytes]
  · intro i left _
    have inside : i < 4 := by simpa [Evm.readBytes] using left
    simp [errorBytes, Evm.readBytes, Evm.writeWord, Evm.writeBytes]
    rw [dif_pos (by omega)]

/-- What a checked constructor gives: the value for a clean word, else a revert with the
error's four bytes. -/
def guardedResult (clean : Bool) (v : Value) (selector : Word) : Except Stop Value :=
  if clean then .ok v else .error (.fault (.halted (.revert (errorBytes selector))))
def guardedState (clean : Bool) (selector : Word) (s : Evm.State) : Evm.State :=
  if clean then s else errorState selector s

/-- `DirtyHigherBitsForInteger()`, `DirtyHigherBitsForAddress()`, `DirtyPaddingForBytes4()`. -/
def dirtyInteger : Word := Word.ofNatModulo 0x6cc54a63
def dirtyAddress : Word := Word.ofNatModulo 0x7cc04fa7
def dirtyBytes4 : Word := Word.ofNatModulo 0xf8eff6b3

noncomputable abbrev i8Value (w : Word) : Value := wrapped Sol.Std.signed.int8.id w
noncomputable abbrev addressValue (w : Word) : Value := wrapped Sol.Std.std.address.id w
noncomputable abbrev bytes4Value (w : Word) : Value := wrapped Sol.Std.std.bytes4.id w

/-- The word is a `uint8`: no bit above the low eight. -/
abbrev U8Clean (w : Word) : Prop := w.bitAnd (Word.ofNatModulo 0xff) = w
/-- The word is an `int8`: the sign extension of its low byte. -/
abbrev I8Clean (w : Word) : Prop := Word.zero.signExtend w = w
/-- The word is an `address`: no bit above the low 160. -/
abbrev AddressClean (w : Word) : Prop := w.shiftRight (Word.ofNatModulo 160) = Word.zero
/-- The word is a `bytes4`: no bit above the low 32. -/
abbrev Bytes4Clean (w : Word) : Prop := w.shiftRight (Word.ofNatModulo 32) = Word.zero

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem eq_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p EqOp.instantiation [] [.word a, .word b]) h
      (.ok (.word (flagWord (decide (a = b))))) h.evm := by
  solcore_opcode EqOp at 0

@[solcore_law] theorem and_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p AndOp.instantiation [] [.word a, .word b]) h
      (.ok (.word (a.bitAnd b))) h.evm := by
  solcore_opcode AndOp at 0

@[solcore_law] theorem signextend_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p SignExtendOp.instantiation [] [.word a, .word b]) h
      (.ok (.word (a.signExtend b))) h.evm := by
  solcore_opcode SignExtendOp at 0

@[solcore_law] theorem shr_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p ShrOp.instantiation [] [.word a, .word b]) h
      (.ok (.word (b.shiftRight a))) h.evm := by
  solcore_opcode ShrOp at 0

@[solcore_law] theorem eqWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p EqWord.instantiation [] [.word a, .word b]) h
      (.ok (.bool (decide (a = b)))) h.evm := by
  solcore_run EqWord

@[solcore_law] theorem wordEq_law (a b : Word) (h : Heap) :
    CallOutcome (invokeBody p (WordEq.body p) [] [.word a, .word b]) h
      (.ok (.bool (decide (a = b)))) h.evm := by
  solcore_run WordEq

@[solcore_law] theorem bandWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p BandWord.instantiation [] [.word a, .word b]) h
      (.ok (.word (a.bitAnd b))) h.evm := by
  solcore_run BandWord

@[solcore_law] theorem wordBand_law (a b : Word) (h : Heap) :
    CallOutcome (invokeBody p (WordBand.body p) [] [.word a, .word b]) h
      (.ok (.word (a.bitAnd b))) h.evm := by
  solcore_run WordBand

@[solcore_law] theorem neWord_law (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p NeWord.instantiation NeWord.evidence [.word a, .word b]) h
      (.ok (.bool (decide (a ≠ b)))) h.evm := by
  solcore_run NeWord

@[solcore_law] theorem revert_28_4 (h : Heap) :
    CallOutcome (applyFunction p RevertOp.instantiation [] [.word (Word.ofNatModulo 28), .word (Word.ofNatModulo 4)]) h
      (.error (.fault (.halted (.revert (Evm.readBytes h.evm.memory 28 4)))))
      {h.evm with memorySize := max h.evm.memorySize 32} := by
  apply revert_op ext
  rfl

@[solcore_law] theorem revertWithError_law (selector : Word) (h : Heap) :
    CallOutcome (applyFunction p RevertWithError.instantiation [] [errorValue selector]) h
      (.error (.fault (.halted (.revert (errorBytes selector))))) (errorState selector h.evm) := by
  solcore_run RevertWithError [error_read, errorState, Nat.max_assoc]

@[solcore_law] theorem require_law (cond : Bool) (selector : Word) (h : Heap) :
    CallOutcome (applyFunction p Require.instantiation [] [.bool cond, errorValue selector]) h
      (guardedResult cond .unit selector) (guardedState cond selector h.evm) := by
  cases cond <;> solcore_run Require [guardedResult, guardedState]

@[solcore_law] theorem u8Of_law (w : Word) (h : Heap) :
    CallOutcome (applyFunction p U8Of.instantiation [] [.word w]) h
      (guardedResult (decide (U8Clean w)) (u8Value w) dirtyInteger)
      (guardedState (decide (U8Clean w)) dirtyInteger h.evm) := by
  by_cases clean : U8Clean w
  · solcore_run U8Of [guardedResult, guardedState, U8Clean, clean, dirtyInteger]
  · have fact : ¬ (w = w.bitAnd (Word.ofNatModulo 0xff)) := fun e => clean e.symm
    solcore_run U8Of [guardedResult, guardedState, U8Clean, clean, fact, dirtyInteger]

@[solcore_law] theorem i8Of_law (w : Word) (h : Heap) :
    CallOutcome (applyFunction p I8Of.instantiation [] [.word w]) h
      (guardedResult (decide (I8Clean w)) (i8Value w) dirtyInteger)
      (guardedState (decide (I8Clean w)) dirtyInteger h.evm) := by
  by_cases clean : I8Clean w
  · solcore_run I8Of [guardedResult, guardedState, I8Clean, clean, dirtyInteger]
  · have fact : ¬ (w = Word.zero.signExtend w) := fun e => clean e.symm
    solcore_run I8Of [guardedResult, guardedState, I8Clean, clean, fact, dirtyInteger]

@[solcore_law] theorem addressOf_law (w : Word) (h : Heap) :
    CallOutcome (applyFunction p AddressOf.instantiation [] [.word w]) h
      (guardedResult (decide (AddressClean w)) (addressValue w) dirtyAddress)
      (guardedState (decide (AddressClean w)) dirtyAddress h.evm) := by
  by_cases clean : AddressClean w <;>
    solcore_run AddressOf [guardedResult, guardedState, AddressClean, clean, dirtyAddress]

@[solcore_law] theorem bytes4Of_law (w : Word) (h : Heap) :
    CallOutcome (applyFunction p Bytes4Of.instantiation [] [.word w]) h
      (guardedResult (decide (Bytes4Clean w)) (bytes4Value w) dirtyBytes4)
      (guardedState (decide (Bytes4Clean w)) dirtyBytes4 h.evm) := by
  by_cases clean : Bytes4Clean w <;>
    solcore_run Bytes4Of [guardedResult, guardedState, Bytes4Clean, clean, dirtyBytes4]

theorem u8Of_returns (w : Word) (s : Evm.State) (clean : U8Clean w) :
    Returns p (U8Of.body p) [] [.word w] s (u8Value w) s := by
  solcore_result U8Of [guardedResult, guardedState, clean]

theorem u8Of_reverts (w : Word) (s : Evm.State) (dirty : ¬ U8Clean w) :
    Reverts p (U8Of.body p) [] [.word w] s (errorBytes dirtyInteger) := by
  solcore_result U8Of [guardedResult, guardedState, dirty]

theorem i8Of_returns (w : Word) (s : Evm.State) (clean : I8Clean w) :
    Returns p (I8Of.body p) [] [.word w] s (i8Value w) s := by
  solcore_result I8Of [guardedResult, guardedState, clean]

theorem i8Of_reverts (w : Word) (s : Evm.State) (dirty : ¬ I8Clean w) :
    Reverts p (I8Of.body p) [] [.word w] s (errorBytes dirtyInteger) := by
  solcore_result I8Of [guardedResult, guardedState, dirty]

theorem addressOf_returns (w : Word) (s : Evm.State) (clean : AddressClean w) :
    Returns p (AddressOf.body p) [] [.word w] s (addressValue w) s := by
  solcore_result AddressOf [guardedResult, guardedState, clean]

theorem addressOf_reverts (w : Word) (s : Evm.State) (dirty : ¬ AddressClean w) :
    Reverts p (AddressOf.body p) [] [.word w] s (errorBytes dirtyAddress) := by
  solcore_result AddressOf [guardedResult, guardedState, dirty]

theorem bytes4Of_returns (w : Word) (s : Evm.State) (clean : Bytes4Clean w) :
    Returns p (Bytes4Of.body p) [] [.word w] s (bytes4Value w) s := by
  solcore_result Bytes4Of [guardedResult, guardedState, clean]

theorem bytes4Of_reverts (w : Word) (s : Evm.State) (dirty : ¬ Bytes4Clean w) :
    Reverts p (Bytes4Of.body p) [] [.word w] s (errorBytes dirtyBytes4) := by
  solcore_result Bytes4Of [guardedResult, guardedState, dirty]
end

@[simp] theorem dirtyInteger_bytes : errorBytes dirtyInteger = [0x6c, 0xc5, 0x4a, 0x63] := by decide +kernel
@[simp] theorem dirtyAddress_bytes : errorBytes dirtyAddress = [0x7c, 0xc0, 0x4f, 0xa7] := by decide +kernel
@[simp] theorem dirtyBytes4_bytes : errorBytes dirtyBytes4 = [0xf8, 0xef, 0xf6, 0xb3] := by decide +kernel

open Determinism in
local instance : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program

/-- When no bit of `w` is above the low eight, every run of `uint8(w)` returns the value holding `w` and leaves the state. -/
theorem u8Of_every (w : Word) (s : Evm.State) (clean : U8Clean w) :
    EntryReturns std (U8Of.body std) [] [.word w] s (u8Value w) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame U8Of) rfl (u8Of_returns (.refl _) w s clean)

/-- Otherwise every run of `uint8(w)` reverts with the four bytes of `DirtyHigherBitsForInteger()`: `0x6cc54a63`. -/
theorem u8Of_dirty_every (w : Word) (s : Evm.State) (dirty : ¬ U8Clean w) :
    EntryRevertsExact std (U8Of.body std) [] [.word w] s [0x6c, 0xc5, 0x4a, 0x63] := by
  have run := Reverts.atEntryExact Sol.Std.faultCatalog (std_function_frame U8Of) rfl (u8Of_reverts (.refl _) w s dirty)
  rwa [dirtyInteger_bytes] at run

/-- When `w` is the sign extension of its low byte, every run of `int8(w)` returns the value holding `w` and leaves the state. -/
theorem i8Of_every (w : Word) (s : Evm.State) (clean : I8Clean w) :
    EntryReturns std (I8Of.body std) [] [.word w] s (i8Value w) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame I8Of) rfl (i8Of_returns (.refl _) w s clean)

/-- Otherwise every run of `int8(w)` reverts with the four bytes of `DirtyHigherBitsForInteger()`: `0x6cc54a63`. -/
theorem i8Of_dirty_every (w : Word) (s : Evm.State) (dirty : ¬ I8Clean w) :
    EntryRevertsExact std (I8Of.body std) [] [.word w] s [0x6c, 0xc5, 0x4a, 0x63] := by
  have run := Reverts.atEntryExact Sol.Std.faultCatalog (std_function_frame I8Of) rfl (i8Of_reverts (.refl _) w s dirty)
  rwa [dirtyInteger_bytes] at run

/-- When no bit of `w` is above the low 160, every run of `address(w)` returns the value holding `w` and leaves the state. -/
theorem addressOf_every (w : Word) (s : Evm.State) (clean : AddressClean w) :
    EntryReturns std (AddressOf.body std) [] [.word w] s (addressValue w) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame AddressOf) rfl (addressOf_returns (.refl _) w s clean)

/-- Otherwise every run of `address(w)` reverts with the four bytes of `DirtyHigherBitsForAddress()`: `0x7cc04fa7`. -/
theorem addressOf_dirty_every (w : Word) (s : Evm.State) (dirty : ¬ AddressClean w) :
    EntryRevertsExact std (AddressOf.body std) [] [.word w] s [0x7c, 0xc0, 0x4f, 0xa7] := by
  have run := Reverts.atEntryExact Sol.Std.faultCatalog (std_function_frame AddressOf) rfl (addressOf_reverts (.refl _) w s dirty)
  rwa [dirtyAddress_bytes] at run

/-- When no bit of `w` is above the low 32, every run of `bytes4(w)` returns the value holding `w` and leaves the state. -/
theorem bytes4Of_every (w : Word) (s : Evm.State) (clean : Bytes4Clean w) :
    EntryReturns std (Bytes4Of.body std) [] [.word w] s (bytes4Value w) s :=
  Returns.atEntry Sol.Std.faultCatalog (std_function_frame Bytes4Of) rfl (bytes4Of_returns (.refl _) w s clean)

/-- Otherwise every run of `bytes4(w)` reverts with the four bytes of `DirtyPaddingForBytes4()`: `0xf8eff6b3`. -/
theorem bytes4Of_dirty_every (w : Word) (s : Evm.State) (dirty : ¬ Bytes4Clean w) :
    EntryRevertsExact std (Bytes4Of.body std) [] [.word w] s [0xf8, 0xef, 0xf6, 0xb3] := by
  have run := Reverts.atEntryExact Sol.Std.faultCatalog (std_function_frame Bytes4Of) rfl (bytes4Of_reverts (.refl _) w s dirty)
  rwa [dirtyBytes4_bytes] at run

end StdProofs
