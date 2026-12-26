import Closure

namespace Refine

inductive Answer where
  | num (x : UInt64)
  | bit (b : Bool)
  deriving DecidableEq

def Answer.ty : Answer → Zyme.Ty
  | .num _ => .num
  | .bit _ => .bit

structure Example where
  args : List UInt64
  expected : Answer
  deriving DecidableEq

abbrev Tests := List Example

structure Model where
  arity : Nat
  ty : Zyme.Ty
  eval : List UInt64 → Option Answer

def Fits (m : Model) (x : Example) : Prop :=
  x.expected.ty = m.ty ∧ x.args.length = m.arity ∧ m.eval x.args = some x.expected

instance (m : Model) (x : Example) : Decidable (Fits m x) := by unfold Fits; infer_instance

def Agrees (m : Model) (xs : Tests) := ∀ x ∈ xs, Fits m x

def Trained (m : Model) (history : Tests) : Prop :=
  2 ≤ history.length ∧ history.length ≤ 16 ∧ 1 ≤ m.arity ∧ m.arity ≤ 8 ∧ Agrees m history

def Counter (m : Model) (x : Example) (observed : Option Answer) :=
  x.expected.ty = m.ty ∧ x.args.length = m.arity ∧
  m.eval x.args = observed ∧ observed ≠ some x.expected

inductive Report where
  | pass (count : Nat)
  | fault (code position : Nat)
  | miss (position : Nat) (observed : Option Answer) (retained : Option Tests)
  deriving DecidableEq

def retain (history : Tests) (x : Example) : Option Tests :=
  if 0 < history.length ∧ history.length < 16 then some (history ++ [x]) else none

def inspect (m : Model) (history : Tests) (i : Nat) (x : Example) : Option Report :=
  if x.expected.ty ≠ m.ty then some (.fault 3 i)
  else if x.args.length ≠ m.arity then some (.fault 25 x.args.length)
  else
    let got := m.eval x.args
    if got = some x.expected then none else some (.miss i got (retain history x))

def scan (m : Model) (history : Tests) (i : Nat) : Tests → Report
  | [] => .pass i
  | x :: xs =>
    match inspect m history i x with
    | none => scan m history (i+1) xs
    | some issue => issue

def check (m : Model) (history xs : Tests) : Report :=
  if xs.length > 4096 then .fault 4 xs.length
  else if xs.isEmpty then .fault 25 0
  else scan m history 0 xs

theorem agrees_cons {m : Model} {x : Example} {xs : Tests} :
    Agrees m (x::xs) ↔ Fits m x ∧ Agrees m xs := by simp [Agrees]

theorem agrees_append {m : Model} {xs ys : Tests} :
    Agrees m (xs ++ ys) ↔ Agrees m xs ∧ Agrees m ys := by
  simp [Agrees,or_imp,forall_and]

theorem inspect_ok {m : Model} {x : Example} (history : Tests) (i : Nat) :
    inspect m history i x = none ↔ Fits m x := by
  unfold inspect Fits
  split <;> simp_all <;> split <;> simp_all <;> split <;> simp_all

theorem inspect_miss {m : Model} {x : Example} {h : Tests} {i j : Nat}
    {got : Option Answer} {saved : Option Tests} :
    inspect m h i x = some (.miss j got saved) ↔
    j = i ∧ Counter m x got ∧ saved = retain h x := by
  unfold inspect Counter
  split
  · simp_all
  split
  · simp_all
  dsimp only
  split
  · simp_all
  · constructor
    · intro eq
      cases eq
      exact ⟨rfl,⟨by simp_all,by simp_all,rfl,by assumption⟩,rfl⟩
    · rintro ⟨rfl,⟨_,_,rfl,_⟩,rfl⟩
      rfl

