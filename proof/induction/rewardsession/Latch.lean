import Circuit

namespace RewardSession

open RewardRead

inductive Fault where
  | missing
  | mismatch
  deriving DecidableEq

abbrev Signal := Option Fault
abbrev Identity := UInt64 × UInt64

def inspect (trusted : Identity) (actual : Option Identity) : Signal :=
  match actual with
  | none => some .missing
  | some id => if id = trusted then none else some .mismatch

def first : List Signal → Signal
  | [] => none
  | none :: rest => first rest
  | some f :: _ => some f

def clean (trace : List Signal) := ∀ event ∈ trace, event = none

theorem trusted_only (id : Identity) (actual : Option Identity) :
    inspect id actual = none ↔ actual = some id := by
  cases actual <;> simp [inspect]

theorem exact_match (paths : List (Identity × Option Identity)) :
    clean (paths.map fun e => inspect e.1 e.2) ↔ ∀ e ∈ paths, e.2 = some e.1 := by
  constructor
  · exact fun good e h => (trusted_only _ _).mp (good _ (List.mem_map_of_mem h))
  · intro good event h
    obtain ⟨e,he,rfl⟩ := List.mem_map.mp h
    exact (trusted_only _ _).mpr (good e he)

theorem append (xs ys : List Signal) :
    first (xs ++ ys) = first (first xs :: ys) := by
  induction xs with
  | nil => rfl
  | cons x _ ih => cases x <;> simp only [List.cons_append,first,ih]

theorem no_fault (xs : List Signal) : first xs = none ↔ clean xs := by
  induction xs with
  | nil => simp [first,clean]
  | cons x _ ih => cases x <;> simp [first,ih,clean]

theorem observed (xs : List Signal) (f : Fault) :
    first xs = some f ↔ ∃ pre post, xs = pre ++ some f :: post ∧ clean pre := by
  constructor
  · induction xs with
    | nil => simp [first]
    | cons x xs ih =>
      cases x with
      | none =>
        intro h
        obtain ⟨pre,post,eq,ok⟩ := ih h
        exact ⟨none :: pre,post,by simp [eq],by simpa [clean] using ok⟩
      | some a =>
        simp only [first,Option.some.injEq]
        rintro rfl
        exact ⟨[],xs,rfl,by simp [clean]⟩
  · rintro ⟨pre,post,rfl,ok⟩
    rw [append,(no_fault _).mpr ok]
    rfl

theorem locked {xs : List Signal} {f : Fault} (failed : first xs = some f)
    (ys : List Signal) : first (xs ++ ys) = some f := by
  rw [append,failed]
  rfl

structure Request where
  slot : Nat
  id : Nat
  before : List Signal
  during : List Signal
  finish : List Signal

def gates (q : Request) := q.before ++ q.during ++ q.finish

structure Reply where
  id : Nat
  error : Signal
  retryPayment : Bool
  row : Zyme.Result
  deriving DecidableEq

def publish (q : Request) (seen : List Signal) (planned : Zyme.Result) : Reply :=
  match first (seen ++ gates q) with
  | some f => ⟨q.id,some f,false,none⟩
  | none => ⟨q.id,none,false,planned⟩

def serve (p : Zyme.Packet) (facts : Facts) (gross : UInt64)
    (seen : List Signal) (q : Request) :=
  publish q seen (Zyme.invoke p (input facts gross))

theorem fail_closed (q : Request) (seen : List Signal) (f : Fault)
    (failed : first (seen ++ gates q) = some f) (result : Zyme.Result) :
    publish q seen result = ⟨q.id,some f,false,none⟩ := by
  simp [publish,failed]

theorem all_slots {seen : List Signal} {f : Fault} (failed : first seen = some f)
    (later : List Signal) (q : Request) (result : Zyme.Result) :
    publish q (seen ++ later) result = ⟨q.id,some f,false,none⟩ :=
  fail_closed _ _ _ (locked (locked failed later) _) _

theorem same_failure {seen : List Signal} (failed : first seen ≠ none)
    (later : List Signal) (q r : Request) (id : q.id = r.id) (a b : Zyme.Result) :
    publish q seen a = publish r (seen ++ later) b := by
  cases h : first seen with
  | none => contradiction
  | some f => rw [fail_closed _ _ _ (locked h _) _,all_slots h,id]

theorem at_release (seen : List Signal) (q : Request)
    (ok : clean (seen ++ q.before ++ q.during)) {f : Fault}
    (late : first q.finish = some f) (planned : Zyme.Result) :
    publish q seen planned = ⟨q.id,some f,false,none⟩ := by
  apply fail_closed
  rw [gates,← List.append_assoc,← List.append_assoc,append,(no_fault _).mpr ok]
  exact late

theorem accepted_iff {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64)
    (seen : List Signal) (q : Request) :
    serve p f n seen q = ⟨q.id,none,false,typed (output f n)⟩ ↔
    clean seen ∧ clean (gates q) := by
  have h : clean seen ∧ clean (gates q) ↔ first (seen ++ gates q) = none := by
    simp only [no_fault,clean,List.mem_append]
    grind
  rw [h,serve,publish,(ok.2 f n).2.1]
  cases first (seen ++ gates q) <;> simp

theorem disclosed_iff {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64)
    (seen : List Signal) (q : Request) :
    (serve p f n seen q).row = typed [6,n,charge n,net n] ↔
    clean (seen ++ gates q) ∧ f.published ∧ f.own ∧ f.exists_ ∧ f.given ∧ f.payer ∧
    f.recipient ∧ f.distinct ∧ f.same ∧ Book.fee n.toNat < n.toNat := by
  rw [← no_fault,← disclose ok f n,serve,publish]
  cases first (seen ++ gates q) <;> simp [typed]

theorem reconnect {p : Zyme.Packet} (ok : Faithful p) (f : Facts) (n : UInt64)
    (q : Request) (restored : clean (gates q)) {seen : List Signal} {fault : Fault}
    (prior : first seen = some fault) :
    serve p f n seen q = ⟨q.id,some fault,false,none⟩ ∧
    serve p f n [] q = ⟨q.id,none,false,typed (output f n)⟩ :=
  ⟨fail_closed _ _ _ (locked prior _) _,(accepted_iff ok _ _ _ _).mpr ⟨by simp [clean],restored⟩⟩

end RewardSession
