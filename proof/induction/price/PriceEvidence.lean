import PriceBatch

namespace Price

def validate (i : Nat) : List Entry → Option Nat
  | [] => none
  | x :: xs => if enabled x then validate (i+1) xs else some i

theorem preflight (i : Nat) (xs : List Entry) :
    validate i xs = none ↔ xs.all enabled = true := by
  induction xs generalizing i with
  | nil => simp [validate]
  | cons x xs ih => cases h : enabled x <;> simp [validate,h,ih]

theorem reject_position {xs : List Entry} {x : Entry} (prefixOk : xs.all enabled = true)
    (bad : enabled x = false) (tail : List Entry) (i : Nat) :
    validate i (xs ++ x :: tail) = some (i+xs.length) := by
  induction xs generalizing i with
  | nil => simp [validate,bad]
  | cons y ys ih =>
    obtain ⟨ok,rest⟩ := Bool.and_eq_true_iff.mp prefixOk
    rw [List.cons_append,validate,ite_eq_left ok,ih rest,List.length_cons]
    congr 1
    omega

inductive Request where
  | packed (groups : List Group)
  | context (x : Group)

def respond (f : Engine) (g : Charge) (mode : Bool) : Request → Reply
  | .packed xs => dispatch f g mode xs
  | .context x =>
    match validate 0 x.entries with
    | some i => .error 27 i
    | none => dispatch f g mode [x]

theorem channels {x : Group} (ok : x.entries.all enabled = true) (f : Engine) (g : Charge)
    (mode : Bool) :
    respond f g mode (.context x) = respond f g mode (.packed [x]) := by
  rw [respond,respond,(preflight _ _).mpr ok]

theorem precedence (mode : Bool) :
    let x : Group := ⟨[paid 18446744073709551615,paid 1,invalid 0],0,0⟩
    respond Grouped.step charge mode (.context x) = .error 27 2 ∧
    respond Grouped.step charge mode (.packed [x]) = .error 7 0 := by
  cases mode <;> decide +kernel

theorem refinement {b : Source} {p : Zyme.Packet} {a t : Table} {q : Snapshot.Sample}
    (hp : Linked b p a) (hs : Projected q t) (mode : Bool) (request : Request) :
    respond (compiled a) (quote t) mode request =
      respond (source p) (sourceCharge q) mode request ∧
    respond (compiled a) (quote t) mode request =
      respond Grouped.step charge mode request := by
  obtain ⟨same,exactResult⟩ := preserved hp hs mode
  cases request <;> simp only [respond,← same,← exactResult,and_self]

structure Trial where
  mode : Bool
  request : Request
  actual : Reply

def captured (x : Trial) :=
  decide (respond Grouped.step charge x.mode x.request = x.actual)

def Matched (p : Zyme.Packet) (q : Snapshot.Sample) (a t : Table) (x : Trial) :=
  respond (compiled a) (quote t) x.mode x.request = x.actual ∧
  respond (source p) (sourceCharge q) x.mode x.request = x.actual

theorem evidence {b : Source} {p : Zyme.Packet} {a t : Table} {q : Snapshot.Sample}
    (hp : Linked b p a) (hs : Projected q t) {xs : List Trial}
    (h : xs.all captured = true) : ∀ x ∈ xs, Matched p q a t x := by
  intro x hx
  have seen := of_decide_eq_true (List.all_eq_true.mp h x hx)
  obtain ⟨same,model⟩ := refinement hp hs x.mode x.request
  exact ⟨model.trans seen,same.symm.trans (model.trans seen)⟩

end Price
