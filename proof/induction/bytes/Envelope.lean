import Output

namespace Octets

open Price

abbrev maxFrame := 16777216

inductive Bin where
  | short
  | medium
  | long
  deriving DecidableEq

def tag : Bin → UInt8
  | .short => 196
  | .medium => 197
  | .long => 198

def bytes : Bin → Nat
  | .short => 1
  | .medium => 2
  | .long => 4

def kind (b : UInt8) : Option Bin :=
  if b = 196 then some .short else
  if b = 197 then some .medium else
  if b = 198 then some .long else none

def binary (fmt : Bin) (bs : Bytes) :=
  tag fmt :: (field true (bytes fmt) bs.length ++ bs)

def parseBin : Bytes → Except Nat Bytes
  | [] => .error 3
  | b :: xs =>
    match kind b with
    | none => .error 3
    | some fmt =>
      match read true (bytes fmt) xs with
      | none => .error 3
      | some (n,body) =>
        if n = body.length then .ok body
        else .error (4 + bytes fmt + min n body.length)

def route (mode : Bool) : Bytes := [147,51,if mode then 68 else 67]

def wrap (msg : Bytes) := field false 4 msg.length ++ msg

def frame (mode : Bool) (fmt : Bin) (data : Bytes) := wrap (route mode ++ binary fmt data)

def peel (mode : Bool) (packet : Bytes) : Option Bytes := do
  let (length,body) ← read false 4 packet
  if length < maxFrame ∧ length = body.length ∧ body.take 3 = route mode then
    some (body.drop 3)
  else none

def admissible (fmt : Bin) (bs : Bytes) :=
  bs.length < 256 ^ bytes fmt ∧ 4 + bytes fmt + bs.length < maxFrame

def payload (k : Handler) (mode : Bool) (bs : Bytes) : Reply :=
  if bs.length > limit then .error 4 bs.length else stream k mode bs

def serve (k : Handler) (mode : Bool) (packet : Bytes) : Option Reply := do
  let bin ← peel mode packet
  return match parseBin bin with
    | .error pos => .error 13 pos
    | .ok bs => payload k mode bs

def unsigned (x : Nat) : Bytes :=
  if x < 128 then [UInt8.ofNat x] else
  if x < 256 then 204 :: field true 1 x else
  if x < 65536 then 205 :: field true 2 x else
  if x < 4294967296 then 206 :: field true 4 x else
  207 :: field true 8 x

def render (mode : Bool) : Reply → Bytes
  | .ok ws => frame mode .long (output ws)
  | .error code pos => wrap (147 :: 255 :: (unsigned code ++ unsigned pos))

def exchange (k : Handler) (mode : Bool) (packet : Bytes) :=
  (serve k mode packet).map (render mode)

theorem tag_iff {b : UInt8} {fmt : Bin} : kind b = some fmt ↔ b = tag fmt := by
  unfold kind
  split
  · subst b
    cases fmt <;> decide
  split
  · subst b
    cases fmt <;> decide
  split
  · subst b
    cases fmt <;> decide
  · cases fmt <;> simp_all [tag]

theorem parse_exact {fmt : Bin} {bs : Bytes} (size : bs.length < 256 ^ bytes fmt) :
    parseBin (binary fmt bs) = .ok bs := by
  rw [binary,parseBin,tag_iff.mpr rfl]
  simp only [read_field true size,ite_true]

theorem bin_iff {bin bs : Bytes} :
    parseBin bin = .ok bs ↔
    ∃ fmt, bs.length < 256 ^ bytes fmt ∧ bin = binary fmt bs := by
  constructor
  · intro h
    cases bin with
    | nil => contradiction
    | cons b xs =>
      rw [parseBin] at h
      split at h
      · contradiction
      rename_i fmt hf
      split at h
      · contradiction
      rename_i n data hd
      split at h
      · rename_i length
        cases h
        subst n
        obtain ⟨bound,rfl⟩ := read_iff.mp hd
        rw [tag_iff.mp hf]
        exact ⟨fmt,bound,rfl⟩
      · contradiction
  · rintro ⟨fmt,h,rfl⟩
    exact parse_exact h

