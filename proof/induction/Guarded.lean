import Simulation

namespace Adaptive

open Book

abbrev Policy (U I : Type) := U → Row → I → Nat ⊕ Option (Event × U)
abbrev Fault := Nat × Nat

variable {D T U I : Type}

def drive (engine : Engine D) (p : Policy U I) (d : D) (c : Control U) :
    List I → Fault ⊕ Result D U
  | [] => .inr ⟨d,c,[]⟩
  | i :: xs =>
    match p c.user c.last i with
    | .inl code => .inl (code,c.index)
    | .inr none => drive engine p d c.skip xs
    | .inr (some (e,u)) =>
      let r := engine d e
      let tail := drive engine p r.1 (c.receive u r.2) xs
      tail.map id fun t => {t with log := ⟨c.index,e,r.2⟩ :: t.log}

def eraseFault (p : Policy U I) : Program U I := fun u last i =>
  match p u last i with
  | .inl _ => none
  | .inr d => d

theorem complete {engine : Engine D} {p : Policy U I} {d : D} {c : Control U}
    {xs : List I} {t : Result D U} (h : drive engine p d c xs = .inr t) :
    execute engine (eraseFault p) d c xs = t := by
  induction xs generalizing d c t with
  | nil => exact Sum.inr.inj h
  | cons x xs ih =>
    cases w : p c.user c.last x with
    | inl code => simp [drive,w] at h
    | inr choice =>
      cases choice with
      | none =>
        simp only [drive,w] at h
        simpa only [execute,eraseFault,w] using ih h
      | some pair =>
        obtain ⟨e,u⟩ := pair
        simp only [drive,w] at h
        cases tail : drive engine p (engine d e).1 (c.receive u (engine d e).2) xs with
        | inl code => simp [tail] at h
        | inr r =>
          rw [tail,Sum.map_inr] at h
          simp only [execute,eraseFault,w,ih tail]
          exact Sum.inr.inj h

theorem drive_replay {p : Policy U I} {s : State} {c : Control U} {xs : List I}
    {t : Result State U} (h : drive step p s c xs = .inr t) :
    run s (events t.log) = (t.ledger,receipts t.log) ∧
    run s (writes t.log) = (t.ledger,written t.log) := by
  rw [← complete h]
  exact ⟨recorded _ _ _ _,replay _ _ _ _⟩

def observe (z : Fault ⊕ Result D U) : Fault ⊕ (Control U × List Entry) :=
  z.map id fun t => (t.control,t.log)

def Restricted (p : Policy U I) (allowedEvent : Event → Prop) :=
  ∀ u last x e v, p u last x = .inr (some (e,v)) → allowedEvent e

theorem observed {R : D → T → Prop} {permitted : Event → Prop}
    {base : Engine D} {fast : Engine T} (sim : Simulates R permitted base fast)
    {p : Policy U I} (scope : Restricted p permitted)
    {d : D} {t : T} (rel : R d t) (c : Control U) (xs : List I) :
    observe (drive base p d c xs) = observe (drive fast p t c xs) := by
  induction xs generalizing d t c with
  | nil => rfl
  | cons x xs ih =>
    cases h : p c.user c.last x with
    | inl code => simp [drive,h,observe]
    | inr choice =>
      cases choice with
      | none => simpa only [drive,h] using ih rel c.skip
      | some pair =>
        obtain ⟨e,u⟩ := pair
        obtain ⟨next,eq⟩ := sim d t e rel (scope _ _ _ _ _ h)
        have same := ih next (c.receive u (base d e).2)
        simp only [drive,h,← eq]
        cases l : drive base p (base d e).1 (c.receive u (base d e).2) xs <;>
          cases r : drive fast p (fast t e).1 (c.receive u (base d e).2) xs <;>
          simp [observe,l,r] at same ⊢ <;> simp [same]

theorem compact_observed (p : Policy U I) (s : State) (c : Control U) (xs : List I) :
    observe (drive step p s c xs) = observe (drive compact p s c xs) :=
  observed compact_sim (by unfold Restricted; intros; trivial)
    ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ _ _

theorem projection_observed {p : Policy U I} (mask : Restricted p credit)
    (c : Control U) (xs : List I) :
    observe (drive audited p {} c xs) = observe (drive projected p 0 c xs) :=
  observed credit_sim mask
    ⟨⟨rfl,rfl,rfl⟩, by rw [total, assets_empty, assets_empty]⟩ _ _

end Adaptive
