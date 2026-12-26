import Assets

namespace Book

def credit (e : Event) := e.op = 2 ∨ e.op = 3
def accepts (e : Event) := decide (e.who < limit ∧ e.arg = 0 ∧ 0 < e.n ∧ e.n ≤ cap)
def advance (t : Nat) (e : Event) := if accepts e then t + e.n else t
def total (s : State) := assets s .free + assets s .earned
def quiet (s : State) :=
  s.claims = {} ∧ s.fees = {} ∧ s.withdrawn = 0

theorem check_credit (s : State) {e : Event} (h : credit e) :
    allowed s e = accepts e := by
  apply Bool.eq_iff_iff.mpr
  rcases h with h|h <;> simp [allowed, h, accepts] <;> unfold limit <;> omega

theorem quiet_step {s : State} {e : Event} (h : credit e) (q : quiet s) :
    quiet (after s e) := by
  unfold after step
  split
  · rcases h with h|h <;> simpa [commit, h, quiet, State.put] using q
  · exact q

theorem total_step (s : State) {e : Event} (h : credit e) :
    total (after s e) = advance (total s) e := by
  unfold total advance
  rw [conservation, conservation]
  simp only [received, failed_iff, check_credit s h]
  rcases h with h|h <;> cases x : accepts e <;> simp [influx, h] <;> omega

def auditRow (s : State) (ok : Bool) : Row :=
  let a := liquid s .free + liquid s .earned
  let b := escrow s .free + escrow s .earned
  [ok.toNat, total s, a, b, s.fees.total, 0, s.withdrawn,
    (decide (a + b + s.fees.total + s.withdrawn = total s)).toNat]

def observed (t : Nat) (ok : Bool) : Row := [ok.toNat,t,t,0,0,0,0,1]

theorem escrow_blank {s : State} (hc : s.claims = {}) (k : Kind) : escrow s k = 0 := by
  have eq : (fun i => (s.claim i).reward.part k) = (fun _ => 0) := by
    funext i
    unfold State.claim
    rw [hc]
    cases k <;> rfl
  rw [escrow, eq, sum_zero]

theorem reduce_sum (a b : Nat) (p : Coins) (w : Nat) (k : Kind) (hb : b = 0)
    (hp : p = {}) (hw : w = 0) :
    a + b + p.part k + (if k = .earned then w else 0) = a := by
  subst b p w
  cases k <;> rfl

theorem reduce_add {a b c d : Nat} (h : a = c) (g : b = d) : a + b = c + d := by
  rw [h,g]

theorem total_blank {s : State} (q : quiet s) :
    total s = liquid s .free + liquid s .earned := by
  have hh (k : Kind) : assets s k = liquid s k :=
    reduce_sum (liquid s k) (escrow s k) s.fees s.withdrawn k (escrow_blank q.1 k) q.2.1 q.2.2
  exact @reduce_add (assets s .free) (assets s .earned) (liquid s .free)
    (liquid s .earned) (hh .free) (hh .earned)

theorem simple_row (t : Nat) (ok : Bool) :
    [ok.toNat,t,t,0+0,({} : Coins).total,0,0,
      (decide (t + (0+0) + ({} : Coins).total + 0 = t)).toNat] = observed t ok := by
  simp [Coins.total, observed]

theorem project_row (s : State) (ok : Bool) (q : quiet s) :
    auditRow s ok = observed (total s) ok := by
  obtain ⟨hc,hf,hw⟩ := q
  have eq := total_blank (s:=s) ⟨hc,hf,hw⟩
  simp only [auditRow, escrow_blank hc, hf, hw, eq]
  exact simple_row _ _

def auditing (s : State) : List Event → List Row
  | [] => []
  | e :: es => auditRow (after s e) (allowed s e) :: auditing (after s e) es

def projected (t : Nat) : List Event → List Row
  | [] => []
  | e :: es => observed (advance t e) (accepts e) :: projected (advance t e) es

theorem projection (s : State) (es : List Event) (q : quiet s) (h : ∀ e ∈ es, credit e) :
    auditing s es = projected (total s) es := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    simp only [List.forall_mem_cons] at h
    have w := quiet_step h.1 q
    rw [auditing, projected, project_row _ _ w, ih _ w h.2, total_step _ h.1, check_credit _ h.1]

theorem projection_empty (es : List Event) (h : ∀ e ∈ es, credit e) :
    auditing {} es = projected 0 es := by
  rw [projection _ _ ⟨rfl,rfl,rfl⟩ h, total, assets_empty, assets_empty]

end Book
