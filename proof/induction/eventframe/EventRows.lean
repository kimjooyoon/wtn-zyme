import EventMatrix

namespace EventFrame

open Lanes (Rows Values lookup job dag plan)
open Zyme (Packet)
open Book (Event)

def emit (k : Lanes.Stream) (xs : Rows) :=
  (xs.map lookup).mapM (fun x => (k x).bind event)

structure Generated (p : Packet) (xs : Rows) (es : List Event) : Prop where
  budget : Admitted p xs.length
  width : uniform p.arity xs
  count : es.length = xs.length
  frame : Book.admissible es = true
  source : emit (job p) xs = some es
  compiled : emit (Zyme.invoke p) xs = some es
  graph : emit (dag (plan p)) xs = some es

variable {p : Packet} {b : Blocks} {n : Nat} {xs : List Zyme.Inputs}
  {ys : List Values} {es : List Event} {k : Lanes.Stream}

theorem all_typed (cert : Zyme.check p = some ()) (pass : gate p n = none)
    (ok : xs.mapM (dag (plan p)) = some ys) :
    ∃ es, ys.mapM event = some es := by
  induction xs generalizing ys with
  | nil => cases ok; exact ⟨[],rfl⟩
  | cons x xs ih =>
    rw [List.mapM_cons] at ok
    obtain ⟨y,head,more⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨zs,rest,eq⟩ := Option.bind_eq_some_iff.mp more
    cases eq
    obtain ⟨e,h⟩ := typed cert pass head
    obtain ⟨out,all⟩ := ih rest
    exact ⟨e::out,by simp [List.mapM_cons,h,all]⟩

theorem ordered (values : xs.mapM k = some ys) (events : ys.mapM event = some es) :
    xs.mapM (fun x => (k x).bind event) = some es ∧ es.length = xs.length ∧
      es.all Book.Event.fits = true := by
  induction xs generalizing ys es with
  | nil => cases values; cases events; exact ⟨rfl,rfl,rfl⟩
  | cons x xs ih =>
    rw [List.mapM_cons] at values
    obtain ⟨y,head,more⟩ := Option.bind_eq_some_iff.mp values
    obtain ⟨zs,rest,eq⟩ := Option.bind_eq_some_iff.mp more
    cases eq
    rw [List.mapM_cons] at events
    obtain ⟨e,h,tail⟩ := Option.bind_eq_some_iff.mp events
    obtain ⟨out,all,done⟩ := Option.bind_eq_some_iff.mp tail
    cases done
    obtain ⟨ok,size,safe⟩ := ih rest all
    simp [List.mapM_cons,head,h,ok,size,fits h,safe]

theorem ready (cert : Zyme.check p = some ()) (good : b.full)
    (result : execute p b = .inr es) : Generated p b.rows es := by
  have ok := (translated good p).symm
  rw [result] at ok
  change reference p (dag (plan p)) b.rows = .inr es at ok
  unfold reference checks at ok
  split at ok
  · contradiction
  rename_i pass
  split at ok
  · contradiction
  rename_i width
  cases run : Lanes.retire (dag (plan p)) 0 (b.rows.map lookup) with
  | mk vs fault =>
    rw [run] at ok
    cases fault with
    | some => contradiction
    | none =>
      obtain ⟨out,h⟩ := all_typed cert pass (Lanes.retire_ok.mp run)
      simp only [close,h,Sum.inr.injEq] at ok
      subst out
      obtain ⟨meaning,len,safe⟩ := ordered (Lanes.retire_ok.mp run) h
      have count : es.length = b.rows.length := len.trans (List.length_map lookup)
      have room := admission.mp pass
      have range : 1 ≤ es.length ∧ es.length ≤ Book.limit := count.symm ▸ ⟨room.2.1,room.2.2.1⟩
      obtain ⟨src,bytes⟩ := Lanes.implemented cert (Lanes.valid cert).parsed
      exact ⟨room,exact_width.mp width,count,by simp [Book.admissible,range,safe],
        by rw [src]; exact meaning,by rw [bytes]; exact meaning,meaning⟩

