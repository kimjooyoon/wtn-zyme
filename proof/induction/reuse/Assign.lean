import Pool

namespace Reuse

open Zyme (Node)

def writes : Node → Bool
  | .root .. => false
  | _ => true

def rename (f : Nat → Nat) : Node → Node
  | .bin op x y => .bin op (f x) (f y)
  | .root t k => .root t (f k)
  | n => n

structure Word where
  dst : Nat
  node : Node
  deriving DecidableEq

def emit (s : Pool) (n : Node) : Word :=
  ⟨if writes n then (take s (constant n)).1 else 0,rename s.pos n⟩

def advance (p : Policy) (i : Nat) (s : Pool) (n : Node) : Pool :=
  if writes n then
    let r := take s (constant n)
    put p i s (refs n) r.1 r.2
  else s

structure Image where
  count : Nat
  code : List Word
  deriving DecidableEq

def build (p : Policy) (i : Nat) (s : Pool) : List Node → Image
  | [] => ⟨s.count,[]⟩
  | n :: ns =>
    let rem := build p (Zyme.next i n) (advance p i s n) ns
    ⟨rem.count,emit s n :: rem.code⟩

def layout (ns : List Node) := build (policy ns) 0 (initial (policy ns)) ns

structure Ready (p : Policy) (i : Nat) (s : Pool) (ns : List Node) : Prop where
  pool : Sound p i s
  bases : s.used + amount ns = p.fixed
  order : ordered i ns = true
  last : ∀ k, endAt i ns k ≤ p.last k

variable {p : Policy} {i : Nat} {s : Pool} {n : Node} {ns : List Node}

theorem init (h : ordered 0 ns = true) :
    Ready (policy ns) 0 (initial (policy ns)) ns :=
  ⟨start _,Nat.zero_add _,h,fun _ => Nat.le_refl _⟩

theorem active (h : Ready p i s (n::ns)) : ∀ k ∈ refs n, Live p i k := by
  intro k hk
  have prev := List.all_eq_true.mp (Bool.and_eq_true_iff.mp h.order).1 k hk
  have last := h.last k
  simp only [endAt,hk,ite_true] at last
  exact ⟨of_decide_eq_true prev,Nat.le_trans (Nat.le_max_left _ _) last⟩

theorem draw (h : Ready p i s (n::ns)) :
    Draw p i s (constant n) (take s (constant n)).1 (take s (constant n)).2 := by
  apply take_ok h.pool
  have eq := h.bases
  rw [amount] at eq
  omega

theorem step (h : Ready p i s (n::ns)) :
    Ready p (Zyme.next i n) (advance p i s n) ns := by
  have eq := h.bases
  rw [amount] at eq
  have r := draw h
  refine ⟨?_,?_,(Bool.and_eq_true_iff.mp h.order).2,?_⟩
  · by_cases wr : writes n = true
    · have next : Zyme.next i n = i+1 := by cases n <;> simp_all [writes,Zyme.next]
      rw [advance,ite_eq_left wr,next]
      exact put_ok h.pool r (refs_unique n) (active h)
    · have next : Zyme.next i n = i := by cases n <;> simp_all [writes,Zyme.next]
      rw [advance,ite_eq_right wr,next]
      exact h.pool
  · rw [advance]
    split
    · simp only [put,r.next,Nat.add_assoc]
      exact eq
    · cases n <;> simp_all [writes,constant]
  · intro k
    have a := h.last k
    rw [endAt] at a
    exact Nat.le_trans (Nat.le_max_right _ _) a

theorem growth (h : Ready p i s (n::ns)) : s.count ≤ (advance p i s n).count := by
  rw [advance]
  split
  · exact (draw h).grows
  · exact Nat.le_refl _

theorem fresh (h : Ready p i s (n::ns)) (wr : writes n = true) {k : Nat}
    (hk : Live p i k) : s.pos k ≠ (emit s n).dst := by
  simp only [emit,wr,ite_true]
  exact (draw h).fresh k hk

theorem previous (wr : writes n = true) {k : Nat} (lt : k < i) :
    (advance p i s n).pos k = s.pos k := by
  rw [advance,ite_eq_left wr]
  exact old _ lt

theorem stored (wr : writes n = true) :
    (advance p i s n).pos i = (emit s n).dst := by
  simp only [advance,emit,wr,ite_true,current]

def Fits (size : Nat) (w : Word) : Prop :=
  match w.node with
  | .root _ k => k < size
  | .bin _ x y => w.dst < size ∧ x < size ∧ y < size ∧ x ≠ w.dst ∧ y ≠ w.dst
  | _ => w.dst < size

theorem sized (h : Ready p i s (n::ns)) {size : Nat}
    (cap : (advance p i s n).count ≤ size) : Fits size (emit s n) := by
  have read : ∀ k ∈ refs n, s.pos k < size :=
    fun k hk => Nat.lt_of_lt_of_le (h.pool.alloc k (active h k hk)).2
      (Nat.le_trans (growth h) cap)
  have write : writes n = true → (emit s n).dst < size := by
    intro wr
    apply Nat.lt_of_lt_of_le _ cap
    simp only [emit,advance,wr,ite_true,put]
    exact (draw h).range.2
  cases n with
  | root t k => exact read k (by simp [refs])
  | slot | lit => exact write rfl
  | bin op a b =>
    obtain ⟨ha,hb⟩ := operands op a b
    exact ⟨write rfl,read a ha,read b hb,fresh h rfl (active h _ ha),fresh h rfl (active h _ hb)⟩

theorem bounded (h : Ready p i s ns) :
    s.count ≤ (build p i s ns).count ∧
    (build p i s ns).count ≤ ns.foldl Zyme.next i ∧
    ∀ w ∈ (build p i s ns).code, Fits (build p i s ns).count w := by
  induction ns generalizing i s with
  | nil =>
    have b := h.pool.budget
    have a := h.bases
    simp only [amount] at a
    simp only [build,List.foldl_nil,List.not_mem_nil,false_implies,implies_true,and_true]
    omega
  | cons n ns ih =>
    obtain ⟨lo,hi,ok⟩ := ih (step h)
    simp only [build,List.foldl_cons,List.forall_mem_cons]
    exact ⟨Nat.le_trans (growth h) lo,hi,sized h lo,ok⟩

theorem addresses (h : ordered 0 ns = true) (max : ns.foldl Zyme.next 0 ≤ 65536) :
    (layout ns).count ≤ 65536 ∧ ∀ w ∈ (layout ns).code, Fits (layout ns).count w := by
  obtain ⟨_,hi,ok⟩ := bounded (init h)
  exact ⟨Nat.le_trans hi max,ok⟩

theorem split_index {dst k size : Nat} (d : dst < size) (x : k < size) (ne : k ≠ dst) :
    (k < dst ∧ k < size) ∨ (dst < k ∧ k-dst-1 < size-dst-1 ∧ dst+1+(k-dst-1) = k) := by
  omega

end Reuse