theorem bad_length (fmt : Bin) {n : Nat} (bound : n < 256 ^ bytes fmt)
    (bs : Bytes) (bad : n ≠ bs.length) :
    parseBin (tag fmt :: (field true (bytes fmt) n ++ bs)) =
      .error (4 + bytes fmt + min n bs.length) := by
  rw [parseBin,tag_iff.mpr rfl]
  simp only [read_field true bound,ite_eq_right bad]

theorem short_length (fmt : Bin) {bs : Bytes} (short : bs.length < bytes fmt) :
    parseBin (tag fmt :: bs) = .error 3 := by
  rw [parseBin,tag_iff.mpr rfl]
  simp [read,Nat.not_le.mpr short]

theorem route_size (mode : Bool) : (route mode).length = 3 := rfl

theorem binary_size (fmt : Bin) (bs : Bytes) :
    (binary fmt bs).length = bytes fmt + bs.length + 1 := by
  rw [binary,List.length_cons,List.length_append,field_size]

theorem peel_iff {mode : Bool} {packet bin : Bytes} :
    peel mode packet = some bin ↔
    3 + bin.length < maxFrame ∧ packet = wrap (route mode ++ bin) := by
  constructor
  · intro h
    simp only [peel,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨⟨n,body⟩,hread,h⟩ := h
    dsimp only at h
    split at h
    · rename_i hcheck
      obtain ⟨size,rfl,head⟩ := hcheck
      cases h
      have shape : route mode ++ body.drop 3 = body := by
        rw [← head,List.take_append_drop]
      have length := congrArg List.length shape
      rw [List.length_append,route_size] at length
      rw [length,shape,wrap]
      exact ⟨size,(read_iff.mp hread).2⟩
    · contradiction
  · rintro ⟨h,rfl⟩
    have size : (route mode ++ bin).length < maxFrame := by
      rw [List.length_append,route_size]
      exact h
    have bound : (route mode ++ bin).length < 256 ^ 4 := Nat.lt_trans size (by decide)
    rw [wrap,peel,read_field false bound]
    simp only [Option.bind_eq_bind,Option.bind_some,size,true_and]
    rw [ite_eq_left (show (route mode ++ bin).take 3 = route mode from rfl)]
    rfl

theorem routed {mode : Bool} {fmt : Bin} {bs : Bytes} (h : admissible fmt bs) :
    peel mode (frame mode fmt bs) = some (binary fmt bs) := by
  apply peel_iff.mpr
  refine ⟨?_,rfl⟩
  rw [binary_size]
  have bound := h.2
  omega

theorem parse_frame {mode : Bool} {packet bs : Bytes} :
    (∃ inner, peel mode packet = some inner ∧ parseBin inner = .ok bs) ↔
    ∃ fmt, admissible fmt bs ∧ packet = frame mode fmt bs := by
  constructor
  · rintro ⟨inner,h,b⟩
    obtain ⟨fmt,n,rfl⟩ := bin_iff.mp b
    obtain ⟨size,eq⟩ := peel_iff.mp h
    rw [binary_size] at size
    exact ⟨fmt,⟨n,by omega⟩,eq⟩
  · rintro ⟨fmt,h,rfl⟩
    exact ⟨_,routed h,parse_exact h.1⟩

theorem serve_frame (k : Handler) (mode : Bool) {fmt : Bin} {bs : Bytes}
    (h : admissible fmt bs) :
    serve k mode (frame mode fmt bs) = some (payload k mode bs) := by
  rw [serve,routed h]
  simp only [Option.bind_eq_bind,Option.bind_some,parse_exact h.1]
  rfl

theorem admitted {bs : Bytes} : admissible .long bs ↔ bs.length ≤ limit := by
  change (bs.length < 4294967296 ∧ 4 + 4 + bs.length < 16777216) ↔ bs.length ≤ 16777207
  omega

end Octets
