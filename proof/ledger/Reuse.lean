namespace Book.Reuse

structure Row where
  gain : Nat
  size : Nat

structure Pick where
  gain : Nat := 0
  size : Nat := 0
  mask : Nat := 0
  count : Nat := 0
deriving DecidableEq, Repr

def keep (x : Row) (i : Nat) (p : Pick) : Pick :=
  ⟨p.gain + x.gain, p.size + x.size, p.mask + 2 ^ i, p.count + 1⟩

def better (p q : Pick) :=
  p.gain > q.gain ∨ p.gain = q.gain ∧
    (p.size < q.size ∨ p.size = q.size ∧ p.mask ≤ q.mask)

instance (p q : Pick) : Decidable (better p q) := by unfold better; infer_instance

def score : List Row → List Bool → Option Pick
  | [], [] => some {}
  | _ :: xs, false :: bs => score xs bs
  | x :: xs, true :: bs =>
      if x.gain > 0 then (score xs bs).map (keep x xs.length) else none
  | _, _ => none

def fits (xs : List Row) (k b : Nat) (p : Pick) :=
  p.count ≤ k ∧ p.size ≤ b ∧ ∃ bs, score xs bs = some p

def best : List Row → Nat → Nat → Pick
  | [], _, _ => {}
  | x :: xs, k, b =>
    let skip := best xs k b
    if 0 < k ∧ x.size ≤ b ∧ 0 < x.gain then
      let take := keep x xs.length (best xs (k-1) (b-x.size))
      if better skip take then skip else take
    else skip

theorem choices (x : Row) (xs : List Row) (k b : Nat) (p : Pick) :
    fits (x::xs) k b p ↔ fits xs k b p ∨
      (0 < k ∧ x.size ≤ b ∧ 0 < x.gain ∧
        ∃ q, fits xs (k-1) (b-x.size) q ∧ keep x xs.length q = p) := by
  constructor
  · rintro ⟨hk,hb,bs,h⟩
    cases bs with
    | nil => simp [score] at h
    | cons y ys =>
      cases y with
      | false => exact .inl ⟨hk,hb,ys,h⟩
      | true =>
        by_cases ok : 0 < x.gain
        · simp only [score, ok, ↓reduceIte, Option.map_eq_some_iff] at h
          obtain ⟨q,hs,rfl⟩ := h
          simp only [keep] at hk hb
          exact .inr ⟨by omega,by omega,ok,q,⟨by omega,by omega,ys,hs⟩,rfl⟩
        · simp [score,ok] at h
  · rintro (⟨hk,hb,bs,h⟩ | ⟨hk,hb,hg,q,⟨ak,ab,bs,h⟩,rfl⟩)
    · exact ⟨hk,hb,false::bs,h⟩
    · exact ⟨by simp only [keep]; omega,by simp only [keep]; omega,
        true::bs,by simp [score,hg,h]⟩

theorem trans {p q r : Pick} (h : better p q) (g : better q r) : better p r := by
  unfold better at *
  omega

theorem lift {p q : Pick} (x : Row) (i : Nat) (h : better p q) :
    better (keep x i p) (keep x i q) := by
  simp only [better, keep] at *
  omega

theorem optimal (xs : List Row) (k b : Nat) :
    fits xs k b (best xs k b) ∧ ∀ p, fits xs k b p → better (best xs k b) p := by
  induction xs generalizing k b with
  | nil =>
    refine ⟨⟨Nat.zero_le _,Nat.zero_le _,[],rfl⟩,?_⟩
    rintro p ⟨_,_,bs,h⟩
    cases bs <;> simp [score] at h
    subst p
    simp [best,better]
  | cons x xs ih =>
    obtain ⟨ha,ma⟩ := ih k b
    have hs := (choices x xs k b _).mpr (.inl ha)
    by_cases ok : 0 < k ∧ x.size ≤ b ∧ 0 < x.gain
    · obtain ⟨hz,mz⟩ := ih (k-1) (b-x.size)
      have ht := (choices x xs k b _).mpr (.inr ⟨ok.1,ok.2.1,ok.2.2,_,hz,rfl⟩)
      rw [best,ite_eq_left ok]
      dsimp only
      split
      · rename_i pick
        refine ⟨hs,fun p hp => ?_⟩
        rcases (choices x xs k b p).mp hp with pass | ⟨_,_,_,q,hq,rfl⟩
        · exact ma p pass
        · exact trans pick (lift x _ (mz q hq))
      · rename_i skip
        refine ⟨ht,fun p hp => ?_⟩
        rcases (choices x xs k b p).mp hp with pass | ⟨_,_,_,q,hq,rfl⟩
        · exact trans (by unfold better at *; omega) (ma p pass)
        · exact lift x _ (mz q hq)
    · rw [best,ite_eq_right ok]
      refine ⟨hs,fun p hp => ?_⟩
      rcases (choices x xs k b p).mp hp with pass | ⟨a,d,e,_⟩
      · exact ma p pass
      · exact (ok ⟨a,d,e⟩).elim

theorem budget (xs : List Row) (k b : Nat) :
    (best xs k b).count ≤ k ∧ (best xs k b).size ≤ b :=
  ⟨(optimal xs k b).1.1,(optimal xs k b).1.2.1⟩

theorem threshold (xs : List Row) (k b m : Nat) (p : Pick)
    (ok : fits xs k b p) (enough : m ≤ p.gain) : m ≤ (best xs k b).gain := by
  have h := (optimal xs k b).2 p ok
  unfold better at h
  omega

theorem tie (xs : List Row) (k b : Nat) (p : Pick) (ok : fits xs k b p)
    (eq : (best xs k b).gain = p.gain) :
    (best xs k b).size ≤ p.size ∧
    ((best xs k b).size = p.size → (best xs k b).mask ≤ p.mask) := by
  have h := (optimal xs k b).2 p ok
  unfold better at h
  omega

theorem word_bounds (xs : List Row) (k b : Nat) (p : Pick)
    (h : fits xs k b p) (cap : ∀ x ∈ xs, x.gain ≤ 1000000000) :
    p.mask < 2^xs.length ∧ p.gain ≤ 1000000000 * xs.length := by
  induction xs generalizing k b p with
  | nil =>
    obtain ⟨_,_,bs,h⟩ := h
    cases bs <;> simp [score] at h
    subst p
    simp
  | cons x xs ih =>
    have htail : ∀ y ∈ xs, y.gain ≤ 1000000000 :=
      fun y hy => cap y (List.mem_cons_of_mem _ hy)
    have hx := cap x List.mem_cons_self
    rcases (choices x xs k b p).mp h with ok | ⟨_,_,_,q,hq,rfl⟩
    · obtain ⟨a,d⟩ := ih _ _ _ ok htail
      simp only [List.length_cons,Nat.pow_succ]
      omega
    · obtain ⟨a,d⟩ := ih _ _ _ hq htail
      simp only [keep,List.length_cons,Nat.pow_succ]
      omega

theorem bounded (xs : List Row) (k b : Nat) (len : xs.length ≤ 8) (small : b ≤ 1048576)
    (cap : ∀ x ∈ xs, x.gain ≤ 1000000000) :
    (best xs k b).mask < 256 ∧ (best xs k b).gain < 2^64 ∧ (best xs k b).size < 2^64 := by
  obtain ⟨m,g⟩ := word_bounds xs k b _ (optimal xs k b).1 cap
  have h := (budget xs k b).2
  have z : 2^xs.length ≤ 256 := Nat.pow_le_pow_right (by decide) len
  omega

end Book.Reuse
