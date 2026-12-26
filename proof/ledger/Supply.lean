import Std

namespace Supply

abbrev Items := Nat → Prop

structure Rule where
  takes : List Nat
  gives : List Nat

def Sub (a b : Items) : Prop := ∀ x, a x → b x

def advance (a : Items) (r : Rule) : Items :=
  fun x => a x ∨ ((∀ y ∈ r.takes, a y) ∧ x ∈ r.gives)

def closed (rs : List Rule) (a : Items) : Prop :=
  ∀ r ∈ rs, Sub (advance a r) a

def scan (rs : List Rule) (a : Items) : Items := rs.foldl advance a

theorem retains (rs : List Rule) (a : Items) : Sub a (scan rs a) := by
  induction rs generalizing a with
  | nil => exact fun _ h => h
  | cons r rs ih => exact fun x h => ih (advance a r) x (.inl h)

theorem contains {rs : List Rule} {r : Rule} (hr : r ∈ rs) (a : Items) :
    Sub (advance a r) (scan rs a) := by
  induction rs generalizing a with
  | nil => simp at hr
  | cons s rs ih =>
    rcases List.mem_cons.mp hr with h | h
    · subst r
      exact retains rs (advance a s)
    · intro x hx
      apply ih h (advance a s)
      rcases hx with h₀ | ⟨pre,out⟩
      · exact .inl (.inl h₀)
      · exact .inr ⟨fun y hy => .inl (pre y hy), out⟩

theorem fixed {rs : List Rule} {a : Items} (stable : scan rs a = a) : closed rs a :=
  fun _ hr x h => stable ▸ contains hr a x h

theorem bounded {rs : List Rule} {a b : Items} (incl : Sub a b) (stop : closed rs b) :
    Sub (scan rs a) b := by
  induction rs generalizing a with
  | nil => exact incl
  | cons r rs ih =>
    refine ih (a := advance a r) ?_ (fun s hs => stop s (List.mem_cons_of_mem _ hs))
    intro x hx
    apply stop r (by simp)
    rcases hx with h | ⟨pre,out⟩
    · exact .inl (incl x h)
    · exact .inr ⟨fun y hy => incl y (pre y hy), out⟩

def iterate (rs : List Rule) (a : Items) : Nat → Items
  | 0 => a
  | n+1 => scan rs (iterate rs a n)

theorem least {rs : List Rule} {a b : Items} (incl : Sub a b) (stop : closed rs b)
    (n : Nat) : Sub (iterate rs a n) b := by
  induction n with
  | zero => exact incl
  | succ _ ih => exact bounded ih stop

theorem unique {rs : List Rule} {a : Items} {m n : Nat}
    (hm : scan rs (iterate rs a m) = iterate rs a m)
    (hn : scan rs (iterate rs a n) = iterate rs a n) :
    iterate rs a m = iterate rs a n := by
  have grows (i : Nat) : Sub a (iterate rs a i) := by
    induction i with
    | zero => exact fun _ h => h
    | succ i ih => exact fun x h => retains rs (iterate rs a i) x (ih x h)
  exact funext fun x => propext ⟨least (grows n) (fixed hn) m x,
    least (grows m) (fixed hm) n x⟩

theorem redundant {rs : List Rule} {a want : Items} {n : Nat}
    (ok : Sub want (iterate rs a n)) {b : Items} (start : Sub a b) (done : closed rs b) :
    Sub want b := fun x h => least start done n x (ok x h)

theorem limits (cap committed balance reserve cost stake maxCost maxStake : Nat) :
    (committed ≤ cap ∧ cost ≤ cap - committed ∧ reserve ≤ balance ∧
     cost ≤ balance - reserve ∧ stake ≤ balance - reserve - cost ∧
     cost ≤ maxCost ∧ stake ≤ maxStake) ↔
    (committed + cost ≤ cap ∧ reserve + cost + stake ≤ balance ∧
     cost ≤ maxCost ∧ stake ≤ maxStake) := by omega

end Supply
