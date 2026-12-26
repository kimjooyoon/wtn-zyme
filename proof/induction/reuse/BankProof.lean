import Registers
import LaneProof

namespace Reuse

open Zyme (Node State Symbol Algebra)

variable {α : Type} {p : Policy} {i : Nat} {s : Pool} {ns : List Node}
  {v : State α} {w u : State Symbol} {b : Bank α} {t : Zyme.Table}

def resume (m : Algebra α) (img : Image) (b : Bank α) (ys : Values α) :=
  execute m img.code (preload m img.code b) ys

theorem simulate (m : Algebra α) (h : Ready p i s ns)
    (pass : ns.foldlM (Zyme.node (Zyme.symbolic t)) w = some u) (r : Rel p i s v w b) :
    resume m (build p i s ns) b v.outputs =
      (ns.foldlM (Zyme.node m) v).map (fun q => q.outputs.reverse) := by
  induction ns generalizing i s v w b with
  | nil => rfl
  | cons n ns ih =>
    rw [List.foldlM_cons] at pass ⊢
    obtain ⟨q,first,more⟩ := Option.bind_eq_some_iff.mp pass
    have ready := step h
    cases n with
    | lit x =>
      cases first
      exact ih ready more (push h rfl r .num (m.lit x) (.lit x) v.checks w.checks)
    | slot x =>
      cases first
      exact ih ready more (push h rfl r .num (m.slot x) (.slot x) v.checks w.checks)
    | root ty k =>
      obtain ⟨a,read,out⟩ := Option.bind_eq_some_iff.mp first
      have live := active h k (by simp [refs])
      have got := r.agree k live a read
      have before := untouched ready m (s.pos k) (h.pool.alloc k live).1 b
      unfold Zyme.output at out
      split at out
      · rename_i same
        cases out
        let z := (ty,b (s.pos k))
        have extend : Rel p i s {v with outputs := z :: v.outputs}
            {w with outputs := a :: w.outputs} b := ⟨r.left,r.right,r.agree⟩
        have rest := ih ready more extend
        simp only [Zyme.node,got,Zyme.output,Option.bind_eq_bind,Option.bind_some,
          same,ite_true]
        let code := (build p i s ns).code
        change execute m code (preload m code b) ((ty,preload m code b (s.pos k))::v.outputs) = _
        change preload m code b (s.pos k) = _ at before
        rw [before]
        exact rest
      · contradiction
    | bin op x y =>
      obtain ⟨hx,hy⟩ := operands op x y
      have lx := active h _ hx
      have ly := active h _ hy
      simp only [Zyme.node,Option.bind_eq_bind,Option.bind_eq_some_iff] at first
      obtain ⟨a,rx,c,ry,finish⟩ := first
      have ax := r.agree x lx a rx
      have ay := r.agree y ly c ry
      let n := Node.bin op x y
      let code := (build p (i+1) (advance p i s n) ns).code
      let d := (emit s n).dst
      have high : p.fixed ≤ d := (draw h).range.1
      have left : preload m code b (s.pos x) = b (s.pos x) :=
        untouched h m _ (h.pool.alloc x lx).1 b
      have right : preload m code b (s.pos y) = b (s.pos y) :=
        untouched h m _ (h.pool.alloc y ly).1 b
      unfold Zyme.binary at finish
      split at finish
      · rename_i same
        obtain ⟨a',_,eq⟩ := Option.bind_eq_some_iff.mp finish
        cases eq
        change (m.bin op (preload m code b (s.pos x)) (preload m code b (s.pos y))).bind
          (fun z => execute m code (Layout.write (preload m code b) d z) v.outputs) = _
        rw [left,right]
        simp only [Zyme.node,ax,ay,Zyme.binary,same,ite_true,Option.bind_eq_bind,
          Option.bind_some]
        cases val : m.bin op (b (s.pos x)) (b (s.pos y)) with
        | none => rfl
        | some z =>
          have delay : Layout.write (preload m code b) d z = preload m code (Layout.write b d z) :=
            delayed ready m _ high z b
          simp only [Option.bind_some,delay]
          exact ih ready more (push h rfl r op.output z a' (z::v.checks) (a'::w.checks))
      · contradiction

def Accepted (ns : List Node) :=
  ∃ t w, ns.foldlM (Zyme.node (Zyme.symbolic t)) {} = some w

theorem prepared (pass : Accepted ns) : ordered 0 ns = true := by
  obtain ⟨_,_,ok⟩ := pass
  exact backward ok

theorem equality (pass : Accepted ns) (m : Algebra α) (b : Bank α) :
    run m (layout ns) b =
      (ns.foldlM (Zyme.node m) {}).map (fun q => q.outputs.reverse) := by
  obtain ⟨t,w,ok⟩ := pass
  exact simulate m (init (backward ok)) ok
    (b := b) (v := {}) ⟨rfl,rfl,fun _ hk => (Nat.not_lt_zero _ hk.1).elim⟩

theorem accepted {q : Zyme.Packet} (ok : Zyme.check q = some ()) :
    Accepted (Lanes.plan q) := by
  simp [Zyme.check,Option.bind_eq_some_iff,guard] at ok
  obtain ⟨_,_,_,_,_,hp,t,_,_,_,_,_,_,valid⟩ := ok
  simp [Zyme.validate,Option.bind_eq_some_iff,guard] at valid
  obtain ⟨_,_,_,_,_,w,hw,_⟩ := valid
  simp only [Lanes.plan,hp,Option.getD_some]
  exact ⟨t,w,hw⟩

end Reuse
