import Boundary
import Rewards

namespace Adaptive.Scan

open Book

def shown (view n : Nat) := if view < 2 then n else 0

def successAt (view n : Nat) (attempts : List Entry) (last : Row) : Trace :=
  ⟨n,attempts.take (shown view n),.inr ⟨[],last,n,n⟩⟩

def Cause (mask view : Nat) (sink : Sink) (x : Input) (r : Trace) (f : Fault) :=
  let i := r.pulls - 1
  (fetch mask i x = .inl f ∧ r.attempts.length = shown view i) ∨
  (view < 2 ∧ r.attempts.length = r.pulls ∧ ∃ a,
    r.attempts.getLast? = some a ∧ a.index = i ∧ fetch mask i x = .inr a.event ∧ sink a = some f)

structure First (mask view : Nat) (sink : Sink) (idx : Nat) (run : List Input → Trace)
    (xs : List Input) (r : Trace) (f : Fault) : Prop where
  positive : idx < r.pulls
  bound : r.pulls ≤ idx + xs.length
  cause : ∃ x, xs[r.pulls - (idx+1)]? = some x ∧ Cause mask view sink x r f
  stable : ∀ tail, run (xs.take (r.pulls - idx) ++ tail) = r
  shorter : ∀ n, 0 < n → idx+n < r.pulls →
    ∃ last, run (xs.take n) = successAt view (idx+n) r.attempts last

variable {D : Type} {engine : Engine D} {mask view idx : Nat} {sink : Sink} {d : D}
variable {last : Row} {stack : List Entry} {x : Input} {xs : List Input} {r : Trace}
variable {run child : List Input → Trace} {f : Fault}

theorem retained (engine : Engine D) (mask view : Nat) (sink : Sink) (d : D)
    (idx : Nat) (last : Row) (stack : List Entry) (xs : List Input) :
    ∃ rest, (loop engine mask view sink d idx last stack xs).attempts = stack.reverse ++ rest := by
  induction xs generalizing d idx last stack with
  | nil => by_cases h : idx = 0 <;> exact ⟨[],by simp [loop,h]⟩
  | cons x xs ih =>
    cases hx : fetch mask idx x with
    | inl f => exact ⟨[],by simp [loop,hx]⟩
    | inr e =>
      by_cases visible : view < 2
      · let a : Entry := ⟨idx,e,(engine d e).2⟩
        cases hs : sink ⟨idx,e,(engine d e).2⟩ with
        | some f => exact ⟨[a],by simp only [loop,hx,visible,ite_true,hs,a,List.reverse_cons]⟩
        | none =>
          obtain ⟨ys,eq⟩ := ih (engine d e).1 (idx+1) (engine d e).2 (a :: stack)
          unfold a at eq
          refine ⟨a :: ys,?_⟩
          simp only [loop,hx,visible,ite_true,hs,a,eq,List.reverse_cons,
            List.append_assoc,List.singleton_append]
      · simpa only [loop,hx,ite_eq_right visible] using
          ih (engine d e).1 (idx+1) (engine d e).2 stack

theorem prior (pos : 0 < idx) (count : stack.length = shown view idx) (xs : List Input) :
    let go := loop engine mask view sink d idx last stack
    ∃ value, go [] = successAt view idx (go xs).attempts value := by
  obtain ⟨tail,h⟩ := retained engine mask view sink d idx last stack xs
  refine ⟨last,?_⟩
  simp only [loop,ite_eq_right (Nat.ne_of_gt pos),successAt,h,← count]
  rw [← List.length_reverse (as := stack),List.take_left]

theorem terminal (single : ∀ ys, run (x :: ys) = r) (pulls : r.pulls = idx+1)
    (origin : Cause mask view sink x r f) : First mask view sink idx run (x :: xs) r f := by
  refine ⟨by omega,by simp [pulls],⟨x,by simp [pulls],origin⟩,?_,?_⟩
  · intro tail
    have one : r.pulls - idx = 1 := by omega
    simp [one,single]
  · intro n pos lt
    omega

theorem forward (step : ∀ ys, run (x :: ys) = child ys)
    (zero : ∃ last, child [] = successAt view (idx+1) (child xs).attempts last)
    (next : First mask view sink (idx+1) child xs (child xs) f) :
    First mask view sink idx run (x :: xs) (run (x :: xs)) f := by
  rw [step]
  have p := next.positive
  have b := next.bound
  refine ⟨by omega,by rw [List.length_cons]; omega,?_,?_,?_⟩
  · obtain ⟨y,atY,reason⟩ := next.cause
    refine ⟨y,?_,reason⟩
    rw [show (child xs).pulls - (idx+1) = (child xs).pulls - (idx+1+1) + 1 by omega,
      List.getElem?_cons_succ,atY]
  · intro tail
    rw [show (child xs).pulls - idx = (child xs).pulls - (idx+1) + 1 by omega,
      List.take_succ_cons,List.cons_append,step,next.stable]
  · intro n pos lt
    cases n with
    | zero => contradiction
    | succ n =>
      rw [List.take_succ_cons,step]
      cases n with
      | zero => exact zero
      | succ n =>
        rw [show idx+(n+1+1) = idx+1+(n+1) by omega]
        exact next.shorter _ (Nat.succ_pos _) (by omega)

