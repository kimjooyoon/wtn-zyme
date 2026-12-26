import Resume
import Octets

namespace RewardResume

open Book Rewards RewardFlow Octets

def encode (xs : Row) := xs.flatMap (field false 8)

def parse : Nat → Bytes → Option Row
  | 0,bytes => if bytes = [] then some [] else none
  | n+1,bytes => do
    let (x,tail) ← read false 8 bytes
    let xs ← parse n tail
    return x::xs

theorem parsed {n : Nat} {bytes : Bytes} {xs : Row} :
    parse n bytes = some xs ↔
      xs.length = n ∧ (∀ x ∈ xs, x < UInt64.size) ∧ bytes = encode xs := by
  induction n generalizing bytes xs with
  | zero =>
    cases xs <;> by_cases h : bytes = [] <;> simp [parse,encode,h]
  | succ n ih =>
    rw [parse]
    constructor
    · intro ok
      obtain ⟨⟨x,tail⟩,head,rest⟩ := Option.bind_eq_some_iff.mp ok
      obtain ⟨ys,part,eq⟩ := Option.bind_eq_some_iff.mp rest
      cases eq
      obtain ⟨bound,rfl⟩ := read_iff.mp head
      obtain ⟨len,fit,rfl⟩ := ih.mp part
      exact ⟨by simp [len],List.forall_mem_cons.mpr ⟨bound,fit⟩,rfl⟩
    · rintro ⟨len,fit,rfl⟩
      cases xs with
      | nil => contradiction
      | cons x xs =>
        obtain ⟨bound,rest⟩ := List.forall_mem_cons.mp fit
        have a := read_field false (k:=8) (n:=x) bound (encode xs)
        have b := ih.mpr ⟨Nat.succ.inj len,rest,rfl⟩
        rw [show encode (x::xs) = field false 8 x ++ encode xs from rfl,a]
        simp [b]

theorem length_encoded (xs : Row) : (encode xs).length = xs.length * 8 := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    rw [show encode (x::xs) = field false 8 x ++ encode xs from rfl,
      List.length_append,field_size,ih,List.length_cons]
    omega

def wire (c : Capture) := encode (pack c.source c.ids)
def openBytes (c : Capture) (bytes : Bytes) :=
  (parse (c.ids.length+1) bytes).bind (resume c)

theorem precise {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    (bytes : Bytes) (s : Journal) :
    openBytes c bytes = some s ↔
      (∀ x ∈ pack c.source c.ids, x < UInt64.size) ∧ bytes = wire c ∧ s = c.final := by
  constructor
  · intro h
    obtain ⟨xs,hx,good⟩ := Option.bind_eq_some_iff.mp h
    obtain ⟨rfl,final⟩ := (resume_iff ok base _ _).mp good
    exact ⟨(parsed.mp hx).2.1,(parsed.mp hx).2.2,final⟩
  · rintro ⟨fit,rfl,rfl⟩
    exact Option.bind_eq_some_iff.mpr ⟨_,parsed.mpr ⟨by simp [pack],fit,rfl⟩,
      (resume_iff ok base _ _).mpr ⟨rfl,rfl⟩⟩

theorem tampered {c : Capture} (ok : c.checked = true) (base : transfers c.pre = [])
    {bytes : Bytes} (bad : bytes ≠ wire c) : openBytes c bytes = none := by
  cases h : openBytes c bytes with
  | none => rfl
  | some s => exact False.elim (bad ((precise ok base _ _).mp h).2.1)

theorem bounded {c : Capture} {bytes : Bytes} {s : Journal}
    (ok : openBytes c bytes = some s) :
    bytes.length = (c.ids.length+1)*8 ∧ (∀ x ∈ pack c.source c.ids, x < UInt64.size) := by
  obtain ⟨xs,hx,good⟩ := Option.bind_eq_some_iff.mp ok
  obtain ⟨len,fit,rfl⟩ := parsed.mp hx
  rw [length_encoded,len]
  exact ⟨rfl,(authenticated good).2.2 ▸ fit⟩

def recorded (c : Capture) (bytes : Bytes) (retry : Evidence) (next : List Evidence)
    (before after lost status : Row) : Bool :=
  (parse (c.ids.length+1) bytes).any fun data => trial c data retry next before after lost status

end RewardResume
