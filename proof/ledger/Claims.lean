import Quotes

namespace Claims

structure Row where
  actor : Nat
  id : Nat
  bond : Nat
  deriving DecidableEq

structure State where
  available : Nat → Nat
  held : Nat → Nat
  taken : Nat → Bool

structure Policy where
  permit : Row → Bool
  plain : Nat → Nat → Bool
  reward : Nat → Nat
  limit : Nat
  step : Nat
  count : Nat

def accepts (p : Policy) (s : State) (x : Row) :=
  p.permit x = true ∧ p.plain x.actor x.id = true ∧ s.taken x.id = false ∧
  x.bond = 4 * p.reward x.id ∧ x.bond ≤ p.step ∧ x.bond ≤ s.available x.actor

instance (p : Policy) (s : State) (x : Row) : Decidable (accepts p s x) := by
  unfold accepts
  infer_instance

def reserve (s : State) (x : Row) : State :=
  ⟨fun i => if i = x.actor then s.available i - x.bond else s.available i,
   fun i => if i = x.actor then s.held i + x.bond else s.held i,
   fun j => if j = x.id then true else s.taken j⟩

def run (p : Policy) (s : State) : List Row → Option State
  | [] => some s
  | x :: xs => if accepts p s x then run p (reserve s x) xs else none

def debit (xs : List Row) (i : Nat) : Nat :=
  (xs.map fun x => if i = x.actor then x.bond else 0).sum

def total (xs : List Row) : Nat := (xs.map Row.bond).sum

variable {p : Policy} {s t : State} {xs : List Row} {x : Row}

theorem admitted (h : run p s (x :: xs) = some t) :
    accepts p s x ∧ run p (reserve s x) xs = some t := by
  by_cases a : accepts p s x
  · exact ⟨a, by simpa [run, a] using h⟩
  · simp [run, a] at h

theorem covered (h : run p s xs = some t) (hx : x ∈ xs) :
    p.permit x = true ∧ p.plain x.actor x.id = true ∧ x.bond = 4 * p.reward x.id ∧ x.bond ≤ p.step := by
  induction xs generalizing s with
  | nil => simp at hx
  | cons y ys ih =>
    obtain ⟨⟨a,b,_,c,d,_⟩,tail⟩ := admitted h
    rcases List.mem_cons.mp hx with rfl | rest
    · exact ⟨a,b,c,d⟩
    · exact ih tail rest

theorem balances (h : run p s xs = some t) (i : Nat) :
    t.available i + debit xs i = s.available i ∧ t.held i = s.held i + debit xs i := by
  induction xs generalizing s with
  | nil =>
    simp [run] at h
    simp [h,debit]
  | cons x tail ih =>
    obtain ⟨⟨_,_,_,_,_,funded⟩,rest⟩ := admitted h
    obtain ⟨a,b⟩ := ih rest
    by_cases eq : i = x.actor
    · subst i
      simp [debit,reserve] at a b ⊢
      omega
    · simpa [debit,eq,reserve] using And.intro a b

theorem conservation (h : run p s xs = some t) (i : Nat) :
    t.available i + t.held i = s.available i + s.held i := by
  obtain ⟨a,b⟩ := balances h i
  omega

theorem fresh (h : run p s xs = some t) (hx : x ∈ xs) : s.taken x.id = false := by
  induction xs generalizing s with
  | nil => simp at hx
  | cons y ys ih =>
    obtain ⟨⟨_,_,unused,_,_,_⟩,tail⟩ := admitted h
    rcases List.mem_cons.mp hx with rfl | rest
    · exact unused
    · have a := ih tail rest
      simp [reserve] at a
      exact a.2

theorem distinct (h : run p s xs = some t) : (xs.map Row.id).Nodup := by
  induction xs generalizing s with
  | nil => exact List.nodup_nil
  | cons y ys ih =>
    have tail := (admitted h).2
    refine List.nodup_cons.mpr ⟨?_,ih tail⟩
    intro mem
    obtain ⟨z,hz,eq⟩ := List.mem_map.mp mem
    have a := fresh tail hz
    simp [reserve,eq] at a

structure Store where
  rev : Nat
  ledger : State

def commit (p : Policy) (before : Store) (expected next : Nat) (xs : List Row) : Store × Bool :=
  if before.rev = expected ∧ xs.length ≤ p.count ∧ total xs ≤ p.limit then
    match run p before.ledger xs with
    | none => (before,false)
    | some after => (⟨next,after⟩,true)
  else (before,false)

