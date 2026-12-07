import StdProofs.Opcodes

/-! Comparison laws. So far the part over the assembly wrappers: the flag an EVM comparison
gives and the wrapper laws in that form (`eq_op` to `sub_op`), as solcore-lean's
`Std/Laws/Comparison.lean` states them. The arithmetic family adds the rest (`ge`, `le`, the
`Eq` and `Ord` impls), which needs `Scalar` and `Pure`. -/

namespace Solcore.Prove.StdLaws
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

def flagWord (b : Bool) : Word := if b then Word.ofNatModulo 1 else Word.zero

@[solcore_eval] theorem toBool_flag (b : Bool) : decide (flagWord b ≠ Word.zero) = b := by
  cases b <;> decide

@[solcore_eval] theorem flag_eq_zero (b : Bool) : decide (flagWord b = Word.zero) = !b := by
  cases b <;> decide

@[solcore_eval] theorem or_flags (a b : Bool) :
    (flagWord a).bitOr (flagWord b) = flagWord (a || b) := by cases a <;> cases b <;> rfl

variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)

include ext

@[solcore_law] theorem eq_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Eq.instantiation [] [.word a, .word b]) h
      (.ok (.word (flagWord (decide (a = b))))) h.evm := by
  have run := OpcodeLaw.eq ext a b h
  change CallOutcome (applyFunction p Eq.instantiation [] [.word a, .word b]) h
    (.ok (.word (flagWord (a == b)))) h.evm at run
  simpa only [Bool.beq_eq_decide_eq] using run

@[solcore_law] theorem gt_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Gt.instantiation [] [.word a, .word b]) h
      (.ok (.word (flagWord (decide (a > b))))) h.evm := OpcodeLaw.gt ext a b h

@[solcore_law] theorem or_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Or.instantiation [] [.word a, .word b]) h
      (.ok (.word (a.bitOr b))) h.evm := OpcodeLaw.bitOr ext a b h

@[solcore_law] theorem not_op (a : Word) (h : Heap) :
    CallOutcome (applyFunction p Not.instantiation [] [.word a]) h
      (.ok (.word a.bitNot)) h.evm := OpcodeLaw.bitNot ext a h

@[solcore_law] theorem shl_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Shl.instantiation [] [.word a, .word b]) h
      (.ok (.word (b.shiftLeft a))) h.evm := OpcodeLaw.shl ext a b h

@[solcore_law] theorem sub_op (a b : Word) (h : Heap) :
    CallOutcome (applyFunction p Sub.instantiation [] [.word a, .word b]) h
      (.ok (.word (a.sub b))) h.evm := OpcodeLaw.sub ext a b h

end Solcore.Prove.StdLaws
