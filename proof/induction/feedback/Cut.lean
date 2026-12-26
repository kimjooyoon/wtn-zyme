import Engines
import Rewards

namespace Adaptive.Feedback

open Book Scan

variable {D S T : Type} {run child : List Input → Report S} {x : Input}
variable {xs : List Input} {r : Report S} {f : Fault}

structure Decisive (run : List Input → Report S) (xs : List Input) (r : Report S) : Prop where
  positive : 0 < r.trace.pulls
  bound : r.trace.pulls ≤ xs.length
  stable : ∀ tail, run (xs.take r.trace.pulls ++ tail) = r
  least : ∀ n, 0 < n → n < r.trace.pulls →
    (run (xs.take n)).trace.pulls = n ∧ ∃ u, (run (xs.take n)).trace.verdict = .inr u

def Stops (run : List Input → Report S) (xs : List Input) :=
  ∀ f, (run xs).trace.verdict = .inl f → xs ≠ [] → Decisive run xs (run xs)

theorem immediate (single : ∀ ys, run (x :: ys) = r) (pulls : r.trace.pulls = 1) :
    Stops run (x :: xs) := by
  intro _ _ _
  rw [single]
  refine ⟨by simp [pulls],by simp [pulls],?_,?_⟩
  · intro tail
    simp [pulls,single]
  · intro n pos lt
    omega

theorem further {calls : List Entry} (step : ∀ ys, run (x :: ys) = prepend calls (child ys))
    (zero : (child []).trace.pulls = 0 ∧ ∃ u, (child []).trace.verdict = .inr u)
    (ih : Stops child xs) : Stops run (x :: xs) := by
  intro f bad _
  rw [step] at bad ⊢
  change (child xs).trace.verdict = .inl f at bad
  have ne : xs ≠ [] := by
    intro eq
    obtain ⟨_,ok⟩ := zero.2
    rw [eq,ok] at bad
    contradiction
  have d := ih f bad ne
  refine ⟨Nat.succ_pos _,Nat.succ_le_succ d.bound,?_,?_⟩
  · intro tail
    change run ((x :: xs).take ((child xs).trace.pulls + 1) ++ tail) = _
    rw [List.take_succ_cons,List.cons_append,step,d.stable]
  · intro n pos lt
    cases n with
    | zero => contradiction
    | succ n =>
      rw [List.take_succ_cons,step]
      have prior : (child (xs.take n)).trace.pulls = n ∧
          ∃ u, (child (xs.take n)).trace.verdict = .inr u := by
        cases n with
        | zero => simpa only [List.take_zero] using zero
        | succ i => exact d.least _ (Nat.succ_pos i) (Nat.lt_of_succ_lt_succ lt)
      exact ⟨congrArg Nat.succ prior.1,prior.2⟩

theorem spec_stop (nodes : Nat) (p : Config) (k : Kernel) (engine : Engine D)
    (handler : Handler S) (d : D) (c : Control Row) (emitted : Nat) (s : S) (xs : List Input) :
    Stops (spec nodes p k engine handler d c emitted s) xs := by
  induction xs generalizing d c emitted s with
  | nil => exact fun _ _ ne => False.elim (ne rfl)
  | cons x xs ih =>
    cases hx : load nodes p.width c.index x with
    | inl f =>
      refine immediate (r:=⟨s,⟨1,[],.inl f⟩⟩) ?_ rfl
      intro tail
      simp only [spec,hx]
    | inr row =>
      cases hy : policy k p.mask c.user c.last row with
      | inl code =>
        refine immediate (r:=⟨s,⟨1,[],.inl (code,c.index)⟩⟩) ?_ rfl
        intro tail
        simp only [spec,hx,hy]
      | inr ans =>
        cases ans with
        | none =>
          refine further (calls:=[]) ?_ ?_ (ih d c.skip emitted s)
          · intro tail
            simp only [spec,hx,hy]
          · simp [spec,finish,Control.skip]
        | some pair =>
          obtain ⟨e,u⟩ := pair
          let a : Entry := ⟨c.index,e,(engine d e).2⟩
          let call := signal p.view handler s a
          let calls := if p.view < 2 then [a] else []
          cases fault : (signal p.view handler s ⟨c.index,e,(engine d e).2⟩).2 with
          | some f =>
            refine immediate (r:=prepend calls ⟨call.1,⟨0,[],.inl f⟩⟩) ?_ rfl
            intro tail
            simp only [spec,hx,hy,fault,calls,call,a]
          | none =>
            refine further (calls:=calls) ?_ ?_
              (ih (engine d e).1 (c.receive u (engine d e).2) (emitted+1) call.1)
            · intro tail
              simp only [spec,hx,hy,fault,calls,call,a]
            · simp [spec,finish,Control.receive]