variable {before after : Store} {expected next : Nat}

theorem rejected (h : run p before.ledger xs = none) :
    commit p before expected next xs = (before,false) := by
  simp [commit,h]

theorem short (i : Nat) (h : before.ledger.available i < debit xs i) :
    commit p before expected next xs = (before,false) := by
  apply rejected
  cases hr : run p before.ledger xs with
  | none => rfl
  | some result =>
    have enough := (balances hr i).1
    omega

theorem denied (hx : x ∈ xs) (h : p.permit x = false ∨ x.bond ≠ 4 * p.reward x.id ∨ p.step < x.bond) :
    commit p before expected next xs = (before,false) := by
  apply rejected
  cases hr : run p before.ledger xs with
  | none => rfl
  | some result =>
    obtain ⟨a,_,b,c⟩ := covered hr hx
    simp [a,b] at h
    omega

theorem committed (h : commit p before expected next xs = (after,true)) :
    before.rev = expected ∧ after.rev = next ∧ xs.length ≤ p.count ∧
    total xs ≤ p.limit ∧ run p before.ledger xs = some after.ledger := by
  unfold commit at h
  split at h
  · rename_i ok
    split at h
    · simp at h
    · rename_i result run_eq
      have a := (Prod.mk.inj h).1
      subst after
      exact ⟨ok.1,rfl,ok.2.1,ok.2.2,run_eq⟩
  · simp at h

theorem stale (h : commit p before expected next xs = (after,true)) (different : next ≠ expected)
    (other : List Row) (later : Nat) : commit p after expected later other = (after,false) := by
  simp [commit, (committed h).2.1,different]

def observe (p : Policy) (before : Store) (expected next : Nat) (xs : List Row)
    (read : State → Nat → Quotes.Answer) (save : Nat → Bool) (keys : List Nat) :=
  let outcome := commit p before expected next xs
  if outcome.2 then some (Quotes.run (read outcome.1.ledger) save (fun _ => none) keys) else none

theorem ordered (h : commit p before expected next xs = (after,true))
    (read : State → Nat → Quotes.Answer) (save : Nat → Bool) (keys : List Nat) :
    observe p before expected next xs read save keys = some (keys.map (read after.ledger)) := by
  simp [observe,h,Quotes.fresh]

theorem withheld (h : commit p before expected next xs = (after,false))
    (read : State → Nat → Quotes.Answer) (save : Nat → Bool) (keys : List Nat) :
    observe p before expected next xs read save keys = none := by
  simp [observe,h]

def planned (p : Policy) (s : State) (actor : Nat) (xs : List Row) :=
  (xs.map Row.id).Nodup ∧ total xs ≤ s.available actor ∧
  ∀ x ∈ xs, x.actor = actor ∧ p.plain actor x.id = true ∧ s.taken x.id = false ∧
    x.bond = 4 * p.reward x.id ∧ x.bond ≤ p.step

theorem executable (actor : Nat) (draft : planned p s actor xs)
    (grant : ∀ x ∈ xs, p.permit x = true) : ∃ t, run p s xs = some t := by
  induction xs generalizing s with
  | nil => exact ⟨s, rfl⟩
  | cons x xs ih =>
    obtain ⟨unique, funds, checks⟩ := draft
    obtain ⟨alone, tail⟩ := List.nodup_cons.mp unique
    obtain ⟨who, plain, unused, bond, step⟩ := checks x (by simp)
    have enough : x.bond + total xs ≤ s.available actor := by simpa [total] using funds
    have ok : accepts p s x :=
      ⟨grant x (by simp), by rw [who]; exact plain, unused, bond, step, by rw [who]; omega⟩
    have rest : planned p (reserve s x) actor xs := by
      refine ⟨tail, ?_, ?_⟩
      · simp [reserve, who]
        omega
      · intro y mem
        have ne : y.id ≠ x.id := fun eq => alone (List.mem_map.mpr ⟨y,mem,eq⟩)
        simpa [reserve,ne] using checks y (List.mem_cons_of_mem x mem)
    simpa [run,ok] using ih rest (fun y mem => grant y (List.mem_cons_of_mem x mem))

