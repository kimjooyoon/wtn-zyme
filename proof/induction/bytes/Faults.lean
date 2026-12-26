import Exchange

namespace Octets

open Price

theorem collect_code {f : Engine} {s : Grouped.Pair} {xs : List Entry} {c : Nat}
    (h : collect f s xs = .error c) : c = 7 ∨ c = 27 := by
  induction xs generalizing s with
  | nil => contradiction
  | cons x xs ih =>
    rw [collect] at h
    split at h
    · split at h
      · cases h; exact Or.inl rfl
      · exact ih h
    · cases h; exact Or.inr rfl

theorem group_code {mode : Bool} {x : Group} {c : Nat}
    (h : reference mode x = .error c) : c = 7 ∨ c = 27 := by
  unfold reference group at h
  cases eq : collect Grouped.step (0,0) x.entries with
  | error e =>
    rw [eq] at h
    cases h
    exact collect_code eq
  | ok s =>
    rw [eq] at h
    simp only [Except.bind,finishGroup] at h
    split at h
    · split at h
      · contradiction
      · cases h; exact Or.inl rfl
    · contradiction

theorem fault_entry {mode : Bool} {i c p : Nat} {x : Group}
    (h : entry (reference mode) mode i x = .error c p) :
    (c = 4 ∨ c = 7 ∨ c = 27) ∧ p ≤ (i+1) * 56 := by
  unfold entry at h
  split at h
  · cases h
    refine ⟨Or.inl rfl,?_⟩
    unfold size
    split <;> omega
  · split at h
    · rename_i k bad
      cases h
      exact ⟨Or.inr (group_code bad),by omega⟩
    · contradiction

theorem fault_batch {mode : Bool} {i c p : Nat} {xs : List Group}
    (h : batch (reference mode) mode i xs = .error c p) :
    (c = 4 ∨ c = 7 ∨ c = 27) ∧ p ≤ (i+xs.length) * 56 := by
  induction xs generalizing i with
  | nil => contradiction
  | cons x xs ih =>
    rw [batch] at h
    cases hx : entry (reference mode) mode i x with
    | error code pos =>
      rw [hx,join] at h
      cases h
      have bound := fault_entry hx
      exact ⟨bound.1,by rw [List.length_cons]; omega⟩
    | ok ws =>
      rw [hx] at h
      cases ht : batch (reference mode) mode (i+1) xs with
      | ok rest => rw [ht,join] at h; contradiction
      | error code pos =>
        rw [ht,join] at h
        cases h
        have bound := ih ht
        exact ⟨bound.1,by rw [List.length_cons]; omega⟩

theorem fault_stream {mode : Bool} {c p : Nat} {bs : Bytes}
    (h : stream (reference mode) mode bs = .error c p) :
    (c = 4 ∨ c = 7 ∨ c = 9 ∨ c = 27) ∧ p ≤ bs.length * 56 := by
  obtain ⟨xs,r,d⟩ := decomposition mode bs
  have len : xs.length ≤ bs.length := by
    have := pack_size mode xs
    rw [d.2.1,List.length_append]
    omega
  rw [stream_split _ d] at h
  cases eq : batch (reference mode) mode 0 xs with
  | error code pos =>
    rw [eq,join] at h
    cases h
    have := fault_batch eq
    omega
  | ok ws =>
    cases r with
    | nil => rw [eq] at h; contradiction
    | cons b r =>
      rw [eq,endReply,ite_eq_right (by simp),join] at h
      cases h
      omega

theorem fault_bin {bs : Bytes} {p : Nat} (h : parseBin bs = .error p) :
    p ≤ 3 + bs.length := by
  cases bs with
  | nil => cases h; decide
  | cons b bs =>
    rw [parseBin] at h
    split at h
    · cases h; omega
    rename_i fmt _
    split at h
    · cases h; omega
    rename_i n t size
    split at h
    · contradiction
    cases h
    rw [(read_iff.mp size).2,List.length_cons,List.length_append,field_size]
    omega

theorem permitted {mode : Bool} {raw : Bytes} {c p : Nat}
    (h : serve (reference mode) mode raw = some (.error c p)) :
    (c = 4 ∨ c = 7 ∨ c = 9 ∨ c = 13 ∨ c = 27) ∧ p < 256 ^ 4 := by
  simp only [serve,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
  obtain ⟨bin,hb,eq⟩ := h
  cases validBin : parseBin bin with
  | error pos =>
    rw [validBin] at eq
    cases eq
    have n := fault_bin validBin
    have total := (peel_iff.mp hb).1
    unfold maxFrame at total
    omega
  | ok bs =>
    obtain ⟨fmt,adm,rfl⟩ := parse_frame.mp ⟨bin,hb,validBin⟩
    have result : serve (reference mode) mode (frame mode fmt bs) = some (.error c p) := by
      rw [serve,hb]
      exact eq
    rw [exact_frame _ _ adm] at result
    have range := fault_stream (Option.some.inj result)
    have n := admitted_payload adm
    unfold limit at n
    omega

def readUnsigned : Bytes → Option (Nat × Bytes)
  | [] => none
  | b :: rest =>
    if b.toNat < 128 then some (b.toNat,rest)
    else if b = 204 then read true 1 rest
    else if b = 205 then read true 2 rest
    else if b = 206 then read true 4 rest
    else if b = 207 then read true 8 rest
    else none

theorem uint_size (x : Nat) : (unsigned x).length ≤ 9 := by
  unfold unsigned
  repeat' split
  all_goals simp [field_size]

theorem uint_round {x : Nat} (bound : x < 256 ^ 4) (tail : Bytes) :
    readUnsigned (unsigned x ++ tail) = some (x,tail) := by
  unfold unsigned
  split
  · rename_i small
    have lt : x < UInt8.size := Nat.lt_trans small (by decide)
    rw [List.cons_append,readUnsigned,UInt8.toNat_ofNat_of_lt' lt,ite_eq_left small]
    rfl
  split
  · rename_i single
    exact read_field true (show x < 256 ^ 1 from single) tail
  split
  · rename_i medium
    exact read_field true (show x < 256 ^ 2 from medium) tail
  exact read_field true bound tail

def unpackFault (raw : Bytes) : Option (Nat × Nat) := do
  let (n,body) ← read false 4 raw
  guard (body.length = n)
  let 147::255::rest := body | none
  let (c,t) ← readUnsigned rest
  let (p,r) ← readUnsigned t
  guard r.isEmpty
  return (c,p)

theorem fault_lossless {mode : Bool} {raw : Bytes} {c p : Nat}
    (h : serve (reference mode) mode raw = some (.error c p)) :
    unpackFault (render mode (.error c p)) = some (c,p) := by
  obtain ⟨codes,bound⟩ := permitted h
  have small : c < 256 ^ 4 := by omega
  have size : (147 :: 255 :: (unsigned c ++ unsigned p)).length < 256 ^ 4 := by
    rw [List.length_cons,List.length_cons,List.length_append]
    have := uint_size c
    have := uint_size p
    omega
  have last : readUnsigned (unsigned p) = some (p,[]) := by simpa using uint_round bound []
  rw [unpackFault,render,wrap,read_field false size]
  simp [guard,uint_round small,last]

end Octets