theorem first_fault (engine : Engine D) (mask view : Nat) (sink : Sink)
    (d : D) (idx : Nat) (last : Row) (stack : List Entry) (xs : List Input)
    (len : stack.length = shown view idx) (active : idx > 0 ∨ xs ≠ [])
    (fault : (loop engine mask view sink d idx last stack xs).verdict = .inl f) :
    First mask view sink idx (loop engine mask view sink d idx last stack) xs
      (loop engine mask view sink d idx last stack xs) f := by
  induction xs generalizing d idx last stack with
  | nil =>
    have pos := active.resolve_right (by simp)
    simp [loop,Nat.ne_of_gt pos] at fault
  | cons x xs ih =>
    cases hx : fetch mask idx x with
    | inl reason =>
      simp only [loop,hx,Sum.inl.injEq] at fault
      subst reason
      simp only [loop,hx]
      refine terminal (r:=⟨idx+1,stack.reverse,.inl f⟩) ?_ rfl ?_
      · intro tail
        simp only [loop,hx]
      · exact Or.inl ⟨hx,by simp [len]⟩
    | inr e =>
      by_cases visible : view < 2
      · cases hs : sink ⟨idx,e,(engine d e).2⟩ with
        | some reason =>
          simp only [loop,hx,visible,ite_true,hs,Sum.inl.injEq] at fault
          subst reason
          let a : Entry := ⟨idx,e,(engine d e).2⟩
          simp only [loop,hx,visible,ite_true,hs]
          refine terminal (r:=⟨idx+1,(a::stack).reverse,.inl f⟩) ?_ rfl ?_
          · intro tail
            simp only [loop,hx,visible,ite_true,hs,a]
          · refine Or.inr ⟨visible,by simp [len,shown,visible],a,?_,rfl,hx,hs⟩
            simp
        | none =>
          have count : (⟨idx,e,(engine d e).2⟩::stack).length = shown view (idx+1) := by
            simp [len,shown,visible]
          simp only [loop,hx,visible,ite_true,hs] at fault
          refine forward ?_ (prior (Nat.succ_pos idx) count xs) (ih _ _ _ _ count
            (Or.inl (Nat.succ_pos idx)) fault)
          intro tail
          simp only [loop,hx,visible,ite_true,hs]
      · have count : stack.length = shown view (idx+1) := by simp [len,shown,visible]
        simp only [loop,hx,ite_eq_right visible] at fault
        refine forward ?_ (prior (Nat.succ_pos idx) count xs) (ih _ _ _ _ count
          (Or.inl (Nat.succ_pos idx)) fault)
        intro tail
        simp only [loop,hx,ite_eq_right visible]

variable {q : Zyme.Packet}

structure FaultProof (q : Zyme.Packet) (engine : Engine D) (d : D) (mask view : Nat)
    (sink : Sink) (xs : List Input) (r : Trace) (f : Fault) : Prop where
  failed : r.verdict = .inl f
  positive : 0 < r.pulls
  bound : r.pulls ≤ xs.length
  cause : ∃ x, xs[r.pulls - 1]? = some x ∧ Cause mask view sink x r f
  stable : ∀ tail, (∀ i ∈ tail, Fits i) →
    Agreement q engine d mask view sink (xs.take r.pulls ++ tail) r
  shorter : ∀ n, 0 < n → n < r.pulls →
    ∃ last, Agreement q engine d mask view sink (xs.take n) (successAt view n r.attempts last)

theorem certify (valid : Zyme.check q = some ()) (hot : Direct.detects q 4 [] mask = true)
    (safe : ∀ i ∈ xs, Fits i) (sample : Agreement q engine d mask view sink xs r)
    (active : xs ≠ []) (bad : r.verdict = .inl f) :
    FaultProof q engine d mask view sink xs r f := by
  have sim : Simulates Eq (fun _ => True) engine engine := by
    intro a b e h _
    rw [h]
    exact ⟨rfl,rfl⟩
  have same (ys : List Input) (fit : ∀ i ∈ ys, Fits i) :=
    compiled (view:=view) (sink:=sink) valid hot sim (fun _ _ => trivial) (d:=d) rfl fit 0
  have observed := unique sample (same xs safe)
  subst r
  have info := first_fault engine mask view sink d 0 [] [] xs (by simp [shown]) (Or.inr active) bad
  have subset (n : Nat) : ∀ i ∈ xs.take n, Fits i := fun i hi => safe i (List.mem_of_mem_take hi)
  refine ⟨bad,info.positive,by simpa only [scan,List.replicate_zero,Nat.zero_add] using info.bound,info.cause,?_,?_⟩
  · intro tail fit
    have ident := info.stable tail
    simp only [Nat.sub_zero] at ident
    have result := same (xs.take (scan engine 0 mask view sink d xs).pulls ++ tail)
      (List.forall_mem_append.mpr ⟨subset _,fit⟩)
    simp only [scan,List.replicate_zero] at result ⊢
    rw [ident] at result
    exact result
  · intro n pos lt
    obtain ⟨last,eq⟩ := info.shorter n pos (by simpa only [scan,List.replicate_zero,Nat.zero_add] using lt)
    have result := same _ (subset n)
    simp only [scan,List.replicate_zero] at result
    rw [eq,Nat.zero_add] at result
    exact ⟨last,result⟩

