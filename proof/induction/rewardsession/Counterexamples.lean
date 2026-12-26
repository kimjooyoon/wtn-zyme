import SessionTrace

namespace RewardSession

open RewardRead

structure Evidence where
  startup : Signal
  old : List Record
  single : Record
  fresh : List Record
  deriving DecidableEq

def evidence (s : Sample) : Evidence := ⟨s.startup,s.old,s.single,s.fresh⟩

def replace (s : Sample) (e : Evidence) : Sample :=
  { s with startup := e.startup,old := e.old,single := e.single,fresh := e.fresh }

theorem altered {s : Sample} (ok : checked s = true) {e : Evidence}
    (changed : e ≠ evidence s) : checked (replace s e) = false := by
  obtain ⟨_,_,_,a,_,_,_,b,c,d⟩ := of_decide_eq_true ok
  apply Bool.eq_false_iff.mpr
  intro hit
  obtain ⟨_,_,_,w,_,_,_,x,y,z⟩ := of_decide_eq_true hit
  apply changed
  cases e
  simp only [replace,route] at w x y z
  simp only [route] at b
  simp only [evidence,Evidence.mk.injEq]
  exact ⟨w.symm.trans a,x.symm.trans b,(List.cons.inj (y.symm.trans c)).1,z.symm.trans d⟩

def mutations (s : Sample) : List Evidence :=
  let e := evidence s
  let edit := fun i f => {e with old := e.old.modify i f}
  let change := fun i (f : Reply → Reply) => edit i fun r => (r.1,f r.2)
  [ {e with startup := none},
    change 4 (fun r => {r with retryPayment := true}),
    change 5 (fun r => {r with error := first s.challenge}),
    change 5 (fun r => {r with row := s.single.2.row}),
    change 6 (fun r => {s.single.2 with id := r.id}),
    change 7 (fun r => {r with id := r.id + 1}),
    edit 8 (fun r => ((r.1 + 1) % 3,r.2)),
    {e with old := e.old.drop 1},
    {e with single := (0,⟨109,s.startup,false,none⟩)},
    {e with single := (0,⟨109,none,false,typed [6,100,4,96]⟩)},
    {e with fresh := e.fresh.reverse},
    {e with fresh := e.fresh ++ [s.single]} ]

def distinct (s : Sample) :=
  (mutations s).all fun e => decide (e ≠ evidence s)

theorem rejects {s : Sample} (ok : checked s = true) (malformed : distinct s = true) :
    ∀ e ∈ mutations s, checked (replace s e) = false :=
  fun _ h => altered ok (of_decide_eq_true (List.all_eq_true.mp malformed _ h))

theorem all_bad {xs : List Sample} (ok : xs.all checked = true)
    (bad : xs.all distinct = true) :
    ∀ s ∈ xs, ∀ e ∈ mutations s, checked (replace s e) = false :=
  fun _ h => rejects (List.all_eq_true.mp ok _ h) (List.all_eq_true.mp bad _ h)

end RewardSession
