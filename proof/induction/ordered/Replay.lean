import Ordered

namespace Ordered

variable {xs ys : List Item} {s t : Counts} {i e j : Nat}

theorem suffix (xs ys : List Item) (i : Nat) (s : Counts) :
    run i s (xs ++ ys) = match run i s xs with
      | .inl f => .inl f
      | .inr u => run (i + xs.length) u ys := by
  induction xs generalizing i s with
  | nil => simp [run]
  | cons x xs ih =>
    cases hx : classify x with
    | inl code => simp [run,hx]
    | inr k =>
      simp only [List.cons_append,run,hx,ih,List.length_cons]
      rw [Nat.add_right_comm i 1, Nat.add_assoc]

theorem first (bad : run i s xs = .inl (e,j)) :
    ∃ pre x post, xs = pre ++ x :: post ∧ valid pre ∧ j = i + pre.length ∧
      classify x = .inl e := by
  induction xs generalizing i s with
  | nil => simp [run] at bad
  | cons x xs ih =>
    cases hx : classify x with
    | inl code =>
      simp [run,hx] at bad
      exact ⟨[],x,xs,rfl,by simp [valid],by simp [bad.2],by rw [hx,bad.1]⟩
    | inr k =>
      simp [run,hx] at bad
      obtain ⟨pre,y,post,hp,hv,hj,he⟩ := ih bad
      refine ⟨x :: pre,y,post,by simp [hp],?_,by rw [hj,List.length_cons]; omega,he⟩
      exact fun z hz => (List.mem_cons.mp hz).elim (fun eq => ⟨k,eq.symm ▸ hx⟩) (hv z)

theorem fault (prior : valid xs) {x : Item} (hx : classify x = .inl e) :
    run i s (xs ++ x :: ys) = .inl (e,i+xs.length) := by
  have h : run i s xs = .inr (s.add (counts xs)) := clean.mpr ⟨prior,rfl⟩
  rw [suffix,h]
  simp [run,hx]

theorem decisive (bad : run i s xs = .inl (e,j)) :
    i ≤ j ∧ j < i+xs.length ∧
    (∀ tail, run i s (xs.take (j-i+1) ++ tail) = .inl (e,j)) ∧
    (∀ n, i+n ≤ j → ∃ out, run i s (xs.take n) = .inr out) := by
  obtain ⟨pre,x,post,rfl,hv,rfl,hx⟩ := first bad
  refine ⟨by omega,by simp only [List.length_append,List.length_cons]; omega,?_,?_⟩
  · intro tail
    rw [Nat.add_sub_cancel_left,List.take_append, List.take_of_length_le (by omega)]
    simpa using (fault (i := i) (s := s) (ys := tail) hv hx)
  · intro n hn
    rw [List.take_append_of_le_length (show n ≤ pre.length by omega)]
    exact ⟨_,clean.mpr ⟨fun z hz => hv z (List.mem_of_mem_take hz),rfl⟩⟩

abbrev Revision := List Nat

def lowercase (n : Nat) : Bool :=
  decide (48 ≤ n ∧ n ≤ 57 ∨ 97 ≤ n ∧ n ≤ 102)

def envelope (rev : Revision) (n : Nat) : Bool :=
  decide (rev.length = 40 ∧ 1 ≤ n ∧ n ≤ 4096) && rev.all lowercase

def frame (rev : Revision) (xs : List Item) : Result :=
  if envelope rev xs.length then run 0 .zero xs else .inl (27,1)

def project (rev : Revision) : Option (List Item) → Result
  | none => .inl (27,2)
  | some rows => frame rev rows

variable {rev : Revision}

theorem admitted :
    frame rev xs = .inr s ↔ envelope rev xs.length ∧ valid xs ∧ counts xs = s := by
  by_cases ok : envelope rev xs.length
  · simp [frame,ok,clean,Counts.add,Counts.zero]
  · simp [frame,ok]

theorem bounded (h : frame rev xs = .inr s) :
    1 ≤ s.total ∧ s.total = xs.length ∧ s.total ≤ 4096 := by
  have bounds := (admitted.mp h).1
  rw [frame,ite_eq_left bounds] at h
  have t := total h
  simp [Counts.zero,Counts.total] at t
  simp only [envelope,Bool.and_eq_true,decide_eq_true_eq] at bounds
  unfold Counts.total
  omega

