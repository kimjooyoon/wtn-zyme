import ImageGraph

namespace Portable
open Octets

def marker : Zyme.Ty → UInt8
  | .num => 0
  | .bit => 9

def readTy (b : UInt8) : Option Zyme.Ty :=
  if b = 0 then some .num else if b = 9 then some .bit else none

theorem read_ty {b : UInt8} {ty : Zyme.Ty} :
    readTy b = some ty ↔ b = marker ty := by
  unfold readTy
  cases ty <;> split <;> simp_all [marker] <;> split <;> simp_all

def header (ty : Zyme.Ty) (n : Nat) := [53,1,marker ty] ++ field false 2 n

def readHeader : Bytes → Option (Zyme.Ty × Nat × Bytes)
  | magic::v::b::tail =>
    if magic = 53 ∧ v = 1 then do
      let t ← readTy b
      let (n,left) ← read false 2 tail
      return (t,n,left)
    else none
  | _ => none

theorem read_header {bytes left : Bytes} {ty : Zyme.Ty} {n : Nat} :
    readHeader bytes = some (ty,n,left) ↔ n < 256^2 ∧ bytes = header ty n ++ left := by
  constructor
  · intro ok
    match bytes with
    | m::v::b::tail =>
      simp only [readHeader] at ok
      split at ok
      · rename_i good
        obtain ⟨t,tag,more⟩ := Option.bind_eq_some_iff.mp ok
        obtain ⟨⟨k,xs⟩,num,eq⟩ := Option.bind_eq_some_iff.mp more
        cases eq
        obtain ⟨bound,rfl⟩ := read_iff.mp num
        exact ⟨bound,by simp [header,good.1,good.2,read_ty.mp tag]⟩
      · contradiction
    | [] | [_] | [_,_] => contradiction
  · rintro ⟨small,rfl⟩
    have id := read_ty.mpr (rfl : marker ty = marker ty)
    simp [header,readHeader,id,read_field false small]

def body (g : Graph) : Bytes :=
  header g.ty g.code.length ++ g.code.flatMap (emit (width g.code.length))

def payload (ty : Zyme.Ty) (n : Nat) (tail : Bytes) : Option Graph :=
  if 1 ≤ n ∧ n ≤ 2048 ∧ n ≤ tail.length ∧ tail.length ≤ 9 * n then do
    let (rs,left) ← readMany (width n) n tail
    let g : Graph := ⟨ty,rs⟩
    if left = [] ∧ valid g = true then some g else none
  else none

def decode (bytes : Bytes) : Option Graph := do
  let (ty,n,tail) ← readHeader bytes
  payload ty n tail

theorem payload_iff {ty : Zyme.Ty} {n : Nat} {bytes : Bytes} {g : Graph} :
    payload ty n bytes = some g ↔
      valid g = true ∧ ty = g.ty ∧ n = g.code.length ∧ bytes = g.code.flatMap (emit (width n)) := by
  constructor
  · intro ok
    unfold payload at ok
    split at ok
    · obtain ⟨⟨rs,left⟩,got,done⟩ := Option.bind_eq_some_iff.mp ok
      dsimp only at done
      split at done
      · rename_i accepted
        cases done
        obtain ⟨len,_,eq⟩ := read_many.mp got
        exact ⟨accepted.2,rfl,len.symm,by simpa only [accepted.1,List.append_nil] using eq⟩
      · contradiction
    · contradiction
  · cases g with
    | mk t rs =>
      simp only
      rintro ⟨valid,rfl,rfl,rfl⟩
      obtain ⟨pos,short,_⟩ := valid_iff.mp valid
      have size := code_size (width_bound short).2.1 rs
      have got : readMany (width rs.length) rs.length (rs.flatMap (emit (width rs.length))) = some (rs,[]) :=
        read_many.mpr ⟨rfl,precision valid,by simp⟩
      rw [payload,ite_eq_left ⟨pos,short,size⟩]
      simp [got,valid]

theorem decode_iff {bytes : Bytes} {g : Graph} :
    decode bytes = some g ↔ valid g = true ∧ bytes = body g := by
  constructor
  · intro ok
    obtain ⟨⟨ty,n,rest⟩,got,more⟩ := Option.bind_eq_some_iff.mp ok
    obtain ⟨accepted,rfl,rfl,rfl⟩ := payload_iff.mp more
    exact ⟨accepted,(read_header.mp got).2⟩
  · rintro ⟨accepted,rfl⟩
    have short := (valid_iff.mp accepted).2.1
    have head := (read_header (ty := g.ty) (n := g.code.length)
      (left := g.code.flatMap (emit (width g.code.length)))
      (bytes := body g)).mpr ⟨by omega,rfl⟩
    unfold decode
    rw [head]
    exact payload_iff.mpr ⟨accepted,rfl,rfl,rfl⟩

