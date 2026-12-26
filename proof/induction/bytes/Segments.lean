import GroupCodec

namespace Octets

open Price

def pack (mode : Bool) (xs : List Group) : Bytes := xs.flatMap (encode mode)
def Ready (mode : Bool) (xs : List Group) : Prop := ∀ x ∈ xs, valid mode x

theorem ready_cons {mode : Bool} {x : Group} {xs : List Group} :
    Ready mode (x::xs) ↔ valid mode x ∧ Ready mode xs := by
  simp [Ready]

theorem encode_pos (mode : Bool) (x : Group) : 0 < (encode mode x).length := by
  rw [encode_size]
  omega

theorem pack_size (mode : Bool) (xs : List Group) : 4 * xs.length ≤ (pack mode xs).length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    unfold pack at *
    rw [List.flatMap_cons,List.length_append,encode_size,List.length_cons]
    omega

theorem one {mode : Bool} {x : Group} (ok : valid mode x) (xs : List Group) (bs : Bytes) :
    decode mode (pack mode (x::xs) ++ bs) = some (x,pack mode xs ++ bs) :=
  decode_iff.mpr ⟨ok,by simp [pack]⟩

theorem proper {mode : Bool} {x : Group} (h : valid mode x)
    {n : Nat} (lt : n < (encode mode x).length) :
    decode mode ((encode mode x).take n) = none := by
  cases eq : decode mode ((encode mode x).take n) with
  | none => rfl
  | some pair =>
    obtain ⟨y,r⟩ := pair
    obtain ⟨ok,pfx⟩ := decode_iff.mp eq
    have h₁ : decode mode (encode mode x) = some (x,[]) :=
      decode_iff.mpr ⟨h,by simp⟩
    have h₂ : decode mode (encode mode x) = some (y,r ++ (encode mode x).drop n) := by
      apply decode_iff.mpr
      refine ⟨ok,?_⟩
      rw [← List.append_assoc,← pfx,List.take_append_drop]
    have empty := (congrArg Prod.snd (Option.some.inj (h₂.symm.trans h₁)))
    have he : (encode mode x).drop n = [] := (List.append_eq_nil_iff.mp empty).2
    have size := congrArg List.length he
    rw [List.length_drop,List.length_nil] at size
    omega

def Split (mode : Bool) (bs : Bytes) (xs : List Group) (r : Bytes) : Prop :=
  Ready mode xs ∧ bs = pack mode xs ++ r ∧ decode mode r = none

theorem decomposition (mode : Bool) (bs : Bytes) : ∃ xs r, Split mode bs xs r := by
  induction h : bs.length using Nat.strongRecOn generalizing bs with
  | ind n ih =>
    cases d : decode mode bs with
    | none => exact ⟨[],bs,by simp [Split,Ready,pack,d]⟩
    | some pair =>
      obtain ⟨x,t⟩ := pair
      obtain ⟨ok,rfl⟩ := decode_iff.mp d
      have lt : t.length < n := by
        rw [List.length_append] at h
        have := encode_pos mode x
        omega
      obtain ⟨xs,r,ready,eq,last⟩ := ih _ lt t rfl
      exact ⟨x::xs,r,ready_cons.mpr ⟨ok,ready⟩,by rw [eq]; simp [pack],last⟩

theorem unique {mode : Bool} {bs r t : Bytes} {xs ys : List Group}
    (p : Split mode bs xs r) (q : Split mode bs ys t) : xs = ys ∧ r = t := by
  induction xs generalizing bs ys with
  | nil =>
    have base : bs = r := p.2.1
    subst bs
    have last := p.2.2
    cases ys with
    | nil =>
      have : r = t := q.2.1
      exact ⟨rfl,this⟩
    | cons y ys =>
      have d := one (ready_cons.mp q.1).1 ys t
      rw [← q.2.1] at d
      exact False.elim (by rw [last] at d; contradiction)
  | cons x xs ih =>
    obtain ⟨ready,rfl,last⟩ := p
    obtain ⟨hx,hxs⟩ := ready_cons.mp ready
    have d := one hx xs r
    rw [q.2.1] at d
    cases ys with
    | nil =>
      have : decode mode (pack mode [] ++ t) = none := q.2.2
      rw [this] at d
      contradiction
    | cons y ys =>
      obtain ⟨hy,hys⟩ := ready_cons.mp q.1
      rw [one hy] at d
      obtain ⟨rfl,eq⟩ := Prod.mk.inj (Option.some.inj d)
      obtain ⟨rfl,rfl⟩ := ih (bs := pack mode xs ++ r) (ys := ys)
        ⟨hxs,rfl,last⟩ ⟨hys,eq.symm,q.2.2⟩
      exact ⟨rfl,rfl⟩

