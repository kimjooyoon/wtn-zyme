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

def ordered (a : Items) : List Rule → Prop
  | [] => True
  | r :: rs => (∀ t ∈ r.takes, a t) ∧ ordered (advance a r) rs

theorem outputs {a : Items} {rs : List Rule} (ok : ordered a rs) :
    ∀ r ∈ rs, ∀ t ∈ r.gives, scan rs a t := by
  induction rs generalizing a with
  | nil => simp
  | cons r rs ih =>
    intro s hs x hx
    rcases List.mem_cons.mp hs with h | h
    · subst s
      exact retains rs (advance a r) x (.inr ⟨ok.1,hx⟩)
    · exact ih ok.2 s h x hx

theorem only_outputs {a b : Items} {rs : List Rule} (start : Sub a b)
    (bound : ∀ r ∈ rs, ∀ x ∈ r.gives, b x) : Sub (scan rs a) b := by
  induction rs generalizing a with
  | nil => exact start
  | cons r rs ih =>
    refine ih (a := advance a r) ?_ (fun s hs => bound s (List.mem_cons_of_mem _ hs))
    intro x hx
    rcases hx with h | ⟨_,h⟩
    · exact start x h
    · exact bound r (by simp) x h

theorem filter_ready {a b : Items} {rs : List Rule} (keep : Rule → Bool)
    (ok : ordered a rs) (start : Sub a b)
    (skip : ∀ r ∈ rs, keep r = false → ∀ t ∈ r.gives, b t) :
    ordered b (rs.filter keep) ∧ Sub (scan rs a) (scan (rs.filter keep) b) := by
  induction rs generalizing a b with
  | nil => exact ⟨trivial, start⟩
  | cons r rs ih =>
    have tail := fun s hs => skip s (List.mem_cons_of_mem r hs)
    cases h : keep r with
    | false =>
      rw [List.filter_cons_of_neg (by simp [h])]
      apply ih ok.2 _ tail
      intro x hx
      rcases hx with old | ⟨_,out⟩
      · exact start x old
      · exact skip r (by simp) h x out
    | true =>
      rw [List.filter_cons_of_pos h]
      have pre : ∀ y ∈ r.takes, b y := fun y hy => start y (ok.1 y hy)
      have step : Sub (advance a r) (advance b r) := by
        intro x hx
        rcases hx with old | ⟨_,out⟩
        · exact .inl (start x old)
        · exact .inr ⟨pre,out⟩
      have pass := ih ok.2 step (fun s hs e y hy => .inl (tail s hs e y hy))
      exact ⟨⟨pre, pass.1⟩,pass.2⟩

theorem selected {a : Items} {rs : List Rule} (source drop : Rule → Bool)
    (ok : ordered a rs)
    (initial : ∀ r ∈ rs, source r = true → ∀ t ∈ r.takes, a t)
    (covered : ∀ r ∈ rs, drop r = true → ∀ t ∈ r.gives, ∃ s ∈ rs, source s = true ∧ t ∈ s.gives) :
    let front := rs.filter source
    let rest := rs.filter (fun r => !source r && !drop r)
    ordered a front ∧ ordered (scan front a) rest ∧ scan rest (scan front a) = scan rs a := by
  let front := rs.filter source
  let rest := fun r => !source r && !drop r
  have ready : ∀ (xs : List Rule) (b : Items), Sub a b →
      (∀ r ∈ xs, ∀ t ∈ r.takes, a t) → ordered b xs := by
    intro xs
    induction xs with
    | nil => exact fun _ _ _ => trivial
    | cons r xs ih =>
      intro b incl avail
      exact ⟨fun t ht => incl t (avail r (by simp) t ht),
        ih (advance b r) (fun t ht => .inl (incl t ht)) (fun s hs => avail s (List.mem_cons_of_mem _ hs))⟩
  have frontOk : ordered a front := ready front a (fun _ h => h) (by
    intro r hr
    obtain ⟨mem,src⟩ := List.mem_filter.mp hr
    exact initial r mem src)
  have skipped : ∀ r ∈ rs, rest r = false → ∀ t ∈ r.gives, scan front a t := by
    intro r hr e t ht
    by_cases src : source r = true
    · exact outputs frontOk r (List.mem_filter.mpr ⟨hr,src⟩) t ht
    · have lost : drop r = true := by simpa [rest,src] using e
      obtain ⟨s,hs,hsrc,hout⟩ := covered r hr lost t ht
      exact outputs frontOk s (List.mem_filter.mpr ⟨hs,hsrc⟩) t hout
  obtain ⟨valid,incl⟩ := filter_ready rest ok (retains front a) skipped
  have back (f : Rule → Bool) (r : Rule) (hr : r ∈ rs.filter f) :=
    outputs ok r (List.mem_filter.mp hr).1
  have sub := only_outputs (only_outputs (retains rs a) (back source)) (back rest)
  exact ⟨frontOk,valid,funext fun x => propext ⟨sub x,incl x⟩⟩