theorem unique_body {g h : Graph} {xs ys : Bytes} (a : valid g = true) (b : valid h = true)
    (eq : body g ++ xs = body h ++ ys) : g = h ∧ xs = ys := by
  have small (p : Graph) (good : valid p = true) : p.code.length < 256^2 := by
    have bound := (valid_iff.mp good).2.1
    omega
  have head (p : Graph) (good : valid p = true) (tail : Bytes) :
      readHeader (body p ++ tail) = some (p.ty,p.code.length,p.code.flatMap (emit (width p.code.length)) ++ tail) :=
    read_header.mpr ⟨small p good,List.append_assoc _ _ _⟩
  have cells (p : Graph) (good : valid p = true) (tail : Bytes) :
      readMany (width p.code.length) p.code.length
        (p.code.flatMap (emit (width p.code.length)) ++ tail) = some (p.code,tail) :=
    read_many.mpr ⟨rfl,precision good,rfl⟩
  have one := head g a xs
  rw [eq,head h b ys] at one
  obtain ⟨ty,len,rest⟩ := (show h.ty = g.ty ∧ h.code.length = g.code.length ∧ _ from
    by simpa only [Option.some.injEq,Prod.mk.injEq] using one)
  have two := cells h b ys
  rw [rest,len,cells g a xs] at two
  obtain ⟨code,rfl⟩ := Prod.mk.inj (Option.some.inj two)
  cases g
  cases h
  simp_all

abbrev Digest := Bytes → { data : Bytes // data.length = 32 }

def appendDigest (d : Digest) (bytes : Bytes) : Bytes := bytes ++ (d bytes).val

def removeDigest (d : Digest) (bytes : Bytes) : Option Bytes :=
  let n := bytes.length - 32
  let front := bytes.take n
  if bytes.drop n = (d front).val then some front else none

theorem removeDigest_iff {d : Digest} {bytes x : Bytes} : removeDigest d bytes = some x ↔ bytes = appendDigest d x := by
  constructor
  · intro ok
    unfold removeDigest at ok
    dsimp only at ok
    split at ok
    · rename_i same
      cases ok
      rw [appendDigest,← same,List.take_append_drop]
    · contradiction
  · rintro rfl
    simp [removeDigest,appendDigest,(d x).property]

def image (d : Digest) (g : Graph) := appendDigest d (body g)
def restore (d : Digest) (bytes : Bytes) : Option Graph := (removeDigest d bytes).bind decode

theorem restore_iff {d : Digest} {bytes : Bytes} {g : Graph} :
    restore d bytes = some g ↔ valid g = true ∧ bytes = image d g := by
  rw [restore,Option.bind_eq_some_iff]
  constructor
  · rintro ⟨x,h,ok⟩
    obtain ⟨good,rfl⟩ := decode_iff.mp ok
    exact ⟨good,removeDigest_iff.mp h⟩
  · rintro ⟨good,rfl⟩
    exact ⟨body g,removeDigest_iff.mpr rfl,decode_iff.mpr ⟨good,rfl⟩⟩

theorem round_trip (d : Digest) {g : Graph} (ok : valid g = true) :
    restore d (image d g) = some g := restore_iff.mpr ⟨ok,rfl⟩

theorem canonical {d : Digest} {bytes : Bytes} {g : Graph}
    (ok : restore d bytes = some g) : image d g = bytes := (restore_iff.mp ok).2.symm

theorem separated {d : Digest} {g h : Graph} {xs ys : Bytes}
    (a : valid g = true) (b : valid h = true)
    (eq : image d g ++ xs = image d h ++ ys) : g = h ∧ xs = ys := by
  simp only [image,appendDigest,List.append_assoc] at eq
  obtain ⟨rfl,same⟩ := unique_body a b eq
  exact ⟨rfl,List.append_cancel_left same⟩

theorem no_suffix {d : Digest} {g : Graph} {extra : Bytes}
    (ok : valid g = true) (more : extra ≠ []) :
    restore d (image d g ++ extra) = none := by
  cases eq : restore d (image d g ++ extra) with
  | none => rfl
  | some h =>
    obtain ⟨good,same⟩ := restore_iff.mp eq
    exact (more (separated (ys := []) ok good (by simpa using same)).2).elim

theorem no_cut {d : Digest} {g : Graph} {part rest : Bytes}
    (ok : valid g = true) (eq : image d g = part ++ rest) (more : rest ≠ []) :
    restore d part = none := by
  cases h : restore d part with
  | none => rfl
  | some r =>
    obtain ⟨good,rfl⟩ := restore_iff.mp h
    exact (more (separated (ys := []) good ok (by simpa using eq.symm)).2).elim

theorem image_size (d : Digest) {g : Graph} (ok : valid g = true) :
    37 + g.code.length ≤ (image d g).length ∧ (image d g).length ≤ 37 + 9 * g.code.length := by
  have bounds := code_size (width_bound (valid_iff.mp ok).2.1).2.1 g.code
  have size : (header g.ty g.code.length).length = 5 := by simp [header,field_size]
  rw [image,appendDigest,List.length_append,(d _).property,body,List.length_append,size]
  omega

end Portable
