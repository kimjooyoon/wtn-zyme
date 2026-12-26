import TapeBounds

namespace TapeProof
open Book (Event Row run)
open Octets (Bytes field read read_field field_size)

def select : Nat → List Nat → List Nat
  | _,[] => []
  | m,x::xs =>
    let rest := select (m/2) xs
    if m%2 = 1 then x::rest else rest

theorem selection {ws : List Nat} {ns : Row} (h : Fit ws ns) (m : Nat) :
    Fit (select m ws) (select m ns) := by
  induction ws generalizing ns m with
  | nil => cases ns with
    | nil => exact h
    | cons => exact False.elim h
  | cons w ws ih =>
    cases ns with
    | nil => exact False.elim h
    | cons n ns =>
      have rest := ih h.2 (m / 2)
      by_cases p : m % 2 = 1
      · simp only [select,ite_eq_left p]
        exact ⟨h.1,rest⟩
      · simpa only [select,ite_eq_right p] using rest

def pack : List Nat → Row → Bytes
  | w::ws,n::ns => field false w n ++ pack ws ns
  | _,_ => []

def unpack : List Nat → Bytes → Option (Row × Bytes)
  | [],xs => some ([],xs)
  | w::ws,xs => do
    let (n,tail) ← read false w xs
    let (ns,rest) ← unpack ws tail
    return (n::ns,rest)

theorem packed_size {ws : List Nat} {ns : Row} (h : Fit ws ns) :
    (pack ws ns).length = ws.sum := by
  induction ws generalizing ns with
  | nil => cases ns <;> rfl
  | cons w ws ih =>
    cases ns with
    | nil => exact False.elim h
    | cons n ns => rw [pack,List.length_append,field_size,ih h.2,List.sum_cons]

theorem unpack_pack {ws : List Nat} {ns : Row} (h : Fit ws ns) (tail : Bytes) :
    unpack ws (pack ws ns ++ tail) = some (ns,tail) := by
  induction ws generalizing ns with
  | nil => cases ns with
    | nil => rfl
    | cons => exact False.elim h
  | cons w ws ih =>
    cases ns with
    | nil => exact False.elim h
    | cons n ns =>
      simp [pack,unpack,read_field false h.1,ih h.2]

def emit (m : Nat) (rows : List Row) : Bytes :=
  rows.flatMap fun r => pack (select m widths) (select m r)

def recover (ws : List Nat) : Nat → Bytes → Option (List Row)
  | 0,xs => if xs = [] then some [] else none
  | n+1,xs => do
    let (r,tail) ← unpack ws xs
    return r :: (← recover ws n tail)

def Exact (m n : Nat) (bytes : Bytes) (rows : List Row) :=
  bytes.length = n * (select m widths).sum ∧
  recover (select m widths) n bytes = some (rows.map (select m))

theorem exact_columns (m : Nat) {rows : List Row} (h : ∀ r ∈ rows, Fit widths r) :
    Exact m rows.length (emit m rows) rows := by
  induction rows with
  | nil => simp [Exact,recover,emit]
  | cons r rs ih =>
    obtain ⟨a,b⟩ := List.forall_mem_cons.mp h
    have chosen := selection a m
    obtain ⟨size,back⟩ := ih b
    have head : emit m (r::rs) = pack (select m widths) (select m r) ++ emit m rs := rfl
    unfold Exact
    rw [head,List.length_cons]
    constructor
    · rw [List.length_append,packed_size chosen,size,Nat.succ_mul,Nat.add_comm]
    · simp [recover,unpack_pack chosen,back]

theorem appended (m : Nat) (log es : List Event) (len : log.length + es.length ≤ Book.limit) :
    Exact m es.length (emit m (Book.compactRun (Book.Streaming.replay {} log) es))
      (run (run {} log).1 es).2 := by
  rw [← Book.retirement_sound (compact_aligned log) es]
  simpa only [Book.row_count] using exact_columns m (appended_fit log es len)

theorem inspected (m : Nat) (log es : List Event) (len : log.length ≤ Book.limit) :
    Exact m es.length (emit m (es.map (Book.Streaming.inspect (Book.Streaming.replay {} log))))
      (es.map (Book.Streaming.inspect (run {} log).1)) := by
  have h : ∀ r ∈ es.map (Book.Streaming.inspect (run {} log).1), Fit widths r := by
    intro r mem
    obtain ⟨e,_,rfl⟩ := List.mem_map.mp mem
    exact inspect_fit log len e
  rw [show Book.Streaming.inspect (Book.Streaming.replay {} log) =
    Book.Streaming.inspect (run {} log).1 from funext (inspect_equal log)]
  simpa only [List.length_map] using exact_columns m h

theorem replay_reads (m : Nat) (log es : List Event) (len : log.length ≤ Book.limit) :
    Exact m es.length
      (emit m (es.map (Book.Streaming.inspect (Book.Streaming.replay {} (Book.Streaming.entries {} log)))))
      (es.map (Book.Streaming.inspect (run {} log).1)) := by
  obtain ⟨state,_,small⟩ := Book.Streaming.projection {} log
  have h := inspected m (Book.Streaming.entries {} log) es (Nat.le_trans small len)
  rw [state] at h
  exact h

theorem parsed_result {xs : Bytes} {m : Nat} {es : List Event} (h : parse xs = .inr (m,es)) :
    Exact m es.length (emit m (Book.compactRun {} es)) (run {} es).2 := by
  exact appended m [] es (by simpa using (parse_iff.mp h).2.2.1)

end TapeProof