theorem cap_certificate (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] mask = true) (silent : 2 ≤ view)
    {e : Event} (pass : gate mask e = true) (fit : e.fits = true)
    {i : Input} (raw : Fits i) (engine : Engine D) (d : D) (sink : Sink) :
    FaultProof q engine d mask view sink (padded e limit i) ⟨limit+1,[],.inl (4,limit)⟩
      (4,limit) := by
  have safe : ∀ x ∈ padded e limit i, Fits x := by
    intro x hx
    rcases List.mem_append.mp hx with left|right
    · rw [(List.mem_replicate.mp left).2]
      simpa [Fits,Direct.wire,Event.fits] using fit
    · rwa [List.mem_singleton.mp right]
  exact certify valid hot safe (capped valid hot silent pass fit raw engine d sink)
    (by simp [padded]) rfl

theorem credit_limit (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] mask = true) (silent : 2 ≤ view)
    (hm : mask = 4 ∨ mask = 8 ∨ mask = 12)
    {e : Event} (pass : gate mask e = true) (fit : e.fits = true)
    (ok : e.who ≤ 65535 ∧ e.arg = 0 ∧ 1 ≤ e.n ∧ e.n ≤ 1000000000) (sink : Sink) :
    Agreement q audited {} mask view sink (List.replicate limit (.inr (Direct.wire e)))
      ⟨limit,[],.inr ⟨[],Book.observed (limit * e.n) true,limit,limit⟩⟩ ∧
    limit * e.n < UInt64.size := by
  have safe : ∀ x ∈ List.replicate limit (.inr (Direct.wire e)), Fits x := by
    intro x hx
    rw [(List.mem_replicate.mp hx).2]
    simpa [Fits,Direct.wire,Event.fits] using fit
  have sim : Simulates Reduced credit audited Direct.creditCell := by
    rw [show Direct.creditCell = Adaptive.projected from funext fun _ => funext (Direct.credit_cell _)]
    exact credit_sim
  have rel : Reduced {} 0 := ⟨⟨rfl,rfl,rfl⟩,by rw [total,assets_empty,assets_empty]⟩
  have same := compiled (view:=view) (sink:=sink) valid hot sim (credit_scope hm) rel safe 0
  let good := fun (n total : Nat) (last : Row) =>
    total = n * e.n ∧ (n = 0 ∨ last = Book.observed total true)
  have next (j t : Nat) (last : Row) (h : good j t last) :
      good (j+1) (Direct.creditCell t e).1 (Direct.creditCell t e).2 := by
    have guardOk := decide_eq_true ok
    simp only [good,Direct.creditCell,guardOk,ite_true,h.1,Nat.succ_mul]
    exact ⟨trivial,Or.inr rfl⟩
  obtain ⟨total,last,⟨eq,receipt⟩,run⟩ := saturated Direct.creditCell sink pass silent 0 0 []
    limit (Nat.zero_add _) good ⟨(Nat.zero_mul _).symm,Or.inl rfl⟩ next
  unfold scan at same
  rw [List.replicate_zero,run,receipt.resolve_left (by decide),eq] at same
  refine ⟨same,?_⟩
  have upper := Nat.mul_le_mul_left limit ok.2.2.2
  exact Nat.lt_of_le_of_lt upper (by decide)

theorem collision :
    let sink := rejectAt 1 (91,53)
    let first : Input := .inr [2,1,0,10]
    let a := scan step 11 255 0 sink {} [first,.inl (91,53)]
    let b := scan step 11 255 0 sink {} [first,.inr [2,65536,0,1]]
    a.verdict = .inl (91,53) ∧ b.verdict = a.verdict ∧ a.pulls = b.pulls ∧
    a.attempts.length = 1 ∧ b.attempts.length = 2 ∧
    b.attempts.getLast? = some ⟨1,⟨2,65536,0,1⟩,failed⟩ := by decide +kernel

end Adaptive.Scan

open Adaptive

run_cmd Rewards.audit [``Scan.retained,``Scan.prior,``Scan.terminal,``Scan.forward,
  ``Scan.first_fault,``Scan.certify,``Scan.cap_certificate,``Scan.credit_limit,``Scan.collision]
