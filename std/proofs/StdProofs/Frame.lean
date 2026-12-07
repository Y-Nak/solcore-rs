import Sol.Std
import Solcore.Prove.Tactic

/-! The frame of a loaded std body, needed to lift a law to every run at an entry. -/

open Solcore Solcore.Prove

namespace StdProofs
open SourceSemantics Determinism

/-- An entry of std's own part of a list is in the whole program's list. -/
theorem own_mem {α : Type} {base own : List α} {x : α} (n : Nat) (h : own[n]? = some x) :
    x ∈ base ++ own :=
  List.mem_append_right _ (List.mem_of_getElem? h)

/-- `std_method_frame I M T D k`: the frame of the prepared body of method `M`, the `k`-th
method of impl `I` of trait `T` with definition `D`, at no type arguments. -/
macro "std_method_frame " impl:ident method:ident trait:ident defn:ident k:num : term =>
  `(Solcore.Prove.Determinism.method_frame (impl := $impl) (method := $method) (trait := $trait) (σ := [])
      Sol.Std.faultCatalog.bodies
      (.intro (StdProofs.own_mem (solcore_position% $impl) rfl) (List.mem_of_getElem? (i := $k) rfl)
        (StdProofs.own_mem (solcore_position% $trait) rfl) rfl (StdProofs.own_mem (solcore_position% $defn) rfl)
        rfl rfl (by decide) (fun _ _ h => nomatch h) rfl rfl rfl))

/-- `std_function_frame A`: the frame of the prepared body of function `A`. -/
macro "std_function_frame " label:ident : term =>
  `(Solcore.Prove.Determinism.function_frame Sol.Std.faultCatalog.bodies
      (Solcore.Prove.Eval.functionInstance?_sound ($(Lean.mkIdentFrom label (label.getId ++ `instance_eq)) _ (.refl _))))

end StdProofs