structure Saved (α : Type) where
  revision : Revision
  rows : List α
  bins : Counts

def resume {α : Type} [DecidableEq α] (decode : α → Item) (memo : Saved α) (r : Revision)
    (rows : List α) : Option Result :=
  if r = memo.revision ∧ rows.take memo.rows.length = memo.rows then
    some (if envelope r rows.length then
      run memo.rows.length memo.bins ((rows.drop memo.rows.length).map decode)
    else .inl (27,1))
  else none

theorem replay {α : Type} [DecidableEq α] (decode : α → Item) (memo : Saved α)
    (certified : frame memo.revision (memo.rows.map decode) = .inr memo.bins)
    (r : Revision) (rows : List α) (out : Result) :
    resume decode memo r rows = some out ↔
      r = memo.revision ∧ rows.take memo.rows.length = memo.rows ∧
      frame r (rows.map decode) = out := by
  have header := (admitted.mp certified).1
  rw [frame,ite_eq_left header] at certified
  by_cases key : r = memo.revision ∧ rows.take memo.rows.length = memo.rows
  · rw [resume,ite_eq_left key,Option.some.injEq]
    have cut : memo.rows ++ rows.drop memo.rows.length = rows := by
      have h := List.take_append_drop memo.rows.length rows
      rw [key.2] at h
      exact h
    rw [frame,List.length_map]
    have link : run 0 .zero (rows.map decode) =
        run memo.rows.length memo.bins ((rows.drop memo.rows.length).map decode) := by
      calc
        _ = run 0 .zero ((memo.rows ++ rows.drop memo.rows.length).map decode) := by rw [cut]
        _ = _ := by rw [List.map_append,suffix,certified]; simp
    rw [link]
    exact ⟨fun h => ⟨key.1,key.2,h⟩,fun h => h.2.2⟩
  · rw [resume,ite_eq_right key]
    grind

def silent (k : Bin) : Item :=
  match k with
  | .before => some ⟨0,0,false,true,0,0,0,1,2,0,1,4,4,some false⟩
  | .atEnd => some ⟨2,0,false,true,0,0,0,1,2,0,2,4,4,some false⟩
  | .after => some ⟨3,0,false,true,0,0,0,1,2,2,3,4,4,some true⟩

def idle (x : Item) : Prop :=
  ∃ r, x = some r ∧ r.session = false ∧ r.calls = 0 ∧ r.bytes = 0 ∧ r.lookup = 0

theorem silentClass (k : Bin) : classify (silent k) = .inr k := by
  cases k <;> decide +kernel

theorem silentIdle (k : Bin) : idle (silent k) := by
  cases k <;> exact ⟨_,rfl,rfl,rfl,rfl,rfl⟩

theorem uncredited (s : Counts) (ok : envelope rev s.total) :
    ∃ rows, frame rev rows = .inr s ∧ ∀ x ∈ rows, idle x := by
  let rows := List.replicate s.before (silent .before) ++ List.replicate s.atEnd (silent .atEnd)
    ++ List.replicate s.after (silent .after)
  have casesRow : ∀ x ∈ rows, ∃ k, x = silent k := by
    intro x hx
    simp only [rows,List.mem_append,List.mem_replicate] at hx
    rcases hx with ((⟨_,h⟩ | ⟨_,h⟩) | ⟨_,h⟩) <;> exact ⟨_,h⟩
  refine ⟨rows,admitted.mpr ⟨?_,?_,?_⟩,?_⟩
  · simpa [rows,Counts.total,Nat.add_assoc] using ok
  · intro x hx
    obtain ⟨k,rfl⟩ := casesRow x hx
    exact ⟨k,silentClass k⟩
  · simp [rows,counts,tally,List.countP_append,List.countP_replicate,silentClass]
  · intro x hx
    obtain ⟨k,rfl⟩ := casesRow x hx
    exact silentIdle k

end Ordered

run_cmd Rewards.audit [``Ordered.suffix,``Ordered.first,``Ordered.fault,``Ordered.decisive,
  ``Ordered.admitted,``Ordered.bounded,``Ordered.replay,``Ordered.silentClass,
  ``Ordered.silentIdle,``Ordered.uncredited]
