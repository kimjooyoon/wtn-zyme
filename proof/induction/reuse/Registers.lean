import Assign
import Validation

namespace Reuse

open Zyme (Node State Ty Symbol Algebra)

abbrev Bank (α : Type) := Nat → α
abbrev Values (α : Type) := List (Ty × α)

variable {α : Type}

def preload (m : Algebra α) : List Word → Bank α → Bank α
  | [], b => b
  | ⟨d,.lit x⟩ :: ws, b => preload m ws (Layout.write b d (m.lit x))
  | ⟨d,.slot x⟩ :: ws, b => preload m ws (Layout.write b d (m.slot x))
  | _ :: ws, b => preload m ws b

def execute (m : Algebra α) : List Word → Bank α → Values α → Option (Values α)
  | [], _, ys => some ys.reverse
  | ⟨d,.bin op x y⟩ :: ws, b, ys => do
    let v ← m.bin op (b x) (b y)
    execute m ws (Layout.write b d v) ys
  | ⟨_,.root ty x⟩ :: ws, b, ys => execute m ws b ((ty,b x)::ys)
  | _ :: ws, b, ys => execute m ws b ys

def run (m : Algebra α) (img : Image) (b : Bank α) :=
  execute m img.code (preload m img.code b) []

variable {p : Policy} {i : Nat} {s : Pool} {n : Node} {ns : List Node}
  {v : State α} {w : State Symbol} {b : Bank α}

theorem untouched (h : Ready p i s ns) (m : Algebra α) (k : Nat)
    (away : k < s.used ∨ p.fixed ≤ k) (b : Bank α) :
    preload m (build p i s ns).code b k = b k := by
  induction ns generalizing i s b with
  | nil => rfl
  | cons n ns ih =>
    have remain := step h
    have next : k < (advance p i s n).used ∨ p.fixed ≤ k := by
      simp only [advance,put]
      split
      · rw [(draw h).next]
        omega
      · exact away
    have sep : constant n = true → k ≠ (emit s n).dst := by
      intro eq
      have room := (draw h).low
      rw [(draw h).next,eq,Bool.toNat_true] at room
      have base : (emit s n).dst = s.used := by cases n <;> first | rfl | contradiction
      omega
    cases n with
    | bin | root => exact ih remain next b
    | lit x =>
      exact Eq.trans (ih remain next (Layout.write b s.used (m.lit x))) (ite_eq_right (sep rfl))
    | slot x =>
      exact Eq.trans (ih remain next (Layout.write b s.used (m.slot x))) (ite_eq_right (sep rfl))

theorem commute (b : Bank α) (k d : Nat) (a x : α) (ne : k ≠ d) :
    Layout.write (Layout.write b k a) d x = Layout.write (Layout.write b d x) k a := by
  funext j
  unfold Layout.write
  split <;> split <;> simp_all

theorem delayed (h : Ready p i s ns) (m : Algebra α) (k : Nat) (high : p.fixed ≤ k)
    (x : α) (b : Bank α) :
    Layout.write (preload m (build p i s ns).code b) k x =
      preload m (build p i s ns).code (Layout.write b k x) := by
  induction ns generalizing i s b with
  | nil => rfl
  | cons n ns ih =>
    have remain := step h
    have sep : constant n = true → k ≠ s.used := by
      intro eq
      have room := (draw h).low
      rw [(draw h).next,eq,Bool.toNat_true] at room
      omega
    cases n with
    | bin | root => exact ih remain b
    | lit u =>
      change Layout.write (preload m _ (Layout.write b s.used (m.lit u))) k x =
        preload m _ (Layout.write (Layout.write b k x) s.used (m.lit u))
      rw [commute _ _ _ _ _ (sep rfl)]
      exact ih remain _
    | slot u =>
      change Layout.write (preload m _ (Layout.write b s.used (m.slot u))) k x =
        preload m _ (Layout.write (Layout.write b k x) s.used (m.slot u))
      rw [commute _ _ _ _ _ (sep rfl)]
      exact ih remain _

structure Rel (p : Policy) (i : Nat) (s : Pool) (v : State α) (w : State Symbol)
    (b : Bank α) : Prop where
  left : v.regs.length = i
  right : w.regs.length = i
  agree : ∀ k, Live p i k → ∀ a, w.regs.reverse[k]? = some a →
    v.regs.reverse[k]? = some (a.1,b (s.pos k))

theorem push (h : Ready p i s (n::ns)) (wr : writes n = true) (r : Rel p i s v w b)
    (ty : Ty) (z : α) (a : Symbol) (lc : List α) (rc : List Symbol) :
    Rel p (i+1) (advance p i s n)
      ⟨(ty,z)::v.regs,v.outputs,lc⟩ ⟨(ty,a)::w.regs,w.outputs,rc⟩
      (Layout.write b (emit s n).dst z) := by
  refine ⟨by simp [r.left],by simp [r.right],?_⟩
  intro k hk u read
  simp only [List.reverse_cons] at read ⊢
  by_cases eq : k = i
  · subst k
    rw [List.getElem?_append_right (by simp [r.right]),List.length_reverse,r.right] at read
    rw [List.getElem?_append_right (by simp [r.left]),List.length_reverse,r.left]
    simp only [Nat.sub_self,List.getElem?_cons_zero,Option.some.injEq] at read
    subst u
    simp [stored wr,Layout.write]
  · have live : Live p i k := by unfold Live at *; omega
    rw [List.getElem?_append_left (by simp [r.right]; exact live.1)] at read
    rw [List.getElem?_append_left (by simp [r.left]; exact live.1),previous wr live.1]
    simp only [Layout.write,ite_eq_right (fresh h wr live)]
    exact r.agree k live u read

theorem references {t : Zyme.Table} {u : State Symbol}
    (pass : Zyme.node (Zyme.symbolic t) w n = some u) :
    ∀ k ∈ refs n, k < w.regs.length := by
  intro k hk
  have range : ∀ j a, w.regs.reverse[j]? = some a → j < w.regs.length := by
    intro j a e
    apply Classical.byContradiction
    intro ge
    rw [List.getElem?_eq_none (by simp; omega)] at e
    contradiction
  cases n with
  | lit | slot => simp [refs] at hk
  | root ty x =>
    obtain ⟨a,hx,_⟩ := Option.bind_eq_some_iff.mp pass
    simp only [refs,List.mem_singleton] at hk
    exact hk ▸ range x a hx
  | bin op x y =>
    simp only [Zyme.node,Option.bind_eq_bind,Option.bind_eq_some_iff] at pass
    obtain ⟨a,hx,c,hy,_⟩ := pass
    have l := range x a hx
    have r := range y c hy
    simp only [refs] at hk
    split at hk <;> simp at hk <;> omega

theorem backward {t : Zyme.Table} {u : State Symbol}
    (pass : ns.foldlM (Zyme.node (Zyme.symbolic t)) w = some u) :
    ordered w.regs.length ns = true := by
  induction ns generalizing w with
  | nil => rfl
  | cons n ns ih =>
    rw [List.foldlM_cons] at pass
    obtain ⟨q,first,rest⟩ := Option.bind_eq_some_iff.mp pass
    rw [ordered,← Zyme.node_height first]
    exact Bool.and_eq_true_iff.mpr ⟨List.all_eq_true.mpr
      (fun k hk => decide_eq_true (references first k hk)),ih rest⟩

end Reuse
