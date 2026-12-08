import StdProofs.Values
import StdProofs.Frame

/-! A word in storage: `StorageType<word>`, the slot of a `storage<word>` reference, and the
writes through the write capability. `CanStore<storage<word>, word>.store` and `Assign.assign`
call `CanWrite.write`, so they run with the caller's evidence of `storage<word>: CanWrite<word>`;
`CanStore.load` needs no evidence. -/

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
solcore_prepare Sol.Std.std.«impl#CanStore<storage(word),word>».load.definition as LoadWord
solcore_prepare Sol.Std.std.«impl#Assign<$0,$1>».assign.definition as AssignWord
  at [SWord, .word] with [(canWrite, writeEvidence)]
solcore_prepare Sol.Std.std.assignRef.definition as AssignRef
  at [SWord, .word] with [(canAssign, assignEv)]

local notation "stored" => storageRef Sol.Std.std.storage.id (TypeSystem.Ty.constructor (.builtin .word))

section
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

/-- `CanStore<storage<word>, word>.load(storage(k))` returns slot `k`'s word. -/
@[solcore_law] theorem loadWord_law (k : Core.Word) (h : Heap) :
    CallOutcome (invokeBody p (LoadWord.body p) [] [stored k]) h (.ok (.word (h.evm.storage k))) h.evm := by
  solcore_run LoadWord

theorem loadWord_returns (k : Core.Word) (s : Evm.State) :
    Returns p (LoadWord.body p) [] [stored k] s (.word (s.storage k)) s := by
  solcore_result LoadWord

theorem assign_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (AssignWord.body p) AssignWord.evidence [stored k, .word v] s
      .unit (Evm.sstore k v s) := by
  solcore_result AssignWord

theorem assignRef_returns (k v : Core.Word) (s : Evm.State) :
    Returns p (AssignRef.body p) AssignRef.evidence [stored k, .word v] s
      .unit (Evm.sstore k v s) := by
  solcore_run AssignRef
end

/-- After `sstore k v`, slot `k` holds `v`. -/
theorem sstore_slot (k v : Core.Word) (s : Evm.State) : (Evm.sstore k v s).storage k = v :=
  Evm.sload_sstore_same k v s

/-- After `sstore k v`, every other slot holds what it held. -/
theorem sstore_other (k j v : Core.Word) (s : Evm.State) (other : j ≠ k) :
    (Evm.sstore k v s).storage j = s.storage j :=
  Evm.sload_sstore_other k j v s other

section
open Determinism in
local instance wordStorageAdmission : FormAdmission := .withFaults
open Determinism
local notation "std" => Sol.Std.program

private theorem storeFrame : FrameAdmitted std (StoreWord.body std).context (StoreWord.body std).source :=
  std_method_frame Sol.Std.std.«impl#CanStore<storage(word),word>».signature
    Sol.Std.std.«impl#CanStore<storage(word),word>».store.signature Sol.Std.std.CanStore.signature
    Sol.Std.std.«impl#CanStore<storage(word),word>».store.definition 0

private theorem loadFrame : FrameAdmitted std (LoadWord.body std).context (LoadWord.body std).source :=
  std_method_frame Sol.Std.std.«impl#CanStore<storage(word),word>».signature
    Sol.Std.std.«impl#CanStore<storage(word),word>».load.signature Sol.Std.std.CanStore.signature
    Sol.Std.std.«impl#CanStore<storage(word),word>».load.definition 1

/-- Every run of `CanStore.store(storage(k), v)` at `storage<word>`, with its caller's evidence
of `storage<word>: CanWrite<word>`, returns and leaves the state with slot `k` set to `v`
(`sstore_slot`) and every other slot as it was (`sstore_other`). -/
theorem storeWord_every (k v : Core.Word) (s : Evm.State) :
    EntryReturns std (StoreWord.body std) StoreWord.evidence [stored k, .word v] s .unit (Evm.sstore k v s) :=
  Returns.atEntry Sol.Std.faultCatalog storeFrame rfl (storeWord_returns (.refl _) k v s)

/-- Every run of `CanStore.load(storage(k))` at `storage<word>` returns slot `k` and leaves
the state as it was. -/
theorem loadWord_every (k : Core.Word) (s : Evm.State) :
    EntryReturns std (LoadWord.body std) [] [stored k] s (.word (s.storage k)) s :=
  Returns.atEntry Sol.Std.faultCatalog loadFrame rfl (loadWord_returns (.refl _) k s)

/-- After a store of `v` at slot `k`, every run of `load` at slot `k` returns `v`. -/
theorem load_after_store_every (k v : Core.Word) (s : Evm.State) :
    EntryReturns std (LoadWord.body std) [] [stored k] (Evm.sstore k v s) (.word v) (Evm.sstore k v s) := by
  have run := loadWord_every k (Evm.sstore k v s)
  rwa [sstore_slot] at run
end

end Solcore.Prove.StdLaws
