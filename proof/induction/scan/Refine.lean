import Scan

namespace Adaptive.Scan

open Book

variable {D T : Type} {R : D → T → Prop} {permitted : Event → Prop}
variable {base : Engine D} {fast : Engine T} {mask view : Nat} {sink : Sink}

def Scope (mask : Nat) (permitted : Event → Prop) :=
  ∀ e, gate mask e = true → permitted e

theorem fusion (sim : Simulates R permitted base fast) (scope : Scope mask permitted)
    {d : D} {t : T} (rel : R d t) (idx : Nat) (old last : Row) (stack : List Entry)
    (ready : idx = 0 ∨ old = last) (xs : List Input) (safe : ∀ i ∈ xs, Fits i) :
    loop fast mask view sink t idx last stack xs =
      attach idx stack (reference 5 Direct.forward base mask view sink d ⟨[],old,idx⟩ idx xs) := by
  induction xs generalizing d t idx old last stack with
  | nil =>
    by_cases h : idx = 0
    · simp [loop,reference,attach,h]
    · simp [loop,reference,attach,h,ready.resolve_left h]
  | cons i xs ih =>
    obtain ⟨fit,rest⟩ := List.forall_mem_cons.mp safe
    simp only [loop,reference,instruction mask idx old fit]
    cases eq : fetch mask idx i with
    | inl f => simp [attach]
    | inr e =>
      obtain ⟨next,same⟩ := sim d t e rel (scope e (routed eq))
      have tail := ih next (idx+1) (base d e).2 (fast t e).2
      simp only [Sum.map_inr,Control.receive,ite_self,emit]
      by_cases showLog : view < 2
      · simp only [showLog,ite_true]
        cases attempt : sink ⟨idx,e,(fast t e).2⟩ with
        | some f => simp [same,attempt,attach]
        | none =>
          rw [same,attempt]
          have h := tail (⟨idx,e,(fast t e).2⟩ :: stack) (Or.inr same) rest
          rw [same] at h
          simp only [h,attach,List.reverse_cons,List.append_assoc,List.singleton_append]
          simp [Nat.add_assoc,Nat.add_comm]
      · simp only [showLog,ite_false]
        rw [tail stack (Or.inr same) rest]
        simp [attach,pull,Nat.add_assoc,Nat.add_comm]

def Agreement (q : Zyme.Packet) (base : Engine D) (d : D) (mask view : Nat)
    (sink : Sink) (xs : List Input) (r : Trace) :=
  let eval := fun k => reference q.code.length k base mask view sink d ⟨[],[],0⟩ 0 xs
  eval (job q) = r ∧ eval (Zyme.invoke q) = r ∧ eval (Zyme.meaning q) = r

theorem compiled {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] mask = true)
    (sim : Simulates R permitted base fast) (scope : Scope mask permitted)
    {d : D} {t : T} (rel : R d t) {xs : List Input} (safe : ∀ i ∈ xs, Fits i)
    (width : Nat) :
    Agreement q base d mask view sink xs (scan fast width mask view sink t xs) := by
  have pattern := (of_decide_eq_true hot).2.2.2
  have cert := Zyme.check_sound q valid
  have eq := fusion (view:=view) (sink:=sink) sim scope rel 0 [] (List.replicate width 0)
    [] (Or.inl rfl) xs safe
  simp [attach] at eq
  unfold Agreement scan
  rw [job_meaning cert,Zyme.implementation cert,Direct.meaning_eq valid pattern,size pattern]
  exact ⟨eq.symm,eq.symm,eq.symm⟩

theorem unique {q : Zyme.Packet} {d : D} {xs : List Input} {r t : Trace}
    (a : Agreement q base d mask view sink xs r) (b : Agreement q base d mask view sink xs t) :
    r = t := a.1.symm.trans b.1

theorem credit_scope (hm : mask = 4 ∨ mask = 8 ∨ mask = 12) : Scope mask credit := by
  have valid : ∀ op : Fin 8, mask.testBit op.val = true → op.val = 2 ∨ op.val = 3 := by
    rcases hm with rfl|rfl|rfl <;> decide
  intro e ok
  simp [gate] at ok
  exact valid ⟨e.op,ok.1⟩ ok.2

variable {q : Zyme.Packet} {xs : List Input} {r : Trace}

theorem receipt (valid : Zyme.check q = some ()) (hot : Direct.detects q 4 [] mask = true)
    (safe : ∀ i ∈ xs, Fits i) (sample : scan step 11 mask view sink {} xs = r) :
    Agreement q step {} mask view sink xs r ∧ scan compact 11 mask view sink {} xs = r := by
  have same : Simulates Eq (fun _ => True) step step := by
    intro d t e eq _
    rw [eq]
    exact ⟨rfl,rfl⟩
  rw [← sample]
  have spec := compiled (view:=view) (sink:=sink) valid hot same (fun _ _ => trivial)
    (d:={}) rfl safe 11
  exact ⟨spec,unique (compiled valid hot compact_sim (fun _ _ => trivial)
    ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ safe _) spec⟩

theorem mixed (valid : Zyme.check q = some ()) (hot : Direct.detects q 4 [] mask = true)
    (safe : ∀ i ∈ xs, Fits i) (sample : scan (cacheEngine false) 8 mask view sink {} xs = r) :
    Agreement q audited {} mask view sink xs r ∧
    ∀ shrink, scan (cacheEngine shrink) 8 mask view sink {} xs = r := by
  rw [← sample]
  have spec (b : Bool) := compiled (view:=view) (sink:=sink) valid hot (cache_sim b)
    (fun _ _ => trivial) empty_cache safe 8
  exact ⟨spec false,fun b => unique (spec b) (spec false)⟩

theorem credits (valid : Zyme.check q = some ()) (hot : Direct.detects q 4 [] mask = true)
    (hm : mask = 4 ∨ mask = 8 ∨ mask = 12)
    (safe : ∀ i ∈ xs, Fits i) (sample : scan Direct.creditCell 8 mask view sink 0 xs = r) :
    Agreement q audited {} mask view sink xs r ∧
    (∀ shrink, scan (cacheEngine shrink) 8 mask view sink {} xs = r) ∧
    scan Direct.creditCell 8 mask view sink 0 xs = r := by
  have sim : Simulates Reduced credit audited Direct.creditCell := by
    rw [show Direct.creditCell = Adaptive.projected from funext fun _ => funext (Direct.credit_cell _)]
    exact credit_sim
  have blank : Reduced {} 0 := ⟨⟨rfl,rfl,rfl⟩,by rw [total,assets_empty,assets_empty]⟩
  have spec := compiled (view:=view) (sink:=sink) valid hot sim (credit_scope hm) blank safe 8
  rw [sample] at spec
  exact ⟨spec,fun b => unique (compiled valid hot (cache_sim b)
    (fun _ _ => trivial) empty_cache safe _) spec,sample⟩

end Adaptive.Scan
