import StdProofs.Values

/-! A word in storage: `StorageType<word>`, the slot of a `storage<word>` reference, and the
writes through the write capability. `CanStore<storage<word>, word>.store` and `Assign.assign`
call `CanWrite.write`, so they run with the caller's evidence of `storage<word>: CanWrite<word>`. -/

namespace Solcore.Prove.StdLaws
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

open Sol.Std.std
set_option quotPrecheck false
local notation "SWord" => TypeSystem.Ty.nominal storage.id [.word]
local notation "canWrite" => (⟨.declaration CanWrite.id, SWord, [.word]⟩ : ProgramPredicate)
local notation "canAssign" => (⟨.declaration Assign.id, SWord, [.word]⟩ : ProgramPredicate)
local notation "writeEvidence" => TraitEvidence.implementation canWrite
  (.declaration «impl#CanWrite<storage(word),word>».id) []
local notation "assignEv" => TraitEvidence.implementation canAssign
  (.declaration «impl#Assign<$0,$1>».id) [writeEvidence]

solcore_prepare Sol.Std.std.«impl#StorageType<word>».load.definition as Read
solcore_prepare Sol.Std.std.«impl#StorageType<word>».store.definition as Write
solcore_prepare Sol.Std.std.«impl#Typedef<storage($0),word>».rep.definition as Slot at [.word]
solcore_prepare Sol.Std.std.«impl#CanWrite<storage(word),word>».write.definition as WriteWord
solcore_prepare Sol.Std.std.«impl#CanStore<storage(word),word>».store.definition as StoreWord
  with [(canWrite, writeEvidence)]
solcore_prepare Sol.Std.std.«impl#Assign<$0,$1>».assign.definition as AssignWord
  at [SWord, .word] with [(canWrite, writeEvidence)]
solcore_prepare Sol.Std.std.assignRef.definition as AssignRef
  at [SWord, .word] with [(canAssign, assignEv)]

local notation "stored" => storageRef Sol.Std.std.storage.id (TypeSystem.Ty.constructor (.builtin .word))

variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem read_law (k : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (Read.body p) [] [.word k]) h (.ok (.word (h.evm.storage k))) h.evm := by
  solcore_run Read

@[solcore_law] theorem write_law (k v : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (Write.body p) [] [.word k, .word v]) h (.ok .unit) (Evm.sstore k v h.evm) := by
  solcore_run Write

theorem read_returns (k : Core.Word) (s : Evm.State) :
    Returns p (Read.body p) [] [.word k] s (.word (s.storage k)) s := by
  solcore_result Read

theorem write_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (Write.body p) [] [.word k, .word v] s .unit (Evm.sstore k v s) := by
  solcore_result Write

@[solcore_law] theorem slot_law (k : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (Slot.body p) [] [stored k]) h (.ok (.word k)) h.evm := by
  solcore_run Slot [storageRef]

theorem slot_returns (k : Core.Word) (s : Evm.State) :
    Returns p (Slot.body p) [] [stored k] s (.word k) s := by
  solcore_result Slot

/-- `CanWrite<storage<word>, word>.write(storage(k), v)` writes `v` to slot `k`. -/
@[solcore_law] theorem writeWord_law (k v : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (WriteWord.body p) [] [stored k, .word v]) h (.ok .unit) (Evm.sstore k v h.evm) := by
  solcore_run WriteWord

theorem writeWord_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (WriteWord.body p) [] [stored k, .word v] s .unit (Evm.sstore k v s) := by
  solcore_result WriteWord

/-- `CanStore<storage<word>, word>.store(storage(k), v)`, with the caller's evidence of
`storage<word>: CanWrite<word>`, writes `v` to slot `k`. -/
@[solcore_law] theorem storeWord_law (k v : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (StoreWord.body p) StoreWord.evidence [stored k, .word v]) h (.ok .unit)
      (Evm.sstore k v h.evm) := by
  solcore_run StoreWord

theorem storeWord_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (StoreWord.body p) StoreWord.evidence [stored k, .word v] s .unit (Evm.sstore k v s) := by
  solcore_result StoreWord

/-- `Assign.assign(storage(k), v)` at `storage<word>`, through `CanWrite`, writes `v` to slot `k`. -/
@[solcore_law] theorem assign_law (k v : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (AssignWord.body p) AssignWord.evidence [stored k, .word v]) h
      (.ok .unit) (Evm.sstore k v h.evm) := by
  solcore_run AssignWord

theorem assign_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (AssignWord.body p) AssignWord.evidence [stored k, .word v] s
      .unit (Evm.sstore k v s) := by
  solcore_result AssignWord

theorem assignRef_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (AssignRef.body p) AssignRef.evidence [stored k, .word v] s
      .unit (Evm.sstore k v s) := by
  solcore_run AssignRef

end Solcore.Prove.StdLaws
