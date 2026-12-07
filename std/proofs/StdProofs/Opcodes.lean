import Sol.Std
import Solcore.Prove.Tactic

/-! Call laws of the assembly wrappers in `std.opcodes` that the proved functions use. -/

open Solcore Solcore.Prove

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

solcore_prepare Sol.Std.opcodes.add.definition as Add
solcore_prepare Sol.Std.opcodes.sub.definition as Sub
solcore_prepare Sol.Std.opcodes.gt.definition as Gt
solcore_prepare Sol.Std.opcodes.or.definition as Or
solcore_prepare Sol.Std.opcodes.not.definition as Not
solcore_prepare Sol.Std.opcodes.shl.definition as Shl
solcore_prepare Sol.Std.opcodes.mstore.definition as Mstore
solcore_prepare Sol.Std.opcodes.revert_.definition as RevertOp

/-- The word an EVM comparison gives. -/
def flagWord (b : Bool) : Word := if b then Word.ofNatModulo 1 else Word.zero

@[solcore_eval] theorem toBool_flag (b : Bool) : decide (flagWord b ≠ Word.zero) = b := by
  cases b <;> decide

@[solcore_eval] theorem flag_eq_zero (b : Bool) : decide (flagWord b = Word.zero) = !b := by
  cases b <;> decide

@[solcore_eval] theorem or_flags (a b : Bool) :
    (flagWord a).bitOr (flagWord b) = flagWord (a || b) := by cases a <;> cases b <;> rfl

variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem add_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Add.instantiation [] [.word a, .word b]) h (.ok (.word (a.add b))) h.evm := by
  solcore_opcode Add at 0 [Evm.add]

@[solcore_law] theorem sub_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Sub.instantiation [] [.word a, .word b]) h (.ok (.word (a.sub b))) h.evm := by
  solcore_opcode Sub at 0

@[solcore_law] theorem gt_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Gt.instantiation [] [.word a, .word b]) h
      (.ok (.word (flagWord (decide (a > b))))) h.evm := by
  solcore_opcode Gt at 0

@[solcore_law] theorem or_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Or.instantiation [] [.word a, .word b]) h (.ok (.word (a.bitOr b))) h.evm := by
  solcore_opcode Or at 0

@[solcore_law] theorem not_op (a : Word) (h : Heap) :
    CallOutcome (applyFunction p Not.instantiation [] [.word a]) h (.ok (.word a.bitNot)) h.evm := by
  solcore_opcode Not at 0

@[solcore_law] theorem shl_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Shl.instantiation [] [.word a, .word b]) h
      (.ok (.word (b.shiftLeft a))) h.evm := by
  solcore_opcode Shl at 0

theorem mstore_op (o x : Word) (h : Heap) final (step : Evm.mstore o x h.evm = .next none final) :
    CallOutcome (applyFunction p Mstore.instantiation [] [.word o, .word x]) h (.ok .unit) final := by
  solcore_opcode Mstore at 0 [step]

theorem revert_op (o n : Word) (h : Heap) bytes final (step : Evm.revert o n h.evm = .halt (.revert bytes) final) :
    CallOutcome (applyFunction p RevertOp.instantiation [] [.word o, .word n]) h
      (.error (.fault (.halted (.revert bytes)))) final := by
  solcore_opcode RevertOp at 0 [step]

end StdProofs
