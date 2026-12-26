import Reuse

namespace Book.Reuse

def price (u : Nat) (xs : List Row) := xs.map fun x => Row.mk (x.gain - u) x.size

def debit (u : Nat) (q : Pick) : Pick := {q with gain := q.gain - u * q.count}

def entries : List Row → List Pick
  | [] => [{}]
  | x :: xs =>
    let tail := entries xs
    if 0 < x.gain then tail ++ tail.map (keep x xs.length) else tail

theorem member (xs : List Row) (q : Pick) :
    q ∈ entries xs ↔ ∃ bs, score xs bs = some q := by
  induction xs generalizing q with
  | nil =>
    constructor
    · intro h
      simp [entries] at h
      exact ⟨[], by simp [score,h]⟩
    · rintro ⟨bs,h⟩
      cases bs <;> simp [score] at h
      simp [entries,h]
  | cons x xs ih =>
    have incl : ∀ p ∈ entries xs, p ∈ entries (x::xs) := by
      intro p hp
      unfold entries
      split <;> simp [hp]
    constructor
    · intro h
      by_cases hg : 0 < x.gain
      · simp [entries,hg] at h
        rcases h with h | ⟨w,hw,rfl⟩
        · obtain ⟨bs,bsok⟩ := (ih q).mp h
          exact ⟨false::bs,by simp [score,bsok]⟩
        · obtain ⟨bs,bsok⟩ := (ih w).mp hw
          exact ⟨true::bs,by simp [score,hg,bsok]⟩
      · simp [entries,hg] at h
        obtain ⟨bs,bsok⟩ := (ih q).mp h
        exact ⟨false::bs,by simp [score,bsok]⟩
    · rintro ⟨bs,h⟩
      cases bs with
      | nil => simp [score] at h
      | cons b bs =>
        cases b with
        | false => exact incl q ((ih q).mpr ⟨bs,h⟩)
        | true =>
          by_cases hg : 0 < x.gain
          · simp only [score,hg,↓reduceIte,Option.map_eq_some_iff] at h
            obtain ⟨w,hw,rfl⟩ := h
            simp only [entries,hg,↓reduceIte,List.mem_append,List.mem_map]
            exact .inr ⟨w,(ih w).mpr ⟨bs,hw⟩,rfl⟩
          · simp [score,hg] at h

theorem original (xs : List Row) (u : Nat) (bs : List Bool) (p : Pick)
    (h : score (price u xs) bs = some p) :
    ∃ q, score xs bs = some q ∧ q.gain = p.gain + u * p.count ∧
      q.size = p.size ∧ q.mask = p.mask ∧ q.count = p.count := by
  induction xs generalizing bs p with
  | nil =>
    cases bs <;> simp [price,score] at h
    subst p
    exact ⟨{},by simp [score]⟩
  | cons x xs ih =>
    cases bs with
    | nil => simp [price,score] at h
    | cons b bs =>
      cases b with
      | false => exact ih bs p h
      | true =>
        by_cases hg : 0 < x.gain - u
        · simp only [price,List.map_cons,score,hg,↓reduceIte,Option.map_eq_some_iff] at h
          obtain ⟨w,hw,rfl⟩ := h
          obtain ⟨a,ha,e,s,m,c⟩ := ih bs w hw
          have hx : 0 < x.gain := by omega
          exact ⟨keep x xs.length a, by simp [score,hx,ha], by
            simp [keep,List.length_map,Nat.mul_succ,e,s,m,c]
            omega⟩
        · simp [price,score,hg] at h

