import Octets
import Book

namespace TapeProof
open Octets (Bytes field read read_iff read_field field_size)
open Book (Event limit)

def Fits (e : Event) :=
  e.op < 256 ^ 1 ∧ e.who < 256 ^ 2 ∧ e.arg < 256 ^ 2 ∧ e.n < 256 ^ 4

def event (e : Event) : Bytes :=
  field false 1 e.op ++ field false 2 e.who ++ field false 2 e.arg ++ field false 4 e.n

def getEvent (xs : Bytes) : Option (Event × Bytes) := do
  let (op,a) ← read false 1 xs
  let (who,b) ← read false 2 a
  let (arg,c) ← read false 2 b
  let (n,d) ← read false 4 c
  return (⟨op,who,arg,n⟩,d)

theorem event_iff {xs tail : Bytes} {e : Event} :
    getEvent xs = some (e,tail) ↔ Fits e ∧ xs = event e ++ tail := by
  constructor
  · intro h
    simp only [getEvent,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨⟨op,a⟩,ha,⟨who,b⟩,hb,⟨arg,c⟩,hc,⟨n,d⟩,hd,eq⟩ := h
    cases eq
    obtain ⟨p,rfl⟩ := read_iff.mp ha
    obtain ⟨q,rfl⟩ := read_iff.mp hb
    obtain ⟨r,rfl⟩ := read_iff.mp hc
    obtain ⟨s,rfl⟩ := read_iff.mp hd
    exact ⟨⟨p,q,r,s⟩,by simp [event]⟩
  · rintro ⟨⟨p,q,r,s⟩,rfl⟩
    simp [getEvent,event,read_field false p,read_field false q,read_field false r,read_field false s]

def body (es : List Event) := es.flatMap event

theorem body_size (es : List Event) : (body es).length = es.length * 9 := by
  induction es with
  | nil => rfl
  | cons e es ih =>
    change (event e ++ body es).length = _
    simp only [event,List.length_append,field_size,ih,List.length_cons,Nat.succ_mul]
    omega

def decode : Nat → Bytes → Option (List Event)
  | 0, xs => if xs = [] then some [] else none
  | n + 1, xs => do
    let (e,tail) ← getEvent xs
    return e :: (← decode n tail)

theorem decode_iff {n : Nat} {xs : Bytes} {es : List Event} :
    decode n xs = some es ↔ n = es.length ∧ (∀ e ∈ es, Fits e) ∧ xs = body es := by
  induction n generalizing xs es with
  | zero => cases es <;> simp [decode,body]
  | succ n ih =>
    constructor
    · intro h
      simp only [decode,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
      obtain ⟨⟨e,tail⟩,he,ts,ht,eq⟩ := h
      cases eq
      obtain ⟨fit,rfl⟩ := event_iff.mp he
      obtain ⟨rfl,rest,rfl⟩ := ih.mp ht
      exact ⟨rfl,List.forall_mem_cons.mpr ⟨fit,rest⟩,rfl⟩
    · cases es with
      | nil => simp
      | cons e es =>
        rintro ⟨len,all,rfl⟩
        obtain ⟨he,hrest⟩ := List.forall_mem_cons.mp all
        have h := ih.mpr (show n = es.length ∧ (∀ e ∈ es, Fits e) ∧ body es = body es from
          ⟨Nat.succ.inj len,hrest,rfl⟩)
        have g : getEvent (event e ++ body es) = some (e,body es) := event_iff.mpr ⟨he,rfl⟩
        change decode (n+1) (event e ++ body es) = _
        simp [decode,g,h]

def request (mask : Nat) (es : List Event) := field false 2 mask ++ body es
def legal (mask : Nat) := mask % 2 = 1 ∧ mask < 2048
instance (m : Nat) : Decidable (legal m) := by unfold legal; infer_instance

def parse (xs : Bytes) : (Nat × Nat) ⊕ (Nat × List Event) :=
  match read false 2 xs with
  | none => .inl (9,0)
  | some (m,tail) =>
    let n := tail.length / 9
    if ¬legal m then .inl (27,0)
    else if tail.length % 9 ≠ 0 then .inl (25,n)
    else if n = 0 ∨ limit < n then .inl (4,n)
    else match decode n tail with
      | none => .inl (25,n)
      | some es => .inr (m,es)

theorem parse_iff {xs : Bytes} {m : Nat} {es : List Event} :
    parse xs = .inr (m,es) ↔
    legal m ∧ 0 < es.length ∧ es.length ≤ limit ∧ (∀ e ∈ es, Fits e) ∧ xs = request m es := by
  constructor
  · intro h
    unfold parse at h
    split at h
    · contradiction
    · rename_i mask tail hread
      dsimp only at h
      split at h
      · contradiction
      · rename_i ok
        split at h
        · contradiction
        · split at h
          · contradiction
          · rename_i good
            split at h
            · contradiction
            · rename_i rows hd
              cases h
              obtain ⟨_,rfl⟩ := read_iff.mp hread
              obtain ⟨size,all,rfl⟩ := decode_iff.mp hd
              exact ⟨Decidable.byContradiction ok,by omega,by omega,all,rfl⟩
  · rintro ⟨ok,pos,len,all,rfl⟩
    have small : m < 256 ^ 2 := Nat.lt_trans ok.2 (by decide)
    have d : decode es.length (body es) = some es := decode_iff.mpr ⟨rfl,all,rfl⟩
    simp [parse,request,read_field false small,ok,body_size,Nat.ne_of_gt pos,Nat.not_lt.mpr len,d]

theorem enough {xs : Bytes} {w : Nat} (len : w ≤ xs.length) :
    ∃ n tail, read false w xs = some (n,tail) ∧ xs.length = w + tail.length := by
  simp only [Octets.read,ite_eq_left len]
  exact ⟨_,_,rfl,by rw [List.length_drop]; omega⟩

theorem total {xs : Bytes} {n : Nat} (len : xs.length = n * 9) :
    ∃ es, decode n xs = some es := by
  induction n generalizing xs with
  | zero =>
    have h : xs = [] := List.length_eq_zero_iff.mp len
    exact ⟨[],by simp [h,decode]⟩
  | succ n ih =>
    obtain ⟨op,a,ha,la⟩ := enough (xs := xs) (w := 1) (by omega)
    obtain ⟨who,b,hb,lb⟩ := enough (xs := a) (w := 2) (by omega)
    obtain ⟨arg,c,hc,lc⟩ := enough (xs := b) (w := 2) (by omega)
    obtain ⟨v,d,hd,ld⟩ := enough (xs := c) (w := 4) (by omega)
    obtain ⟨es,ht⟩ := ih (xs := d) (by omega)
    exact ⟨⟨op,who,arg,v⟩ :: es,by simp [decode,getEvent,ha,hb,hc,hd,ht]⟩

theorem short {xs : Bytes} (h : xs.length < 2) : parse xs = .inl (9,0) := by
  simp [parse,Octets.read,Nat.not_le.mpr h]

theorem bad_mask {m : Nat} (small : m < 256 ^ 2) (bad : ¬ legal m) (tail : Bytes) :
    parse (field false 2 m ++ tail) = .inl (27,0) := by
  simp [parse,read_field false small,bad]

theorem truncated {m : Nat} (ok : legal m) {tail : Bytes} (part : tail.length % 9 ≠ 0) :
    parse (field false 2 m ++ tail) = .inl (25,tail.length / 9) := by
  simp [parse,read_field false (Nat.lt_trans ok.2 (show 2048 < 256 ^ 2 by decide)),ok,part]

theorem bad_count {m : Nat} (ok : legal m) {xs : Bytes} {n : Nat}
    (len : xs.length = n * 9) (bad : n = 0 ∨ limit < n) :
    parse (field false 2 m ++ xs) = .inl (4,n) := by
  simp [parse,read_field false (Nat.lt_trans ok.2 (show 2048 < 256 ^ 2 by decide)),ok,len,bad]

theorem complete {m : Nat} (ok : legal m) {xs : Bytes} {n : Nat}
    (len : xs.length = n * 9) (pos : 0 < n) (bound : n ≤ limit) :
    ∃ es, parse (field false 2 m ++ xs) = .inr (m,es) := by
  obtain ⟨es,h⟩ := total len
  obtain ⟨rfl,all,rfl⟩ := decode_iff.mp h
  exact ⟨es,parse_iff.mpr ⟨ok,pos,bound,all,rfl⟩⟩

def truncate (e : Event) : Event :=
  ⟨e.op % 256,e.who % 65536,e.arg % 65536,e.n % 4294967296⟩

theorem narrowing (s : Book.State) :
    ∀ e ∈ ([⟨258,1,0,1⟩,⟨2,65536,0,1⟩,⟨2,1,65536,1⟩,⟨2,1,0,4294967297⟩] : List Event),
      ¬ Fits e ∧ Book.allowed s e = false ∧ Book.allowed s (truncate e) = true := by
  simp [Fits,Book.allowed,Book.limit,Book.cap,truncate]

end TapeProof