theorem scan_pass {m : Model} {h xs : Tests} {i n : Nat} :
    scan m h i xs = .pass n ↔ Agrees m xs ∧ n = i + xs.length := by
  induction xs generalizing i with
  | nil => simp [scan,Agrees,eq_comm]
  | cons x xs ih =>
    rw [scan,agrees_cons,List.length_cons]
    cases eq : inspect m h i x with
    | none =>
      have ok := (inspect_ok _ _).mp eq
      simpa [ok,Nat.add_assoc,Nat.add_comm,Nat.add_left_comm] using ih (i := i+1)
    | some result =>
      have bad : ¬Fits m x := by simp [← inspect_ok h i,eq]
      have ne : result ≠ .pass n := by
        intro f
        subst result
        unfold inspect at eq
        split at eq <;> simp_all <;> split at eq <;> simp_all <;> split at eq <;> simp_all
      simp [bad,ne]

theorem prefix_ok {m : Model} {xs : Tests} (ok : Agrees m xs)
    (h tail : Tests) (i : Nat) :
    scan m h i (xs ++ tail) = scan m h (i+xs.length) tail := by
  induction xs generalizing i with
  | nil => simp
  | cons x xs ih =>
    obtain ⟨yes,rest⟩ := agrees_cons.mp ok
    rw [List.cons_append,scan,(inspect_ok h i).mpr yes]
    simpa [Nat.add_assoc,Nat.add_comm,Nat.add_left_comm] using ih rest (i+1)

theorem scan_miss {m : Model} {h xs : Tests} {i j : Nat} {got : Option Answer}
    {saved : Option Tests} :
    scan m h i xs = .miss j got saved ↔
      ∃ front x tail, xs = front ++ x :: tail ∧ Agrees m front ∧
        j = i + front.length ∧ Counter m x got ∧ saved = retain h x := by
  constructor
  · induction xs generalizing i with
    | nil => intro bad; contradiction
    | cons x xs ih =>
      rw [scan]
      cases eq : inspect m h i x with
      | none =>
        intro rest
        obtain ⟨pre,y,tail,rfl,ok,idx,miss,kept⟩ := ih rest
        exact ⟨x::pre,y,tail,rfl,agrees_cons.mpr ⟨(inspect_ok h i).mp eq,ok⟩,
          by rw [List.length_cons]; omega,miss,kept⟩
      | some r =>
        intro failed
        change r = .miss j got saved at failed
        subst r
        obtain ⟨idx,miss,kept⟩ := inspect_miss.mp eq
        exact ⟨[],x,xs,rfl,by simp [Agrees],idx,miss,kept⟩
  · rintro ⟨front,x,tail,rfl,ok,idx,miss,kept⟩
    rw [prefix_ok ok,scan,inspect_miss.mpr ⟨idx,miss,kept⟩]

theorem check_pass {m : Model} {h xs : Tests} {n : Nat} :
    check m h xs = .pass n ↔
      0 < xs.length ∧ xs.length ≤ 4096 ∧ Agrees m xs ∧ n = xs.length := by
  unfold check
  split
  · simp_all; omega
  split
  · simp_all [List.isEmpty_iff]
  · rename_i count more
    have positive := List.length_pos_iff.mpr (List.isEmpty_eq_false_iff.mp (by simpa using more))
    simp [scan_pass,positive,Nat.le_of_not_lt count]

theorem first {m : Model} {h xs : Tests} {i : Nat} {got : Option Answer}
    {saved : Option Tests} :
    check m h xs = .miss i got saved ↔
      xs.length ≤ 4096 ∧ ∃ front x tail, xs = front ++ x :: tail ∧
        Agrees m front ∧ i = front.length ∧ Counter m x got ∧ saved = retain h x := by
  unfold check
  split
  · rename_i tooMany
    simp [Nat.not_le.mpr tooMany]
  split
  · rename_i empty
    rw [List.isEmpty_iff.mp empty]
    simp
  · rename_i bound _
    simp [scan_miss,Nat.le_of_not_lt bound]

end Refine