theorem discard (xs : List Row) (u : Nat) (bs : List Bool) (q : Pick)
    (h : score xs bs = some q) :
    ∃ p cs, score (price u xs) cs = some p ∧ q.gain ≤ p.gain + u * q.count ∧
      p.size ≤ q.size ∧ p.mask ≤ q.mask ∧ p.count ≤ q.count := by
  induction xs generalizing bs q with
  | nil =>
    cases bs <;> simp [score] at h
    subst q
    exact ⟨{},[],by simp [price,score]⟩
  | cons x xs ih =>
    cases bs with
    | nil => simp [score] at h
    | cons b bs =>
      cases b with
      | false =>
        obtain ⟨p,cs,hp,ok⟩ := ih bs q h
        exact ⟨p,false::cs,hp,ok⟩
      | true =>
        by_cases hg : 0 < x.gain
        · simp only [score,hg,↓reduceIte,Option.map_eq_some_iff] at h
          obtain ⟨w,hw,rfl⟩ := h
          obtain ⟨p,cs,hp,e,s,m,c⟩ := ih bs w hw
          by_cases hu : 0 < x.gain - u
          · refine ⟨keep ⟨x.gain-u,x.size⟩ xs.length p,true::cs,?_,?_⟩
            · simp only [price,List.map_cons,score,hu,↓reduceIte,List.length_map]
              unfold price at hp
              rw [hp]
              rfl
            · simp only [keep,Nat.mul_succ]
              omega
          · refine ⟨p,false::cs,hp,?_⟩
            simp only [keep,Nat.mul_succ]
            have nn := Nat.zero_le (2^xs.length)
            omega
        · simp [score,hg] at h

def covers (p q : Pick) := p.count = q.count ∧ p.size ≤ q.size ∧ better p q
instance (p q : Pick) : Decidable (covers p q) := by unfold covers; infer_instance

def trim : List Pick → List Pick
  | [] => []
  | x :: xs =>
    let tail := trim xs
    if tail.any (fun p => decide (covers p x)) then tail else x :: tail

theorem retain (xs : List Pick) (x : Pick) (h : x ∈ trim xs) : x ∈ xs := by
  induction xs with
  | nil => exact h
  | cons y ys ih =>
    rw [trim] at h
    split at h
    · exact List.mem_cons_of_mem y (ih h)
    · exact List.mem_cons.mpr ((List.mem_cons.mp h).imp_right ih)

theorem replace (xs : List Pick) (x : Pick) (h : x ∈ xs) :
    ∃ p ∈ trim xs, covers p x := by
  induction xs with
  | nil => simp at h
  | cons y ys ih =>
    rcases List.mem_cons.mp h with rfl | hy
    · rw [trim]
      split
      · rename_i ok
        simpa using ok
      · exact ⟨_,List.mem_cons_self,by simp [covers,better]⟩
    · obtain ⟨p,hp,c⟩ := ih hy
      refine ⟨p,?_,c⟩
      rw [trim]
      split <;> simp [hp]

def affordable (k b : Nat) (p : Pick) : Bool := decide (p.count ≤ k ∧ p.size ≤ b)

def select (u : Nat) : List Pick → Pick
  | [] => {}
  | p :: ps =>
    let prior := select u ps
    if better prior (debit u p) then prior else debit u p

theorem chosen (u : Nat) (xs : List Pick) :
    (select u xs = {} ∨ ∃ p ∈ xs, select u xs = debit u p) ∧
    better (select u xs) {} ∧ ∀ p ∈ xs, better (select u xs) (debit u p) := by
  induction xs with
  | nil => simp [select,better]
  | cons y ys ih =>
    obtain ⟨mem,empty,rest⟩ := ih
    have refl : better (debit u y) (debit u y) := by simp [better]
    rw [select]
    split
    · rename_i h
      refine ⟨?_,empty,?_⟩
      · rcases mem with e | ⟨p,hm,eq⟩
        · exact .inl e
        · exact .inr ⟨p,List.mem_cons_of_mem y hm,eq⟩
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | ht
        · exact h
        · exact rest _ ht
    · rename_i h
      have rel : better (debit u y) (select u ys) := by unfold better at *; omega
      refine ⟨.inr ⟨y,List.mem_cons_self,rfl⟩,trans rel empty,?_⟩
      intro p hp
      rcases List.mem_cons.mp hp with rfl | ht
      · exact refl
      · exact trans rel (rest _ ht)

def index (xs : List Row) := trim (entries xs)

def lookup (table : List Pick) (u k b : Nat) :=
  select u (table.filter (affordable k b))