theorem prepared (actor : Nat) (draft : planned p before.ledger actor xs)
    (grant : ∀ x ∈ xs, p.permit x = true) (count : xs.length ≤ p.count)
    (limit : total xs ≤ p.limit) (next : Nat) :
    ∃ t, commit p before before.rev next xs = (⟨next,t⟩,true) ∧
      t.available actor + total xs = before.ledger.available actor ∧
      t.held actor = before.ledger.held actor + total xs := by
  obtain ⟨t,h⟩ := executable actor draft grant
  have eq : debit xs actor = total xs := by
    unfold debit total
    congr 1
    exact List.map_congr_left fun x mem => by simp [(draft.2.2 x mem).1]
  exact ⟨t,by simp [commit,count,limit,h],by simpa [eq] using balances h actor⟩

theorem no_grant (hx : x ∈ xs) (blocked : p.permit x = false) :
    commit p before expected next xs = (before,false) :=
  denied hx (Or.inl blocked)

def expand (p : Policy) (actor : Nat) (ids : List Nat) : List Row :=
  ids.map fun id => ⟨actor, id, 4 * p.reward id⟩

def selected (p : Policy) (before : Store) (expected next actor : Nat)
    (ids : List Nat) (approved : List Row) : Store × Bool :=
  if expand p actor ids = approved then commit p before expected next approved else (before,false)

variable {actor : Nat} {ids : List Nat}

theorem expanded (draft : planned p s actor xs) :
    expand p actor (xs.map Row.id) = xs := by
  unfold expand
  rw [List.map_map]
  conv => rhs; rw [← List.map_id xs]
  apply List.map_congr_left
  intro x h
  obtain ⟨eq,_,_,cost,_⟩ := draft.2.2 x h
  simp [← eq, ← cost]

theorem same_program (draft : planned p before.ledger actor xs) (order : ids = xs.map Row.id) :
    selected p before expected next actor ids xs = commit p before expected next xs := by
  simp [selected,order,expanded draft]

theorem same_order (h : selected p before expected next actor ids xs = (after,true)) :
    ids = xs.map Row.id ∧ commit p before expected next xs = (after,true) := by
  unfold selected at h
  split at h
  · rename_i eq
    exact ⟨by simp [← eq,expand,Function.comp_def],h⟩
  · simp at h

theorem changed {other : Policy} {id : Nat} (mem : id ∈ ids)
    (diff : p.reward id ≠ other.reward id) :
    selected p before expected next actor ids (expand other actor ids) = (before,false) := by
  have h : expand p actor ids ≠ expand other actor ids := by
    intro eq
    have point := List.map_inj_left.mp eq id mem
    have cost := congrArg Row.bond point
    change 4 * p.reward id = 4 * other.reward id at cost
    omega
  simp [selected,h]

theorem selected_balance (h : selected p before expected next actor ids xs = (after,true))
    (read : State → Nat → Quotes.Answer) (save : Nat → Bool) :
    observe p before expected next xs read save [actor] = some [read after.ledger actor] :=
  ordered (same_order h).2 read save [actor]

def direct (p : Policy) (before : Store) (expected next actor : Nat)
    (approval : Option (Nat × List Row)) (xs : List Row) :=
  if approval = some (expected,xs)
  then selected p before expected next actor (xs.map Row.id) xs
  else (before,false)

variable {approval : Option (Nat × List Row)}

theorem direct_eq (who : ∀ x ∈ xs, x.actor = actor) :
    direct p before expected next actor approval xs =
      if approval = some (expected,xs) then commit p before expected next xs else (before,false) := by
  unfold direct
  split
  · unfold selected
    split
    · rfl
    · rename_i mismatch
      symm
      apply rejected
      cases hr : run p before.ledger xs with
      | none => rfl
      | some t =>
        exfalso
        apply mismatch
        unfold expand
        rw [List.map_map]
        conv => rhs; rw [← List.map_id xs]
        apply List.map_congr_left
        intro x hx
        obtain ⟨_,_,price,_⟩ := covered hr hx
        simp [← who x hx, ← price]
  · rfl

theorem direct_approved (h : direct p before expected next actor approval xs = (after,true)) :
    approval = some (expected,xs) ∧ before.rev = expected ∧
    commit p before expected next xs = (after,true) := by
  unfold direct at h
  split at h
  · rename_i granted
    have ok := (same_order h).2
    exact ⟨granted,(committed ok).1,ok⟩
  · simp at h

end Claims