def NodeFault (p : Packet) (i : Nat) :=
  ∃ pre a tail u, plan p = pre ++ a::tail ∧ pre.length = i ∧
    pre.foldlM (Zyme.node (Zyme.strict (lookup []))) {} = some u ∧
    Zyme.node (Zyme.strict (lookup [])) u a = none

def RowFault (k : Lanes.Stream) (rs : Rows) (i : Nat) :=
  ∃ pre x tail ys, rs.map lookup = pre ++ x::tail ∧ pre.length = i ∧
    pre.mapM k = some ys ∧ k x = none

theorem scalar_fault {err : Fault} (cert : Zyme.check p = some ()) (pass : gate p n = none)
    (fail : fill p n = .inl err) : ∃ i, err = (7,i) ∧ NodeFault p i := by
  unfold fill at fail
  cases h : AffineDAG.indexed (lookup []) 0 {} (plan p) with
  | error i =>
    rw [h] at fail
    cases fail
    obtain ⟨pre,a,tail,u,eq,len,early,late⟩ := AffineDAG.located h
    exact ⟨i,rfl,pre,a,tail,u,eq,by simpa using len,early,late⟩
  | ok t =>
    have good : dag (plan p) (lookup []) = some t.outputs.reverse := by
      change Option.map (fun u : Zyme.State UInt64 => u.outputs.reverse)
        ((plan p).foldlM (Zyme.node (Zyme.strict (lookup []))) {}) = _
      rw [← AffineDAG.forget _ _ 0,h]
      rfl
    obtain ⟨e,row⟩ := typed cert pass good
    simp [h,close,broadcast row n] at fail

theorem batch_fault {err : Fault} {rs : Rows}
    (cert : Zyme.check p = some ()) (pass : gate p rs.length = none)
    (fail : close (Lanes.retire (dag (plan p)) 0 (rs.map lookup)) = .inl err) :
    ∃ i, err = (7,i) ∧ RowFault (job p) rs i ∧ RowFault (Zyme.invoke p) rs i := by
  cases run : Lanes.retire (dag (plan p)) 0 (rs.map lookup) with
  | mk vs fault =>
    rw [run] at fail
    cases fault with
    | none =>
      obtain ⟨_,all⟩ := all_typed cert pass (Lanes.retire_ok.mp run)
      simp [close,all] at fail
    | some i =>
      cases fail
      obtain ⟨pre,x,tail,rows,ok,bad,len⟩ := Lanes.retire_fault.mp run
      obtain ⟨src,bytes⟩ := Lanes.implemented cert (Lanes.valid cert).parsed
      rw [src,bytes]
      have hit : RowFault (dag (plan p)) rs i :=
        ⟨pre,x,tail,vs,rows,by simpa using len.symm,ok,bad⟩
      exact ⟨i,rfl,hit,hit⟩

theorem fault {err : Fault} (cert : Zyme.check p = some ()) (good : b.full)
    (pass : gate p b.rows.length = none) (arity : uniform p.arity b.rows)
    (fail : execute p b = .inl err) :
    ∃ i, err = (7,i) ∧
      ((p.arity = 0 ∧ NodeFault p i) ∨
       (p.arity ≠ 0 ∧ RowFault (job p) b.rows i ∧ RowFault (Zyme.invoke p) b.rows i)) := by
  simp only [execute,checks,pass,exact_width.mpr arity,body] at fail
  split at fail
  · rename_i zero
    obtain ⟨i,eq,h⟩ := scalar_fault cert pass fail
    exact ⟨i,eq,.inl ⟨zero,h⟩⟩
  · rename_i pos
    rw [batch_eq good] at fail
    obtain ⟨i,eq,h⟩ := batch_fault cert pass fail
    exact ⟨i,eq,.inr ⟨pos,h⟩⟩

end EventFrame
