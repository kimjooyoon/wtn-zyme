import HandleIdentity

namespace Handles

inductive Kind where
  | data | lookup | plain | learned | feedback | image
  deriving DecidableEq

def program : Kind → Bool
  | .plain | .learned => true
  | _ => false

def trainable : Kind → Bool
  | .feedback | .learned => true
  | _ => false

def capabilities (s : Store Kind) :=
  ((s.queue false).any (fun e => program e.2),(s.queue false).any (fun e => trainable e.2))

def putId (id : Nat) : List Nat → List Nat
  | [] => [id]
  | k::ks => if id ≤ k then id::k::ks else k::putId id ks

def orderIds : List Nat → List Nat
  | [] => []
  | k::ks => putId k (orderIds ks)

theorem put_mem (i j : Nat) (xs : List Nat) :
    i ∈ putId j xs ↔ i = j ∨ i ∈ xs := by
  induction xs with
  | nil => simp [putId]
  | cons k ks ih =>
    rw [putId]
    split <;> simp [ih,or_left_comm]

theorem order_mem (i : Nat) (xs : List Nat) : i ∈ orderIds xs ↔ i ∈ xs := by
  induction xs with
  | nil => rfl
  | cons k ks ih => rw [orderIds,put_mem,ih,List.mem_cons]

def ids (s : Store Kind) (test : Kind → Bool) :=
  orderIds (((entries s).filter fun e => test e.2).map Prod.fst)

def change (kind : Option Kind) : Change Kind :=
  kind.map fun k => (decide (k = .lookup),k)

structure Sample where
  kind : Option Kind
  serial : Nat
  live : List Nat
  programs : List Nat
  guard : Option (Bool × Bool)

def Measured (s : Store Kind) (r : Sample) :=
  s.serial = r.serial ∧ ids s (fun _ => true) = r.live ∧ ids s program = r.programs ∧
    (r.guard = none ∨ r.guard = some (capabilities s))

instance (s : Store Kind) (r : Sample) : Decidable (Measured s r) := by unfold Measured; infer_instance

def applySamples (s : Store Kind) (rs : List Sample) := run s (rs.map fun r => change r.kind)

def verify (s : Store Kind) : List Sample → Bool
  | [] => true
  | r::rs =>
    let next := step s (change r.kind)
    decide (Measured next r) && verify next rs

theorem lookup_effect (s : Store Kind) :
    capabilities (step s (change (some .lookup))) = capabilities s := by
  have untouched := untouched s [change (some .lookup)] (by simp [change])
  change (step s (change (some .lookup))).queue false = s.queue false at untouched
  simp only [capabilities,untouched]

theorem ids_iff {s : Store Kind} (u : Unique s) (key : Nat) (test : Kind → Bool) :
    key ∈ ids s test ↔ ∃ k, record s key = some (key,k) ∧ test k = true := by
  simp only [ids,order_mem,List.mem_map,List.mem_filter,found_iff u]
  constructor
  · rintro ⟨⟨i,k⟩,⟨mem,h⟩,rfl⟩
    exact ⟨k,mem,h⟩
  · rintro ⟨k,mem,h⟩
    exact ⟨(key,k),⟨mem,h⟩,rfl⟩

theorem guard_iff {s : Store Kind} {r : Sample} {g : Bool × Bool}
    (measured : Measured s r) (reported : r.guard = some g) :
    (g.1 = true ↔ ∃ e ∈ s.queue false, program e.2 = true) ∧
    (g.2 = true ↔ ∃ e ∈ s.queue false, trainable e.2 = true) := by
  have same := measured.2.2.2
  rw [reported] at same
  rw [Option.some.inj (same.resolve_left (by simp))]
  exact ⟨List.any_eq_true,List.any_eq_true⟩

theorem verify_append (s : Store Kind) (xs ys : List Sample) :
    verify s (xs ++ ys) = (verify s xs && verify (applySamples s xs) ys) := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append,verify,ih,Bool.and_assoc]
    rfl

def actual (rs : List Sample) := applySamples {} rs

theorem sample_correct {xs ys : List Sample} {r : Sample}
    (checkedCells : verify {} (xs ++ r::ys) = true) :
    let s := actual (xs ++ [r])
    Valid s ∧ Unique s ∧ Measured s r ∧
    ∀ key, (key ∈ r.live ↔ ∃ k, record s key = some (key,k)) ∧
      (key ∈ r.programs ↔ ∃ k, record s key = some (key,k) ∧ program k = true) := by
  have valid : Valid (actual (xs ++ [r])) := run_valid empty_valid _
  have distinct : Unique (actual (xs ++ [r])) :=
    unique_run empty_valid (by simp [Unique,entries]) _
  rw [verify_append,Bool.and_eq_true] at checkedCells
  have seen := checkedCells.2
  simp only [verify,Bool.and_eq_true,decide_eq_true_eq] at seen
  have measured : Measured (actual (xs ++ [r])) r := by
    simp only [actual,applySamples,run,List.map_append,List.foldl_append,List.map_cons,
      List.map_nil,List.foldl_cons,List.foldl_nil]
    exact seen.1
  refine ⟨valid,distinct,measured,?_⟩
  intro key
  rw [← measured.2.1,← measured.2.2.1]
  exact ⟨by simpa using ids_iff distinct key (fun _ => true),ids_iff distinct key program⟩

end Handles
