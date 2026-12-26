import Support

namespace Selector

open Zyme

def place (x : Nat) : List Nat → List Nat
  | [] => [x]
  | y::ys => if x ≤ y then x::y::ys else y::place x ys

def mid (xs : List Nat) := (xs.foldr place [])[xs.length / 2]?.getD 0

def summary (xs : List Nat) :=
  let m := mid xs
  (m,mid (xs.map fun x => x-m+(m-x)))

def stats (pairs : List Pair) :=
  (summary (pairs.map Pair.base),summary (pairs.map Pair.trial))

def supportFor (pairs : List Pair) := paired pairs [] [] []

def sample (n : Nat) : List Pair :=
  List.replicate n ⟨100,96⟩ ++ List.replicate (9-n) ⟨100,97⟩

def rowFor (pairs : List Pair) : Inputs :=
  let s := stats pairs
  fun i => match i.toNat with
  | 0 => .ofNat s.1.1
  | 1 => .ofNat s.2.1
  | _ => 1

theorem sameSummary :
    stats (sample 5) = stats (sample 6) ∧
    stats (sample 5) = ((100,0),(96,0)) ∧
    (sample 5).length = (sample 6).length := by decide +kernel

theorem sameInputs : rowFor (sample 5) = rowFor (sample 6) := by
  unfold rowFor
  rw [sameSummary.1]

theorem sameOutput {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph) :
    invoke p (rowFor (sample 5)) = some [(.num,1),(.num,0)] ∧
    invoke p (rowFor (sample 6)) = some [(.num,1),(.num,0)] := by
  rw [sameInputs,(checkedJob valid source _).1]
  decide +kernel

def reuseKey (p : Packet) (xs : List Pair) := (xs.length,stats xs,invoke p (rowFor xs))

def selected (p : Packet) (xs : List Pair) :=
  decideRoute (supportFor xs) 0 (invoke p (rowFor xs))

theorem different {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph) :
    reuseKey p (sample 5) = reuseKey p (sample 6) ∧
    selected p (sample 5) = some (false,false) ∧
    selected p (sample 6) = some (true,false) := by
  obtain ⟨first,second⟩ := sameOutput valid source
  simp only [reuseKey,selected,first,second]
  decide +kernel

theorem insufficient {p : Packet} (valid : check p = some ()) (source : parseJob p.job = some graph) :
    ¬ ∃ f : Nat × ((Nat × Nat) × Nat × Nat) × Zyme.Result → Option (Bool × Bool), ∀ xs, f (reuseKey p xs) = selected p xs := by
  rintro ⟨f,h⟩
  obtain ⟨eq,first,second⟩ := different valid source
  have same := (h (sample 5)).symm.trans ((congrArg f eq).trans (h (sample 6)))
  rw [first,second] at same
  contradiction

end Selector

run_cmd Rewards.audit [``Selector.sameSummary,``Selector.sameInputs,``Selector.sameOutput,
  ``Selector.different,``Selector.insufficient]
