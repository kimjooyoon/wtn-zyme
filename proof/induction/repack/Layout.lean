import Command

namespace Repack.Codec

open Book

abbrev Entry := Nat × Tx

def nodes (xs : List Entry) := xs.map Prod.fst
def events (a : Parties) (xs : List Entry) := xs.map fun e => event a e.2

def emit (a : Parties) (start : Nat) : List Entry → Reply
  | [] => {}
  | (i,x) :: xs =>
    let row := line a x
    let rest := emit a (start+row.length) xs
    ⟨row ++ rest.data,(i,start,row.length) :: rest.offsets⟩

def inspect (a : Parties) (start : Nat) : List Mark → Bytes → Option (List Entry)
  | [], bs => if bs = [] then some [] else none
  | (i,p,w) :: ms, bs =>
    if p = start ∧ w ≤ bs.length then
      (parse a (bs.take w)).bind fun t =>
        (inspect a (start+w) ms (bs.drop w)).map fun xs => (i,t) :: xs
    else none

def read (a : Parties) (ids : List Nat) (r : Reply) : Option (List Event) :=
  ((inspect a 0 r.offsets r.data).filter fun xs => decide (nodes xs = ids)).map (events a)

theorem emitted (a : Parties) (start : Nat) (xs : List Entry) :
    inspect a start (emit a start xs).offsets (emit a start xs).data = some xs := by
  induction xs generalizing start with
  | nil => rfl
  | cons h xs ih =>
    obtain ⟨i,x⟩ := h
    simp only [emit,inspect,List.length_append,Nat.le_add_right,
      and_self,ite_true,List.take_left,List.drop_left, (parse_iff a (line a x) x).mpr rfl,ih]
    rfl

theorem inspected (a : Parties) (start : Nat) (ms : List Mark) (bs : Bytes)
    (xs : List Entry) (ok : inspect a start ms bs = some xs) :
    emit a start xs = ⟨bs,ms⟩ := by
  induction ms generalizing start bs xs with
  | nil =>
    rw [inspect] at ok
    split at ok
    · subst bs
      cases ok
      rfl
    · contradiction
  | cons m ms ih =>
    obtain ⟨i,p,w⟩ := m
    rw [inspect] at ok
    split at ok
    · rename_i bounds
      obtain ⟨rfl,le⟩ := bounds
      obtain ⟨x,hp,h⟩ := Option.bind_eq_some_iff.mp ok
      obtain ⟨ys,tail,rfl⟩ := Option.map_eq_some_iff.mp h
      rw [emit,(parse_iff _ _ _).mp hp,List.length_take,Nat.min_eq_left le,
        ih _ _ _ tail,List.take_append_drop]
    · contradiction

theorem inspect_iff (a : Parties) (start : Nat) (r : Reply) (xs : List Entry) :
    inspect a start r.offsets r.data = some xs ↔ emit a start xs = r :=
  ⟨inspected a start _ _ xs,fun h => h ▸ emitted a start xs⟩

theorem same (a : Parties) (xs ys : List Entry)
    (ns : nodes xs = nodes ys) (es : events a xs = events a ys) : xs = ys := by
  induction xs generalizing ys with
  | nil =>
    simp [nodes] at ns
    exact ns.symm
  | cons x xs ih =>
    cases ys with
    | nil => simp [nodes] at ns
    | cons y ys =>
      obtain ⟨i,t⟩ := x
      obtain ⟨j,u⟩ := y
      simp only [nodes,List.map_cons,List.cons.injEq] at ns
      simp only [events,List.map_cons,List.cons.injEq,identity] at es
      rw [ns.1,es.1,ih ys ns.2 es.2]

theorem read_iff (a : Parties) (r : Reply) (xs : List Entry) :
    read a (nodes xs) r = some (events a xs) ↔ emit a 0 xs = r := by
  simp only [read,Option.map_eq_some_iff,Option.filter_eq_some_iff,decide_eq_true_eq,inspect_iff]
  constructor
  · rintro ⟨ys,⟨h,ns⟩,es⟩
    exact same a ys xs ns es ▸ h
  · exact fun h => ⟨xs,⟨h,rfl⟩,rfl⟩

theorem wrongNodes (a : Parties) (xs : List Entry) (ids : List Nat)
    (bad : nodes xs ≠ ids) : read a ids (emit a 0 xs) = none := by
  simp [read,emitted,bad]

theorem trailing (a : Parties) (xs : List Entry) (start : Nat) (extra : Bytes)
    (nonempty : extra ≠ []) :
    inspect a start (emit a start xs).offsets ((emit a start xs).data ++ extra) = none := by
  induction xs generalizing start with
  | nil => simp [emit,inspect,nonempty]
  | cons h xs ih =>
    obtain ⟨i,t⟩ := h
    simp only [emit,List.append_assoc,inspect,List.take_left,List.drop_left,ih,
      Option.map_none,(parse_iff a (line a t) t).mpr rfl,Option.bind_some,ite_self]

theorem data_independent (a : Parties) (p q : Nat) (xs : List Entry) :
    (emit a p xs).data = (emit a q xs).data := by
  induction xs generalizing p q with
  | nil => rfl
  | cons h xs ih =>
    obtain ⟨i,t⟩ := h
    simp only [emit]
    rw [ih (p+(line a t).length) (q+(line a t).length)]

theorem append (a : Parties) (start : Nat) (xs ys : List Entry) :
    emit a start (xs ++ ys) =
    (emit a start xs).join (emit a (start+(emit a start xs).data.length) ys) := by
  induction xs generalizing start with
  | nil => simp [emit,Reply.join]
  | cons h xs ih =>
    obtain ⟨i,x⟩ := h
    simp only [List.cons_append,emit,ih,Reply.join,List.append_assoc,List.length_append,Nat.add_assoc]

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.emitted,``Repack.Codec.inspected,``Repack.Codec.inspect_iff,
  ``Repack.Codec.same,``Repack.Codec.read_iff,``Repack.Codec.wrongNodes,
  ``Repack.Codec.trailing,``Repack.Codec.data_independent,``Repack.Codec.append]
