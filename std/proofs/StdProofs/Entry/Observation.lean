import StdProofs.EntryDispatch
import Solcore.Prove.Tactic.Every

/-! A certified runtime's frame and its every-run revert (moved from solcore-lean's
`Project/Entry/Observation.lean`; unchanged against the head std). -/

namespace Solcore.Prove.StdLaws.Entry
open SourceSemantics Dynamic Eval Determinism
local instance entryObservationAdmission : FormAdmission := .withFaults

variable {base contract} (cert : Certificate base contract) {p : Program}
    (ext : base.Extends p) (catalog : FaultCatalog p)
include ext catalog

theorem Certificate.frame : FrameAdmitted p (cert.body p).context (cert.body p).source :=
  function_frame catalog.bodies (functionInstance?_sound (cert.instance_eq p ext))

/-- Agreement at the certified, zero-argument runtime, starting with empty source cells. -/
theorem Certificate.revertsExact {s t : Evm.State} {bytes : Evm.Bytes}
    (run : Halts (invokeBody p (cert.body p) [] []) s (.halted (.revert bytes)) t) :
    EntryRevertsExact p (cert.body p) [] [] s bytes :=
  TerminalWitness.atEntry catalog (cert.frame ext catalog) rfl
    ⟨_, _, EvalM.faults_iff_outcome.mpr (run []), rfl⟩

/-- A common revert of the fallback and every certified arm covers all calldata. -/
theorem Certificate.allRevert {s t : Evm.State} {bytes : Evm.Bytes}
    (fits : s.call.calldata.length < Core.wordModulus)
    (fallback : Halts (cert.fallback.call p) (enter s) (.halted (.revert bytes)) t)
    (method : ∀ row ∈ cert.rows, Halts (row.call p) (enter s) (.halted (.revert bytes)) t) :
    EntryRevertsExact p (cert.body p) [] [] s bytes := by
  apply cert.revertsExact ext catalog
  apply cert.routed ext s fits
  cases found : route cert.rows s with
  | none => exact fallback
  | some row =>
    apply method row
    unfold route at found
    split at found
    · exact List.mem_of_find?_eq_some found
    · contradiction

end Solcore.Prove.StdLaws.Entry