def charge (price : Rule → Nat) (rs : List Rule) := (rs.map price).sum

theorem savings (rs : List Rule) (source drop : Rule → Bool) (price : Rule → Nat) :
    charge price rs = charge price (rs.filter source) +
      charge price (rs.filter (fun r => !source r && !drop r)) +
      charge price (rs.filter (fun r => !source r && drop r)) := by
  induction rs with
  | nil => rfl
  | cons r rs ih =>
    unfold charge at *
    cases hs : source r <;> cases hd : drop r <;> simp [hs,hd] <;> omega

def backed (bound : Items) (a : Items) : List Rule → Prop
  | [] => True
  | r :: rs => (∀ t ∈ r.takes, bound t → a t) ∧
      backed bound (fun t => a t ∨ r.gives = [t]) rs

def witnesses (bound a : Items) (rs : List Rule) : Prop :=
  ∀ pre r post, rs = pre ++ r :: post → ∀ t ∈ r.takes, bound t →
    a t ∨ ∃ s ∈ pre, s.gives = [t]

theorem prior_singleton (bound a : Items) (rs : List Rule) :
    backed bound a rs ↔ witnesses bound a rs := by
  induction rs generalizing a with
  | nil =>
    exact ⟨fun _ pre r post h => by cases pre <;> simp at h, fun _ => trivial⟩
  | cons r rs ih =>
    constructor
    · intro safe pre s post eq t ht hbound
      cases pre with
      | nil =>
        obtain ⟨rfl, rfl⟩ := List.cons.inj eq
        exact .inl (safe.1 t ht hbound)
      | cons x xs =>
        obtain ⟨rfl, tail⟩ := List.cons.inj eq
        rcases (ih _).mp safe.2 xs s post tail t ht hbound with (ha | hr) | ⟨u, hu, out⟩
        · exact .inl ha
        · exact .inr ⟨_, by simp, hr⟩
        · exact .inr ⟨u, List.mem_cons_of_mem _ hu, out⟩
    · intro evidence
      constructor
      · intro t ht hb
        simpa using evidence [] r rs rfl t ht hb
      · apply (ih _).mpr
        intro pre s post eq t ht hb
        rcases evidence (r :: pre) s post (congrArg (r :: ·) eq) t ht hb with ha | ⟨u, hu, out⟩
        · exact .inl (.inl ha)
        · rcases List.mem_cons.mp hu with rfl | h
          · exact .inl (.inr out)
          · exact .inr ⟨u, h, out⟩

theorem coverage_without_evidence :
    let rs : List Rule := [⟨[],[0,1]⟩, ⟨[0],[2]⟩]
    ordered (fun _ => False) rs ∧ ¬backed (· = 0) (fun _ => False) rs := by
  simp [ordered, advance, backed]

end Supply