variable {q : Zyme.Packet} {p : Config} {base : Engine D} {fast : Engine T}
variable {handler : Handler S} {d : D} {seed : Row} {s : S}

def DecisiveMatch (q : Zyme.Packet) (p : Config) (engine : Engine D) (handler : Handler S)
    (d : D) (seed : Row) (s : S) (xs : List Input) (r : Report S) :=
  let cert := fun k => Decisive (spec q.code.length p k engine handler d ⟨seed,[],0⟩ 0 s) xs r
  cert (job q) ∧ cert (Zyme.invoke q) ∧ cert (Zyme.meaning q)

theorem cut (ok : Matches q p base handler d seed s xs r) (bad : r.trace.verdict = .inl f)
    (ne : xs ≠ []) : DecisiveMatch q p base handler d seed s xs r := by
  have cert (k : Kernel) (eq : spec q.code.length p k base handler d ⟨seed,[],0⟩ 0 s xs = r) :
      Decisive (spec q.code.length p k base handler d ⟨seed,[],0⟩ 0 s) xs r := by
    subst r
    exact spec_stop _ _ _ _ _ _ _ _ _ _ f bad ne
  exact ⟨cert _ ok.1,cert _ ok.2.1,cert _ ok.2.2⟩

theorem compiled_stop {R : D → T → Prop} {allowed : Event → Prop} {t : T}
    (valid : Zyme.check q = some ()) (config : p.valid q seed)
    (sim : Simulates R allowed base fast) (scope : Scope p.mask allowed)
    (fixed : Fixed base p.reply) (handler : Handler S) (rel : R d t) (s : S)
    (xs : List Input) : Stops (execute q p fast handler t seed s) xs := by
  have eq : execute q p fast handler t seed s =
      spec q.code.length p (Zyme.meaning q) base handler d ⟨seed,[],0⟩ 0 s :=
    funext fun ys => (compiled valid config sim scope fixed handler rel s ys).2.2.symm
  rw [eq]
  exact spec_stop _ _ _ _ _ _ _ _ _ _

theorem replay_fault (cert : Decisive run xs r) (bad : r.trace.verdict = .inl f)
    (n : Nat) (pos : 0 < n) :
    (run (xs.take n)).trace.verdict = .inl f ↔ r.trace.pulls ≤ n := by
  constructor
  · intro fail
    apply Nat.le_of_not_lt
    intro h
    obtain ⟨_,found⟩ := (cert.least n pos h).2
    rw [found] at fail
    contradiction
  · intro le
    have same := cert.stable ((xs.take n).drop r.trace.pulls)
    have head : (xs.take n).take r.trace.pulls = xs.take r.trace.pulls := by
      simp [List.take_take,Nat.min_eq_left le]
    rw [← head,List.take_append_drop] at same
    rw [same,bad]

theorem empty_fault (nodes : Nat) (p : Config) (k : Kernel) (engine : Engine D)
    (handler : Handler S) (d : D) (seed : Row) (s : S) :
    let run := spec nodes p k engine handler d ⟨seed,[],0⟩ 0 s
    (run []).trace.verdict = .inl (4,0) ∧
      ¬ ∀ tail, run ([].take (run []).trace.pulls ++ tail) = run [] := by
  refine ⟨rfl,?_⟩
  intro h
  have bad := congrArg (fun r => r.trace.pulls) (h [.inl (88,72)])
  by_cases limit : 16777216 < nodes <;> simp [spec,load,limit] at bad

end Adaptive.Feedback

open Adaptive

run_cmd Rewards.audit [``Feedback.immediate,``Feedback.further,``Feedback.spec_stop,
  ``Feedback.cut,``Feedback.compiled_stop,``Feedback.replay_fault,``Feedback.empty_fault]
