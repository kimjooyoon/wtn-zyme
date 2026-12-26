import Refusal

namespace Repack.Codec

open Book

def clean (a : Parties) := 10 ∉ a.fromName ∧ 10 ∉ a.toName

def body (a : Parties) (t : Tx) := lead a t.tag ++ decimal t.amount.toNat

def statement (a : Parties) (row : Bytes) := (parse a (row ++ [10])).map (event a)

def payload (a : Parties) (bs : Bytes) : Option (List Event) :=
  let rows := bs.splitOn 10
  if rows.getLast? = some [] then rows.dropLast.mapM (statement a) else none

theorem digitClean (d : Nat) (h : d < 10) : UInt8.ofNat d.digitChar.toNat ≠ 10 := by
  exact (show ∀ i : Fin 10, UInt8.ofNat i.val.digitChar.toNat ≠ 10 from by decide +kernel) ⟨d,h⟩

theorem decimalClean (n : Nat) : 10 ∉ decimal n := by
  induction n using Nat.strongRecOn with
  | ind n ih =>
    unfold decimal
    rw [Nat.toDigits_eq_ite (by decide : 1 < 10)]
    split
    · rename_i small
      simp only [List.map_cons,List.map_nil,List.mem_singleton]
      exact Ne.symm (digitClean n small)
    · rename_i large
      have prev := ih (n/10) (by omega)
      unfold decimal at prev
      rw [List.map_append,List.mem_append,List.map_cons,List.map_nil,List.mem_singleton]
      exact not_or_intro prev (Ne.symm (digitClean _ (by omega)))

theorem noSeparator (a : Parties) (valid : clean a) (t : Tx) : 10 ∉ body a t := by
  rw [body,List.mem_append]
  refine not_or_intro ?_ (decimalClean _)
  obtain ⟨x,y⟩ := valid
  cases t.tag <;> simp [lead,x,y]

theorem endLine (a : Parties) (t : Tx) : line a t = body a t ++ [10] := by
  rw [line,body,List.append_assoc]

theorem segments (a : Parties) (ok : clean a) (start : Nat) (xs : List Entry) :
    (emit a start xs).data.splitOn 10 = (xs.map fun e => body a e.2) ++ [[]] := by
  induction xs generalizing start with
  | nil => rfl
  | cons h xs ih =>
    obtain ⟨i,t⟩ := h
    simp only [emit,endLine,List.append_assoc,List.nil_append,
      List.splitOn_append_cons_self_of_not_mem (noSeparator a ok t),ih,
      List.map_cons,List.cons_append]

theorem statements (a : Parties) (xs : List Entry) :
    (xs.map fun e => body a e.2).mapM (statement a) = some (events a xs) := by
  induction xs with
  | nil => rfl
  | cons h xs ih =>
    obtain ⟨i,t⟩ := h
    have one : statement a (body a t) = some (event a t) := by
      rw [statement,←endLine,(parse_iff _ _ _).mpr rfl]
      rfl
    rw [List.map_cons,List.mapM_cons,ih,one]
    rfl

theorem raw (a : Parties) (valid : clean a) (xs : List Entry) :
    payload a (emit a 0 xs).data = some (events a xs) := by
  simp only [payload,segments a valid,List.getLast?_concat,ite_true,List.dropLast_concat,statements]

theorem agrees (a : Parties) (valid : clean a) (ids : List Nat) (r : Reply) (es : List Event)
    (pass : read a ids r = some es) : payload a r.data = some es := by
  obtain ⟨xs,ok,rfl⟩ := Option.map_eq_some_iff.mp pass
  obtain ⟨scan,_⟩ := Option.filter_eq_some_iff.mp ok
  rw [← (inspect_iff a 0 r xs).mp scan,raw a valid]

theorem rawSubmit (a : Parties) (valid : clean a) (front : List Entry) (base : Nat)
    (unit : List Tx) (n g cost : Nat) (auth : Authority) (s : Store) (rev : List Event) :
    deliver (fun r => payload a r.data) auth s rev (selected a front base unit n g cost) =
    submit auth s rev (events a (repeated front base unit n)) := by
  rw [deliver,chosen,raw a valid]

theorem recovered (id : List Nat) (r : Reply) (es : List Event)
    (pass : read accounts id r = some es) : payload accounts r.data = some es := by
  exact agrees accounts (by unfold clean; decide +kernel) id r es pass

end Repack.Codec

run_cmd Rewards.audit [``Repack.Codec.digitClean,``Repack.Codec.decimalClean,
  ``Repack.Codec.noSeparator,``Repack.Codec.endLine,``Repack.Codec.segments,
  ``Repack.Codec.statements,``Repack.Codec.raw,``Repack.Codec.agrees,``Repack.Codec.rawSubmit,
  ``Repack.Codec.recovered]
