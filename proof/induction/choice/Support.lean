import Policy

namespace Selector

def robust (votes : List Bool) := decide (votes.length + 1 < 2 * votes.count true)

def Durable (votes : List Bool) := votes ≠ [] ∧
  ∀ (l : List Bool) (x : Bool) (r : List Bool), votes = l ++ x :: r →
    (l ++ r).length < 2 * (l ++ r).count true

theorem omission (votes : List Bool) : robust votes = true ↔ Durable votes := by
  rw [robust,decide_eq_true_eq]
  change Checks.persistent (votes.count true) votes.length ↔ _
  constructor
  · intro h
    constructor
    · rintro eq
      subst votes
      simp [Checks.persistent] at h
    · rintro l x r rfl
      have keep := Checks.survivesOmission _ _ (if x then 1 else 0) h
        List.count_le_length (by split <;> decide)
      cases x <;> simp at keep ⊢ <;> omega
  · rintro ⟨nonempty,ok⟩
    by_cases any : true ∈ votes
    · obtain ⟨l,r,rfl⟩ := List.mem_iff_append.mp any
      have step := ok l true r rfl
      unfold Checks.persistent
      simp at step ⊢
      omega
    · cases votes with
      | nil => contradiction
      | cons x xs =>
        have step := ok [] x xs rfl
        have empty : xs.count true = 0 :=
          List.count_eq_zero.mpr (fun h => any (List.mem_cons_of_mem _ h))
        simp [empty] at step

def highest (xs : List Nat) := xs.foldr max 0
def lowest (xs : List Nat) := xs.foldr min (UInt64.size-1)
def peak (rss idle : List Nat) :=
  decide (rss ≠ [] ∧ idle ≠ [] ∧ highest idle < lowest rss)

theorem below (xs : List Nat) {n : Nat} (pos : 0 < n) :
    highest xs < n ↔ ∀ x ∈ xs, x < n := by
  induction xs with
  | nil => simp [highest,pos]
  | cons x xs ih =>
    change max x (highest xs) < n ↔ _
    rw [Nat.max_lt,ih,List.forall_mem_cons]

theorem above (xs : List Nat) {n : Nat} (bound : n < UInt64.size-1) :
    n < lowest xs ↔ ∀ x ∈ xs, n < x := by
  induction xs with
  | nil => simp [lowest]; exact bound
  | cons x xs ih =>
    change n < min x (lowest xs) ↔ _
    rw [Nat.lt_min,ih,List.forall_mem_cons]

theorem separate (rss idle : List Nat) (pos : ∀ x ∈ rss, 0 < x)
    (bound : ∀ y ∈ idle, y < UInt64.size-1) :
    peak rss idle = true ↔ rss ≠ [] ∧ idle ≠ [] ∧ ∀ x ∈ rss, ∀ y ∈ idle, y < x := by
  have top := (below idle (by decide : 0 < UInt64.size-1)).mpr bound
  rw [peak,decide_eq_true_eq,above rss top]
  exact and_congr_right fun _ => and_congr_right fun _ =>
    forall_congr' fun x => forall_congr' fun hx => below idle (pos x hx)

def paired (ns mem : List Pair) (rss idle : List Nat) : Support :=
  ⟨robust (ns.map (better · 300)),robust (mem.map (better · 300)),peak rss idle⟩

def historical : Support := ⟨true,true,false⟩

theorem elapsed (ns mem : List Pair) (rss idle : List Nat) :
    evidence (paired ns mem rss idle) 0 = true ↔ Durable (ns.map (better · 300)) :=
  omission _

theorem memory (ns mem : List Pair) (rss idle : List Nat) (pos : ∀ x ∈ rss, 0 < x)
    (bound : ∀ y ∈ idle, y < UInt64.size-1) :
    evidence (paired ns mem rss idle) 1 = true ↔
      Durable (mem.map (better · 300)) ∧ rss ≠ [] ∧ idle ≠ [] ∧ ∀ x ∈ rss, ∀ y ∈ idle, y < x := by
  change (robust _ && peak rss idle) = true ↔ _
  rw [Bool.and_eq_true,omission,separate rss idle pos bound]

theorem fragileMajority :
    let votes := [true,true,true,true,true,false,false,false,false]
    votes.length < 2 * votes.count true ∧ robust votes = false := by decide +kernel

theorem tied : peak [12,15,14,18] [10,11,12,6] = false := by decide +kernel

end Selector

run_cmd Rewards.audit [``Selector.omission,``Selector.below,``Selector.above,
  ``Selector.separate,``Selector.elapsed,``Selector.memory,``Selector.fragileMajority,
  ``Selector.tied]
