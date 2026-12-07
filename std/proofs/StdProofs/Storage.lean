import StdProofs.Widths

/-! A word in storage: `CanStore<storage<word>, word>`'s `store` and `load`. `store` has an
assumption of its own, `storage<word>: CanWrite<word>`, which its caller proves and its body
uses to call `CanWrite.write`. -/

open Solcore Solcore.Prove

namespace StdProofs
open Tactic Frontend SourceInference SourceSemantics Dynamic Eval
open Core (Word)

set_option quotPrecheck false
local notation "SWord" => TypeSystem.Ty.nominal Sol.Std.std.storage.id [.word]
local notation "canWrite" =>
  (⟨.declaration Sol.Std.std.CanWrite.id, SWord, [.word]⟩ : ProgramPredicate)
local notation "writeEvidence" => TraitEvidence.implementation canWrite
  (.declaration Sol.Std.std.«impl#CanWrite<storage(word),word>».id) []

solcore_prepare Sol.Std.opcodes.sload.definition as SloadOp
solcore_prepare Sol.Std.opcodes.sstore.definition as SstoreOp
solcore_prepare Sol.Std.std.«impl#StorageType<word>».load.definition as Read
solcore_prepare Sol.Std.std.«impl#StorageType<word>».store.definition as Write
solcore_prepare Sol.Std.std.«impl#Typedef<storage($0),word>».rep.definition as Slot at [.word]
solcore_prepare Sol.Std.std.«impl#CanWrite<storage(word),word>».write.definition as WriteWord
solcore_prepare Sol.Std.std.«impl#CanStore<storage(word),word>».store.definition as StoreWord
  with [(canWrite, writeEvidence)]
solcore_prepare Sol.Std.std.«impl#CanStore<storage(word),word>».load.definition as LoadWord

/-- The reference to storage slot `k`, holding a word. -/
noncomputable abbrev slotRef (k : Word) : Value :=
  .constructed ⟨⟨Sol.Std.std.storage.id, 0⟩, [(⟨Sol.Std.std.storage.id, 0⟩, .constructor (.builtin .word))],
    [.constructor (.builtin .word)], TypeSystem.Ty.nominal Sol.Std.std.storage.id [.constructor (.builtin .word)]⟩
    [.word k]

section
variable {p : SourceSemantics.Program} (ext : Sol.Std.program.Extends p)
include ext

@[solcore_law] theorem sload_op (k : Word) (h : Heap) :
    CallOutcome (applyFunction p SloadOp.instantiation [] [.word k]) h (.ok (.word (h.evm.storage k))) h.evm := by
  solcore_opcode SloadOp at 0 [Evm.sload]

@[solcore_law] theorem sstore_op (k v : Word) (h : Heap) :
    CallOutcome (applyFunction p SstoreOp.instantiation [] [.word k, .word v]) h (.ok .unit)
      (Evm.sstore k v h.evm) := by
  solcore_opcode SstoreOp at 0

@[solcore_law] theorem read_law (k : Word) (h : Heap) :
    CallOutcome (invokeBody p (Read.body p) [] [.word k]) h (.ok (.word (h.evm.storage k))) h.evm := by
  solcore_run Read

@[solcore_law] theorem write_law (k v : Word) (h : Heap) :
    CallOutcome (invokeBody p (Write.body p) [] [.word k, .word v]) h (.ok .unit) (Evm.sstore k v h.evm) := by
  solcore_run Write

@[solcore_law] theorem slot_law (k : Word) (h : Heap) :
    CallOutcome (invokeBody p (Slot.body p) [] [slotRef k]) h (.ok (.word k)) h.evm := by
  solcore_run Slot

@[solcore_law] theorem writeWord_law (k v : Word) (h : Heap) :
    CallOutcome (invokeBody p (WriteWord.body p) [] [slotRef k, .word v]) h (.ok .unit) (Evm.sstore k v h.evm) := by
  solcore_run WriteWord

@[solcore_law] theorem storeWord_law (k v : Word) (h : Heap) :
    CallOutcome (invokeBody p (StoreWord.body p) StoreWord.evidence [slotRef k, .word v]) h (.ok .unit)
      (Evm.sstore k v h.evm) := by
  solcore_run StoreWord

@[solcore_law] theorem loadWord_law (k : Word) (h : Heap) :
    CallOutcome (invokeBody p (LoadWord.body p) [] [slotRef k]) h (.ok (.word (h.evm.storage k))) h.evm := by
  solcore_run LoadWord

theorem storeWord_returns (k v : Word) (s : Evm.State) :
    Returns p (StoreWord.body p) StoreWord.evidence [slotRef k, .word v] s .unit (Evm.sstore k v s) := by
  solcore_result StoreWord

theorem loadWord_returns (k : Word) (s : Evm.State) :
    Returns p (LoadWord.body p) [] [slotRef k] s (.word (s.storage k)) s := by
  solcore_result LoadWord
end

/-- After `sstore k v`, slot `k` holds `v`. -/
theorem sstore_slot (k v : Word) (s : Evm.State) : (Evm.sstore k v s).storage k = v :=
  Evm.sload_sstore_same k v s

/-- After `sstore k v`, every other slot holds what it held. -/
theorem sstore_other (k j v : Word) (s : Evm.State) (other : j ≠ k) :
    (Evm.sstore k v s).storage j = s.storage j :=
  Evm.sload_sstore_other k j v s other

open Determinism in
local instance : FormAdmission := .withFaults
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
theorem storeWord_every (k v : Word) (s : Evm.State) :
    EntryReturns std (StoreWord.body std) StoreWord.evidence [slotRef k, .word v] s .unit (Evm.sstore k v s) :=
  Returns.atEntry Sol.Std.faultCatalog storeFrame rfl (storeWord_returns (.refl _) k v s)

/-- Every run of `CanStore.load(storage(k))` at `storage<word>` returns slot `k` and leaves
the state as it was. -/
theorem loadWord_every (k : Word) (s : Evm.State) :
    EntryReturns std (LoadWord.body std) [] [slotRef k] s (.word (s.storage k)) s :=
  Returns.atEntry Sol.Std.faultCatalog loadFrame rfl (loadWord_returns (.refl _) k s)

/-- After a store of `v` at slot `k`, every run of `load` at slot `k` returns `v`. -/
theorem load_after_store_every (k v : Word) (s : Evm.State) :
    EntryReturns std (LoadWord.body std) [] [slotRef k] (Evm.sstore k v s) (.word v) (Evm.sstore k v s) := by
  have run := loadWord_every k (Evm.sstore k v s)
  rwa [sstore_slot] at run

end StdProofs