def endReply (i : Nat) (bs : Bytes) : Reply :=
  if bs.isEmpty then .ok [] else .error 9 i

def consume (handler : Handler) (mode : Bool) : Nat → Nat → Bytes → Reply
  | 0, i, bs => endReply i bs
  | fuel+1, i, bs =>
    match decode mode bs with
    | none => endReply i bs
    | some (x,rest) =>
      join (entry handler mode i x) (consume handler mode fuel (i+1) rest)

def stream (handler : Handler) (mode : Bool) (bs : Bytes) :=
  consume handler mode bs.length 0 bs

theorem exhausted (k : Handler) (mode : Bool) (fuel i : Nat) {r : Bytes}
    (last : decode mode r = none) : consume k mode fuel i r = endReply i r := by
  cases fuel <;> simp [consume,last]

theorem join_empty (r : Reply) : join (.ok []) r = r ∧ join r (.ok []) = r := by
  cases r <;> simp [join]

theorem resume (k : Handler) (mode : Bool) (i fuel : Nat) {xs : List Group} (r : Bytes)
    (ready : Ready mode xs) (enough : xs.length ≤ fuel) :
    consume k mode fuel i (pack mode xs ++ r) =
      join (batch k mode i xs) (consume k mode (fuel-xs.length) (i+xs.length) r) := by
  induction xs generalizing i fuel with
  | nil => simp [pack,batch,(join_empty _).1]
  | cons x xs ih =>
    obtain ⟨hx,hxs⟩ := ready_cons.mp ready
    cases fuel with
    | zero => contradiction
    | succ fuel =>
      rw [consume,one hx]
      simp only [ih (i+1) fuel hxs (Nat.le_of_succ_le_succ enough),batch,join_assoc,
        List.length_cons,Nat.succ_sub_succ_eq_sub]
      rw [show i+1+xs.length = i+(xs.length+1) by omega]

theorem stream_split (k : Handler) {mode : Bool} {bs r : Bytes} {xs : List Group}
    (h : Split mode bs xs r) :
    stream k mode bs = join (batch k mode 0 xs) (endReply xs.length r) := by
  obtain ⟨ready,rfl,last⟩ := h
  have bound : xs.length ≤ (pack mode xs ++ r).length := by
    have := pack_size mode xs
    rw [List.length_append]
    omega
  rw [stream,resume k _ _ _ _ ready bound,exhausted _ _ _ _ last,Nat.zero_add]

theorem complete (k : Handler) {mode : Bool} {xs : List Group} (ready : Ready mode xs) :
    stream k mode (pack mode xs) = batch k mode 0 xs := by
  rw [stream_split k (xs := xs) (r := []) ⟨ready,by simp,rfl⟩]
  exact (join_empty _).2

theorem accepted (k : Handler) {mode : Bool} {bs : Bytes} {out : List Nat} :
    stream k mode bs = .ok out ↔
    ∃ xs, Ready mode xs ∧ bs = pack mode xs ∧ batch k mode 0 xs = .ok out := by
  constructor
  · intro h
    obtain ⟨xs,r,d⟩ := decomposition mode bs
    rw [stream_split k d] at h
    cases r with
    | nil =>
      rw [show endReply xs.length [] = .ok [] from rfl,(join_empty _).2] at h
      exact ⟨xs,d.1,by simpa using d.2.1,h⟩
    | cons b r =>
      cases eq : batch k mode 0 xs <;> rw [eq] at h <;> contradiction
  · rintro ⟨xs,h,rfl,eq⟩
    rw [complete k h,eq]

theorem truncated (k : Handler) {mode : Bool} {xs : List Group} (ready : Ready mode xs)
    {x : Group} (h : valid mode x) {n : Nat}
    (lo : 0 < n) (hi : n < (encode mode x).length) :
    stream k mode (pack mode xs ++ (encode mode x).take n) =
      join (batch k mode 0 xs) (.error 9 xs.length) := by
  rw [stream_split k (xs := xs) ⟨ready,rfl,proper h hi⟩]
  have nonempty : ¬ ((encode mode x).take n).isEmpty = true := by
    rw [List.isEmpty_iff]
    intro eq
    have len := congrArg List.length eq
    rw [List.length_take_of_le (Nat.le_of_lt hi),List.length_nil] at len
    omega
  rw [endReply,ite_eq_right nonempty]

end Octets
