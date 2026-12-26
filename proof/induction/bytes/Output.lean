import Segments

namespace Octets

open Price

abbrev limit := 16777207
def width (mode : Bool) := if mode then 7 else 2
def bounded (ws : List Nat) := ∀ x ∈ ws, x < Grouped.limit
def output (ws : List Nat) := ws.flatMap (field false 8)

def readOutput : Nat → Bytes → Option (List Nat × Bytes)
  | 0, bs => some ([],bs)
  | n+1, bs => do
    let (w,t) ← read false 8 bs
    let (ws,r) ← readOutput n t
    return (w::ws,r)

theorem output_size (ws : List Nat) : (output ws).length = ws.length * 8 := by
  induction ws with
  | nil => rfl
  | cons w ws ih =>
    unfold output at *
    rw [List.flatMap_cons,List.length_append,field_size,ih,List.length_cons]
    omega

theorem output_correct {ws : List Nat} (h : bounded ws) (tail : Bytes) :
    readOutput ws.length (output ws ++ tail) = some (ws,tail) := by
  induction ws with
  | nil => rfl
  | cons w ws ih =>
    have fits : w < 256 ^ 8 := h w (by simp)
    have rest : bounded ws := fun x hx => h x (List.mem_cons_of_mem _ hx)
    have eq : output (w::ws) = field false 8 w ++ output ws := by simp [output]
    rw [eq,List.append_assoc,List.length_cons,readOutput,read_field false fits]
    simp only [Option.bind_eq_bind,Option.bind_some,ih rest]
    rfl

theorem output_injective {xs ys : List Nat} (hx : bounded xs) (hy : bounded ys)
    (eq : output xs = output ys) : xs = ys := by
  have lengths := congrArg List.length eq
  rw [output_size,output_size] at lengths
  have n : xs.length = ys.length := by omega
  have same := output_correct hx []
  rw [n,eq,output_correct hy] at same
  exact (Prod.mk.inj (Option.some.inj same)).1.symm

theorem spend_range {s : Grouped.Pair} {e a : UInt64} {ws : List Nat}
    (h : Grouped.spend s e.toNat a.toNat = some ws) :
    ws.length = 7 ∧ bounded ws := by
  unfold Grouped.spend at h
  split at h
  · rename_i valid
    cases h
    have funds : a.toNat < Grouped.limit := a.toNat_lt_size
    refine ⟨rfl,?_⟩
    intro x hx
    simp only [List.mem_cons,List.not_mem_nil,or_false] at hx
    have one : 1 < Grouped.limit := by decide
    split at hx <;> omega
  · contradiction

def reference (mode : Bool) : Handler := group Grouped.step charge mode

theorem group_range {mode : Bool} {x : Group} {ws : List Nat}
    (h : reference mode x = .ok ws) :
    ws.length = width mode ∧ bounded ws := by
  unfold reference group at h
  cases eq : collect Grouped.step (0,0) x.entries with
  | error => rw [eq] at h; contradiction
  | ok u =>
    have hu := collect_fits (by decide) eq
    rw [eq] at h
    cases mode with
    | false =>
      cases h
      exact ⟨rfl,by simpa [bounded] using (show u.1 < Grouped.limit ∧ u.2 < Grouped.limit from hu)⟩
    | true =>
      simp only [Except.bind,finishGroup,ite_true,charge] at h
      split at h
      · rename_i out valid
        cases h
        exact spend_range valid
      · contradiction

theorem join_ok {a b : Reply} {ws : List Nat} (h : join a b = .ok ws) :
    ∃ xs ys, a = .ok xs ∧ b = .ok ys ∧ ws = xs ++ ys := by
  cases a <;> cases b <;> simp_all [join]

theorem batch_range {mode : Bool} {i : Nat} {xs : List Group} {ws : List Nat}
    (start : i * (width mode * 8) ≤ limit) (h : batch (reference mode) mode i xs = .ok ws) :
    ws.length = xs.length * width mode ∧ bounded ws ∧
    (i+xs.length) * (width mode * 8) ≤ limit := by
  induction xs generalizing i ws with
  | nil =>
    cases h
    simp [bounded,start]
  | cons x xs ih =>
    rw [batch] at h
    obtain ⟨ys,zs,head,tail,rfl⟩ := join_ok h
    unfold entry at head
    split at head
    · contradiction
    rename_i room
    have bytes : (if mode then 56 else 16) = width mode * 8 := by cases mode <;> rfl
    have safe := Nat.le_of_not_lt room
    rw [size,bytes] at safe
    obtain ⟨len,bound,last⟩ := ih safe tail
    split at head
    · contradiction
    rename_i _ hx
    cases head
    obtain ⟨n,range⟩ := group_range hx
    rw [List.length_append,n,len,List.length_cons,Nat.succ_mul,Nat.add_comm (width mode),
      show i+(xs.length+1) = i+1+xs.length by omega]
    refine ⟨rfl,?_,last⟩
    intro w hw
    exact (List.mem_append.mp hw).elim (range w) (bound w)

theorem delivered {mode : Bool} {bs : Bytes} {ws : List Nat}
    (h : stream (reference mode) mode bs = .ok ws) :
    bounded ws ∧ (output ws).length ≤ limit ∧
    readOutput ws.length (output ws) = some (ws,[]) := by
  obtain ⟨xs,_,_,ok⟩ := (accepted _).mp h
  obtain ⟨len,range,room⟩ := batch_range (by simp) ok
  refine ⟨range,?_,by simpa using output_correct range []⟩
  rw [output_size,len,Nat.mul_assoc]
  simpa using room

end Octets
