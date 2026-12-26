import HoldingsCursor

namespace Holdings

open Book Book.Held

abbrev Part := Rows × Option Nat

def scan (xs : Rows) (i : Nat) : List Part → Bool
  | [] => false
  | p::ps =>
    decide (page (seek xs i) = p) &&
    match p.2 with
    | none => ps.isEmpty
    | some j => scan xs j ps

def contents (ps : List Part) := ps.flatMap Prod.fst

variable {xs : Rows} {i j : Nat} {ps qs : List Part} {p : Part}

theorem done (stop : p.2 = none) :
    scan xs i (p::ps) = true ↔ page (seek xs i) = p ∧ ps = [] := by
  simp [scan,stop]

theorem more (link : p.2 = some j) :
    scan xs i (p::ps) = true ↔ page (seek xs i) = p ∧ scan xs j ps = true := by
  simp [scan,link]

theorem exists_scan (sorted : Ordered xs) (i : Nat) : ∃ ps, scan xs i ps = true := by
  suffices ∀ n k, (seek xs k).length ≤ n → ∃ ps, scan xs k ps = true from
    this _ i (Nat.le_refl _)
  intro n
  induction n with
  | zero =>
    intro k h
    have eq := List.eq_nil_of_length_eq_zero (Nat.eq_zero_of_le_zero h)
    exact ⟨[([],none)],(done rfl).mpr ⟨by rw [eq]; rfl,rfl⟩⟩
  | succ n ih =>
    intro k h
    cases link : (page (seek xs k)).2 with
    | none => exact ⟨[_],(done link).mpr ⟨rfl,rfl⟩⟩
    | some next =>
      have decrease : (seek xs next).length ≤ n := by
        rw [(first_unseen sorted link).2.2.1,List.length_drop]
        omega
      obtain ⟨ps,ok⟩ := ih next decrease
      exact ⟨_::ps,(more link).mpr ⟨rfl,ok⟩⟩

theorem deterministic (left : scan xs i ps = true) (right : scan xs i qs = true) : ps = qs := by
  induction ps generalizing i qs with
  | nil => contradiction
  | cons p ps ih =>
    cases qs with
    | nil => contradiction
    | cons q qs =>
      have same : p = q := by
        rw [scan,Bool.and_eq_true,decide_eq_true_eq] at left right
        exact left.1.symm.trans right.1
      subst q
      cases link : p.2 with
      | none => rw [((done link).mp left).2,((done link).mp right).2]
      | some j => rw [ih ((more link).mp left).2 ((more link).mp right).2]

theorem complete (sorted : Ordered xs) (ok : scan xs i ps = true) :
    contents ps = seek xs i := by
  induction ps generalizing i with
  | nil => contradiction
  | cons p ps ih =>
    cases link : p.2 with
    | none =>
      obtain ⟨eq,rfl⟩ := (done link).mp ok
      rw [← eq] at link
      simpa [contents,← eq] using terminal _ link
    | some j =>
      obtain ⟨eq,next⟩ := (more link).mp ok
      rw [← eq] at link
      change p.1 ++ contents ps = _
      rw [ih next,← eq]
      exact (first_unseen sorted link).2.2.2

theorem exact_count (sorted : Ordered xs) (ok : scan xs i ps = true) :
    let n := (seek xs i).length
    ps.length = if n = 0 then 1 else (n + 49) / 50 := by
  dsimp only
  induction ps generalizing i with
  | nil => contradiction
  | cons p ps ih =>
    cases link : p.2 with
    | none =>
      obtain ⟨eq,rfl⟩ := (done link).mp ok
      rw [← eq] at link
      have len := congrArg List.length (terminal _ link)
      change ((seek xs i).take 50).length = _ at len
      rw [List.length_take] at len
      rw [List.length_singleton]
      split <;> omega
    | some j =>
      obtain ⟨eq,next⟩ := (more link).mp ok
      rw [← eq] at link
      obtain ⟨_,bound,tail,_⟩ := first_unseen sorted link
      rw [List.length_cons,ih next,tail,List.length_drop]
      split <;> split <;> omega

theorem exact_result {s : State} {a : Nat} (ok : scan (catalog s a) i ps = true) :
    ((contents ps).map Prod.fst).Nodup ∧ Ordered (contents ps) ∧
    ∀ id v, (id,v) ∈ contents ps ↔ s.claim id = .offered a v ∧ rank i ≤ rank id := by
  rw [complete (ordered_catalog s a) ok]
  have order := ordered_tail (ordered_catalog s a) i
  refine ⟨unique_ids order,order,?_⟩
  intro id v
  rw [lower (ordered_catalog s a),catalog_mem]

end Holdings
