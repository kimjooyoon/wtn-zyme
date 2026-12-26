import Octets
import PriceBatch

namespace Octets

open Price

def itemBytes (x : Entry) := word x.1 ++ [x.2]
def items (xs : List Entry) := xs.flatMap itemBytes

def readItem (bs : Bytes) : Option (Entry × Bytes) := do
  let (x,tail) ← readWord bs
  let f::rest := tail | none
  return ((x,f),rest)

def readItems : Nat → Bytes → Option (List Entry × Bytes)
  | 0, bs => some ([],bs)
  | n+1, bs => do
    let (x,next) ← readItem bs
    let (xs,tail) ← readItems n next
    return (x::xs,tail)

theorem items_size (xs : List Entry) : (items xs).length = xs.length * 9 := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    unfold items at ih ⊢
    rw [List.flatMap_cons,List.length_append,ih,itemBytes,List.length_append,word_size,
      List.length_cons,List.length_nil,List.length_cons]
    omega

theorem read_item {bs tail : Bytes} {x : Entry} :
    readItem bs = some (x,tail) ↔ bs = itemBytes x ++ tail := by
  constructor
  · intro h
    simp only [readItem,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨⟨n,t⟩,hv,eq⟩ := h
    cases t with
    | nil => contradiction
    | cons f t =>
      cases eq
      rw [read_word.mp hv,itemBytes,List.append_assoc]
      rfl
  · intro h
    rw [h,itemBytes,List.append_assoc,readItem,read_word.mpr rfl]
    rfl

theorem read_items {n : Nat} {bs tail : Bytes} {xs : List Entry} :
    readItems n bs = some (xs,tail) ↔ xs.length = n ∧ bs = items xs ++ tail := by
  induction n generalizing bs xs with
  | zero => cases xs <;> simp [readItems,items]
  | succ n ih =>
    constructor
    · intro h
      simp only [readItems,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
      obtain ⟨⟨x,a⟩,hx,⟨ys,z⟩,hy,eq⟩ := h
      cases eq
      obtain ⟨size,rfl⟩ := ih.mp hy
      rw [read_item.mp hx,List.length_cons,size]
      simp [items]
    · rintro ⟨size,rfl⟩
      cases xs with
      | nil => contradiction
      | cons x xs =>
        have len := Nat.succ.inj size
        have split : items (x::xs) = itemBytes x ++ items xs := by simp [items]
        rw [split,List.append_assoc,readItems,read_item.mpr rfl]
        simp only [Option.bind_eq_bind,Option.bind_some,ih.mpr ⟨len,rfl⟩]
        rfl

def metaBytes (mode : Bool) (e a : UInt64) :=
  if mode then word e ++ word a else []

def readMeta (mode : Bool) (bs : Bytes) : Option ((UInt64 × UInt64) × Bytes) :=
  if mode then do
    let (e,t) ← readWord bs
    let (a,r) ← readWord t
    return ((e,a),r)
  else some ((0,0),bs)

def canonical (mode : Bool) (e a : UInt64) : Prop := mode = true ∨ (e = 0 ∧ a = 0)

theorem read_meta {mode : Bool} {e a : UInt64} {bs tail : Bytes} :
    readMeta mode bs = some ((e,a),tail) ↔
      canonical mode e a ∧ bs = metaBytes mode e a ++ tail := by
  cases mode
  · simp [readMeta,canonical,metaBytes,eq_comm]
  · constructor
    · intro h
      simp only [readMeta,ite_true,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
      obtain ⟨⟨u,t⟩,hu,⟨v,r⟩,hv,eq⟩ := h
      cases eq
      dsimp only at hv
      exact ⟨Or.inl rfl,by rw [read_word.mp hu,read_word.mp hv,metaBytes,ite_eq_left rfl,List.append_assoc]⟩
    · rintro ⟨_,rfl⟩
      simp only [metaBytes,ite_true,List.append_assoc,readMeta]
      rw [read_word.mpr rfl]
      simp only [Option.bind_eq_bind,Option.bind_some]
      rw [read_word.mpr rfl]
      rfl

def encode (mode : Bool) (x : Group) :=
  field false 4 x.entries.length ++ (metaBytes mode x.earned x.has ++ items x.entries)

def valid (mode : Bool) (x : Group) :=
  x.entries.length < 256 ^ 4 ∧ canonical mode x.earned x.has

def decode (mode : Bool) (bs : Bytes) : Option (Group × Bytes) := do
  let (count,body) ← read false 4 bs
  let ((e,a),pairs) ← readMeta mode body
  if count > pairs.length / 9 then none
  else
    let (xs,tail) ← readItems count pairs
    return (⟨xs,e,a⟩,tail)

theorem encode_size (mode : Bool) (x : Group) :
    (encode mode x).length = 4 + (if mode then 16 else 0) + x.entries.length * 9 := by
  cases mode <;> simp [encode,metaBytes,field_size,word_size,items_size] <;> omega

theorem decode_iff {mode : Bool} {bs tail : Bytes} {x : Group} :
    decode mode bs = some (x,tail) ↔ valid mode x ∧ bs = encode mode x ++ tail := by
  constructor
  · intro h
    simp only [decode,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨⟨n,b⟩,hn,⟨⟨e,a⟩,r⟩,hm,done⟩ := h
    dsimp only at hm done
    split at done
    · contradiction
    simp only [Option.bind_eq_some_iff] at done
    obtain ⟨⟨xs,t⟩,hx,eq⟩ := done
    cases eq
    obtain ⟨length,rfl⟩ := read_items.mp hx
    obtain ⟨ok,rfl⟩ := read_meta.mp hm
    obtain ⟨bound,rfl⟩ := read_iff.mp hn
    subst n
    exact ⟨⟨bound,ok⟩,by simp only [encode,List.append_assoc]⟩
  · rintro ⟨⟨bound,ok⟩,rfl⟩
    have fits : ¬ x.entries.length > (items x.entries ++ tail).length / 9 := by
      rw [List.length_append,items_size]
      omega
    rw [encode,List.append_assoc,List.append_assoc,decode,read_field false bound]
    simp only [Option.bind_eq_bind,Option.bind_some]
    rw [read_meta.mpr ⟨ok,rfl⟩]
    simp only [Option.bind_some,ite_eq_right fits]
    rw [read_items.mpr ⟨rfl,rfl⟩]
    rfl

end Octets
