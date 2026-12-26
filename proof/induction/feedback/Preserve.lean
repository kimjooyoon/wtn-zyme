import Stream

namespace Adaptive.Feedback

open Book

def Fixed (engine : Engine D) (n : Nat) := ∀ d e, (engine d e).2.length = n

variable {D T S : Type} {R : D → T → Prop} {allowed : Event → Prop}
variable {base : Engine D} {fast : Engine T} {q : Zyme.Packet} {p : Config}

theorem buffer_size {seed : Row} (config : p.valid q seed) {buf input : Row} {c : Control Row}
    (ready : Ready p.width p.reply c buf) (size : input.length = p.width) :
    input.length + c.user.length + c.last.length ≤ capacity ∧
    ((fill buf input c.user c.last).take q.arity).length = q.arity := by
  have length := (refreshed ready size).2.2.2.2.1
  rw [List.length_take,length]
  obtain ⟨_,hw,hs,_,_,_,ha,_⟩ := config
  obtain ⟨_,hu,hr,hl,_,_⟩ := ready
  unfold capacity
  exact ⟨by omega,Nat.min_eq_left (by omega)⟩

theorem preservation (valid : Zyme.check q = some ())
    (sim : Simulates R allowed base fast) (scope : Scan.Scope p.mask allowed)
    (fixed : Fixed base p.reply) (handler : Handler S) {d : D} {t : T} (rel : R d t)
    (c : Control Row) (count : Nat) (s : S) (buf : Row) (stack : List Entry)
    (ready : Ready p.width p.reply c buf) (xs : List Scan.Input) :
    loop q p fast handler t c count s buf stack xs =
      surround c.index stack (spec q.code.length p (Zyme.meaning q) base handler d c count s xs) := by
  induction xs generalizing d t c count s buf stack with
  | nil => simp [loop,spec,surround,Scan.attach]
  | cons x xs ih =>
    rw [loop,spec]
    cases hx : load q.code.length p.width c.index x with
    | inl f => simp [surround,Scan.attach]
    | inr row =>
      have size := loaded hx
      have filled := refreshed ready size
      simp only [apply_eq valid ready size p.mask]
      cases out : policy (Zyme.meaning q) p.mask c.user c.last row with
      | inl code => simp [surround,Scan.attach]
      | inr value =>
        cases value with
        | none =>
          simp only [skipped]
          exact ih rel c.skip _ _ _ _ filled
        | some pair =>
          obtain ⟨e,u⟩ := pair
          have gateOk := authorized out
          obtain ⟨next,r⟩ := sim d t e rel (scope e gateOk)
          have saved := updated filled (result_size out) (fixed d e)
          simp only [← r,rollback p.width c buf row u _ size,published]
          cases fault : (signal p.view handler s ⟨c.index,e,(base d e).2⟩).2 with
          | some f => simp [surround,Scan.attach]
          | none => exact ih next _ _ _ _ _ saved

def execute (q : Zyme.Packet) (p : Config) (engine : Engine D) (handler : Handler S)
    (d : D) (seed : Row) (s : S) (xs : List Scan.Input) :=
  loop q p engine handler d ⟨seed,[],0⟩ 0 s blank [] xs

def Matches (q : Zyme.Packet) (p : Config) (engine : Engine D) (handler : Handler S)
    (d : D) (seed : Row) (s : S) (xs : List Scan.Input) (r : Report S) :=
  let run := fun k => spec q.code.length p k engine handler d ⟨seed,[],0⟩ 0 s xs
  run (job q) = r ∧ run (Zyme.invoke q) = r ∧ run (Zyme.meaning q) = r

theorem compiled (valid : Zyme.check q = some ()) {seed : Row} (config : p.valid q seed)
    (sim : Simulates R allowed base fast) (scope : Scan.Scope p.mask allowed)
    (fixed : Fixed base p.reply) (handler : Handler S) {d : D} {t : T} (rel : R d t)
    (s : S) (xs : List Scan.Input) :
    Matches q p base handler d seed s xs (execute q p fast handler t seed s xs) := by
  have reply : p.reply ≤ 11 := by unfold Config.reply; split <;> decide
  have empty := initial config.2.1 config.2.2.1 reply
  have same := preservation valid sim scope fixed handler rel _ 0 s _ [] empty xs
  simp [surround,Scan.attach] at same
  have proof := Zyme.check_sound q valid
  unfold Matches execute
  rw [job_meaning proof,Zyme.implementation proof]
  exact ⟨same.symm,same.symm,same.symm⟩

end Adaptive.Feedback
