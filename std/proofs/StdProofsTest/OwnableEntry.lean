import StdProofsTest.Ownable

/-! Ownable's two methods lifted to the runtime entry with `solcore_entry`, and the same
statements closed by `solcore_dispatch` (moved from solcore-lean's
`Project/Test/OwnableEntry.lean`). At this std `address(w)` checks its word: the owner slot and
the caller must hold clean addresses. -/

namespace Solcore.Prove.StdProofsTest.Ownable
open StdLaws SourceSemantics Dynamic Eval StdProofsTest.SecondContract
open Core (Word)

solcore_prepare Sol.Ownable.main.Ownable.contract["changeOwner"] as ChangeOwner
solcore_prepare Sol.Ownable.main.caller.definition as Caller

section
variable {p : Program} (ext : Sol.Ownable.program.Extends p)
include ext

/-- The contract's `caller()` returns `address(res)`, which reverts on a dirty word. -/
private theorem caller_law (h : Heap) : CallOutcome (applyFunction p Caller.instantiation [] []) h
    (guardedResult (decide (AddressClean (Evm.caller h.evm))) (addressValue (Evm.caller h.evm)) dirtyAddress)
    (guardedState (decide (AddressClean (Evm.caller h.evm))) dirtyAddress h.evm) := by
  by_cases clean : AddressClean (Evm.caller h.evm) <;>
    solcore_opcode Caller at 0 [wrapped, guardedResult, guardedState, AddressClean, clean]

theorem changeOwner_framed (next : Word) (h : Heap) (cleanCaller : AddressClean (Evm.caller h.evm))
    (owner : Evm.caller h.evm = h.evm.storage ownerSlot) :
    CallOutcome (applyFunction p ChangeOwner.instantiation [] [addressValue next]) h (.ok .unit)
      (Evm.sstore ownerSlot next h.evm) := by
  have caller := caller_law ext
  have clean : AddressClean (h.evm.storage ownerSlot) := owner ▸ cleanCaller
  solcore_run ChangeOwner [guardedResult, guardedState, AddressClean, cleanCaller, clean, owner]

theorem changeOwner_returns (next : Word) (s : Evm.State) (cleanCaller : AddressClean (Evm.caller s))
    (owner : Evm.caller s = s.storage ownerSlot) :
    Returns p (ChangeOwner.body p) [] [addressValue next] s .unit (Evm.sstore ownerSlot next s) := by
  apply returns_of_outcome
  rintro ⟨cells,_⟩ rfl
  rw [← applyFunction_of_instance (ChangeOwner.instance_eq p ext)]
  exact ⟨_,changeOwner_framed ext next _ cleanCaller owner,rfl⟩

end

solcore_entry_frame getOwner_returns using getOwner_framed
solcore_entry_frame changeOwner_returns using changeOwner_framed

solcore_entry Token["getOwner"] using getOwner_returns as getOwner_entry
solcore_entry Token["changeOwner"] using changeOwner_returns as changeOwner_entry

local notation "AtRuntime" => EntryOutputs Sol.Ownable.program (Token.Runtime.body Sol.Ownable.program) [] []

example (s : Evm.State) (clean : AddressClean (s.storage ownerSlot))
    (wire : s.call.calldata = callBytes Token.Methods.getOwner.word [])
    (zero : Evm.callvalue s = Word.zero) :
    AtRuntime s (Evm.wordBytes (s.storage ownerSlot)) (wordEncoded (entryMemory s) (s.storage ownerSlot)) :=
  getOwner_entry s clean wire zero

example (next : Word) (s : Evm.State) (cleanCaller : AddressClean (Evm.caller s))
    (owner : Evm.caller s = s.storage ownerSlot)
    (wire : s.call.calldata = callBytes Token.Methods.changeOwner.word [next])
    (zero : Evm.callvalue s = Word.zero) (clean : cleanAddress next) :
    AtRuntime s [] (unitEncoded (Evm.sstore ownerSlot next (entryMemory s))) :=
  changeOwner_entry next s cleanCaller owner wire zero clean

-- `solcore_dispatch` closes the same statements from the method theorems.
example (s : Evm.State) (clean : AddressClean (s.storage ownerSlot))
    (wire : s.call.calldata = callBytes Token.Methods.getOwner.word [])
    (zero : Evm.callvalue s = Word.zero) :
    AtRuntime s (Evm.wordBytes (s.storage ownerSlot)) (wordEncoded (entryMemory s) (s.storage ownerSlot)) := by
  solcore_dispatch Token["getOwner"] using getOwner_returns

/-- An unused `AddressClean` premise over another word, after the one the goal needs:
`solcore_dispatch` matches each premise up to reducible unfolding first. A plain `assumption`
tries `_clean` against `AddressClean (Evm.caller s)` and reaches the recursion limit. -/
example (next : Word) (s : Evm.State) (cleanCaller : AddressClean (Evm.caller s))
    (_clean : AddressClean (s.storage ownerSlot))
    (owner : Evm.caller s = s.storage ownerSlot)
    (wire : s.call.calldata = callBytes Token.Methods.changeOwner.word [next])
    (zero : Evm.callvalue s = Word.zero) (arg : cleanAddress next) :
    AtRuntime s [] (unitEncoded (Evm.sstore ownerSlot next (entryMemory s))) := by
  solcore_dispatch Token["changeOwner"] using changeOwner_returns

end Solcore.Prove.StdProofsTest.Ownable