theorem empty_fit (xs : List Row) (k b : Nat) : fits xs k b {} := by
  induction xs with
  | nil => exact ⟨Nat.zero_le _,Nat.zero_le _,[],rfl⟩
  | cons y ys ih => exact (choices y ys k b _).mpr (.inl ih)

theorem upper (xs : List Row) (u k b : Nat) :
    better (best (price u xs) k b) (lookup (index xs) u k b) := by
  have optimal' := (optimal (price u xs) k b).2
  unfold lookup
  rcases (chosen u ((index xs).filter (affordable k b))).1 with eq | ⟨q,h,eq⟩
  · rw [eq]
    exact optimal' _ (empty_fit _ _ _)
  · obtain ⟨mem,low⟩ := List.mem_filter.mp h
    simp only [affordable,decide_eq_true_eq] at low
    obtain ⟨bs,valid⟩ := (member xs q).mp (retain (entries xs) _ mem)
    obtain ⟨p,cs,hp,e,s,m,c⟩ := discard xs u bs q valid
    have rel : better p (debit u q) := by unfold better debit; simp only; omega
    rw [eq]
    exact trans (optimal' p ⟨Nat.le_trans c low.1,Nat.le_trans s low.2,cs,hp⟩) rel

theorem lower (xs : List Row) (u k b : Nat) :
    better (lookup (index xs) u k b) (best (price u xs) k b) := by
  obtain ⟨_,empty,top⟩ := chosen u ((index xs).filter (affordable k b))
  obtain ⟨ck,sb,bs,h⟩ := (optimal (price u xs) k b).1
  by_cases zero : (best (price u xs) k b).gain = 0
  · exact trans empty (by simp [better,zero]; omega)
  obtain ⟨q,hq,e,s,m,c⟩ := original xs u bs _ h
  obtain ⟨p,hp,cc,ss,r⟩ := replace _ q ((member xs q).mpr ⟨bs,hq⟩)
  have low : affordable k b p = true := by simp [affordable,cc,c,ck]; omega
  have rel : better (debit u p) (best (price u xs) k b) := by
    unfold better at r ⊢
    simp only [debit,cc,c]
    omega
  exact trans (top p (List.mem_filter.mpr ⟨hp,low⟩)) rel

theorem equivalent (xs : List Row) (u k b : Nat) :
    let a := lookup (index xs) u k b
    let z := best (price u xs) k b
    a.gain = z.gain ∧ a.size = z.size ∧ a.mask = z.mask := by
  have l := lower xs u k b
  have h := upper xs u k b
  unfold better at l h
  dsimp only
  omega

theorem packed (xs : List Row) (p : Pick) (ok : p ∈ entries xs)
    (width : ∀ x ∈ xs, x.size ≤ 777) : p.size ≤ 777 * xs.length := by
  induction xs generalizing p with
  | nil =>
    simp [entries] at ok
    subst p
    simp
  | cons x xs ih =>
    have h : ∀ y ∈ xs, y.size ≤ 777 := fun y hy => width y (List.mem_cons_of_mem _ hy)
    have hx := width x List.mem_cons_self
    rw [entries] at ok
    split at ok
    · rcases List.mem_append.mp ok with a | a
      · have := ih _ a h
        simp only [List.length_cons]
        omega
      · obtain ⟨w,hw,rfl⟩ := List.mem_map.mp a
        have := ih _ hw h
        simp only [keep,List.length_cons]
        omega
    · have := ih _ ok h
      simp only [List.length_cons]
      omega

theorem layout (xs : List Row) (p : Pick) (mem : p ∈ entries xs)
    (len : xs.length ≤ 8) (width : ∀ x ∈ xs, x.size ≤ 777)
    (cap : ∀ x ∈ xs, x.gain ≤ 1000000000) :
    p.mask < 256 ∧ p.size < 65536 ∧ p.gain < 2^64 := by
  obtain ⟨m,g⟩ := word_bounds xs p.count p.size p
    ⟨Nat.le_refl _,Nat.le_refl _,(member xs p).mp mem⟩ cap
  have z : 2^xs.length ≤ 256 := Nat.pow_le_pow_right (by decide) len
  have := packed xs p mem width
  omega

end Book.Reuse
