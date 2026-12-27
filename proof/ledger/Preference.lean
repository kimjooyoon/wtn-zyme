namespace ClaimPreference

structure Window where
  median : Nat
  tail : Nat
  peak : Nat
  image : Nat

def fits (base v : Window) (size : Nat) : Prop :=
  100*v.median ≤ 97*base.median ∧ 100*v.tail ≤ 103*base.tail ∧
  100*v.peak ≤ 103*base.peak ∧ 100*v.image ≤ size*base.image

abbrev Pair := Bool → Window

variable (left right fresh session : Pair)

def qualifies (candidate : Pair) : Prop :=
  ∀ i, fits (left i) (candidate i) 97 ∧ fits (right i) (candidate i) 97

def prefer (a b d : Bool) : Nat :=
  if b && (!a || d) then 727 else if a then 717 else 0

variable {a b d canA canB : Bool}

theorem chosen_session (ok : prefer a b d = 727)
    (hb : b ↔ canB ∧ qualifies left right session)
    (hd : d ↔ ∀ i, fits (fresh i) (session i) 100) :
    canB ∧ qualifies left right session ∧ (a → ∀ i, fits (fresh i) (session i) 100) := by
  have h : b ∧ (a → d) := by
    cases a <;> cases b <;> cases d <;> simp_all [prefer]
  exact ⟨(hb.mp h.1).1,(hb.mp h.1).2,fun x => hd.mp (h.2 x)⟩

theorem chosen_fresh (ok : prefer a b d = 717)
    (ha : a ↔ canA ∧ qualifies left right fresh) :
    canA ∧ qualifies left right fresh ∧ (b → d = false) := by
  have h : a ∧ (b → d = false) := by
    cases a <;> cases b <;> cases d <;> simp_all [prefer]
  exact ⟨(ha.mp h.1).1,(ha.mp h.1).2,h.2⟩

theorem fallback : prefer a b d = 0 ↔ a = false ∧ b = false := by
  cases a <;> cases b <;> cases d <;> decide

theorem rejects_slow_reference {candidate : Pair} (ok : qualifies left right candidate)
    (i : Bool) : 100*(candidate i).median ≤ 97*min (left i).median (right i).median := by
  have l := (ok i).1.1
  have r := (ok i).2.1
  omega

end ClaimPreference
