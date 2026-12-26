import PriceLink

namespace Price

open Grouped

abbrev Entry := UInt64 × UInt8
abbrev Engine := Pair → Item → Option Pair
abbrev Charge := Pair → UInt64 → UInt64 → Option (List Nat)

def item (x : Entry) : Item := (x.1.toNat,decide (x.2 = 1))
def enabled (x : Entry) : Bool := decide (x.2.toNat ≤ 1)

def compiled (t : Table) : Engine := fun s x => unpack (execute t (arg s x))
def source (p : Zyme.Packet) : Engine := fun s x => unpack (words (Zyme.invoke p (arg s x)))

def exactStep (f : Engine) : Prop :=
  ∀ s x, fits s → x.1 < limit → f s x = step s x

def exactCharge (g : Charge) : Prop :=
  ∀ s, fits s → ∀ e a, g s e a = spend s e.toNat a.toNat

def charge : Charge := fun s e a => spend s e.toNat a.toNat

def sourceCharge (q : Snapshot.Sample) : Charge := fun s e a =>
  let c := UInt64.ofNat s.1
  let k := UInt64.ofNat s.2
  Snapshot.includePrice c k (Snapshot.run (Snapshot.inject c k e) a q.src)

theorem compiled_step {b : Source} {p : Zyme.Packet} {t : Table} (ok : Linked b p t) :
    exactStep (compiled t) := delta ok

theorem source_step {b : Source} {p : Zyme.Packet} {t : Table} (ok : Linked b p t) :
    exactStep (source p) := by
  intro s x hs hx
  rw [source,← (ok.2.2 _).1,delta ok s x hs hx]

theorem compiled_charge {q : Snapshot.Sample} {t : Table} (ok : Projected q t) :
    exactCharge (quote t) := fun _ => quote_exact ok

theorem source_charge {q : Snapshot.Sample} {t : Table} (ok : Projected q t) :
    exactCharge (sourceCharge q) := by
  obtain ⟨⟨_,_,_,_,_,_,sem⟩,_⟩ := ok
  intro s hs e a
  obtain ⟨eq,price⟩ := sem (Snapshot.inject (UInt64.ofNat s.1) (UInt64.ofNat s.2) e) a
  rw [sourceCharge,eq]
  exact price.trans (by
    change spend ((UInt64.ofNat s.1).toNat,(UInt64.ofNat s.2).toNat) e.toNat a.toNat = _
    rw [UInt64.toNat_ofNat_of_lt' hs.1,UInt64.toNat_ofNat_of_lt' hs.2])

def collect (f : Engine) (s : Pair) : List Entry → Except Nat Pair
  | [] => .ok s
  | x :: xs =>
    if enabled x then
      match f s (item x) with
      | none => .error 7
      | some u => collect f u xs
    else .error 27

theorem step_fits {s u : Pair} {x : Item} (h : step s x = some u) : fits u := by
  unfold step at h
  split at h
  · cases h
    assumption
  · contradiction

theorem collect_same {f : Engine} (hf : exactStep f) (s : Pair) (xs : List Entry) (hs : fits s) :
    collect f s xs = collect step s xs := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    rw [collect,collect,hf s (item x) hs x.1.toNat_lt_size]
    cases h : step s (item x) with
    | none => rfl
    | some u => simp only [ih u (step_fits h)]

theorem collect_fits {s u : Pair} {xs : List Entry} (hs : fits s)
    (h : collect step s xs = .ok u) : fits u := by
  induction xs generalizing s with
  | nil => cases h; exact hs
  | cons x xs ih =>
    rw [collect] at h
    split at h
    · split at h
      · contradiction
      · rename_i v hv
        exact ih (step_fits hv) h
    · contradiction

theorem resume (f : Engine) (s : Pair) (xs ys : List Entry) :
    collect f s (xs ++ ys) = (collect f s xs).bind (fun u => collect f u ys) := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    rw [List.cons_append,collect,collect]
    cases enabled x <;> cases f s (item x) <;> first | rfl | exact ih _

theorem bad_flag {f : Engine} {s u : Pair} {xs : List Entry} {x : Entry}
    (hp : collect f s xs = .ok u) (bad : enabled x = false) (tail : List Entry) :
    collect f s (xs ++ x :: tail) = .error 27 := by
  rw [resume,hp]
  simp [Except.bind,collect,bad]

theorem overflow {f : Engine} (hf : exactStep f) {s u : Pair} {xs : List Entry} {x : Entry}
    (hs : fits s) (hp : collect f s xs = .ok u) (ok : enabled x = true)
    (bad : ¬ fits (add u (item x))) (tail : List Entry) :
    collect f s (xs ++ x :: tail) = .error 7 := by
  rw [collect_same hf _ _ hs] at hp ⊢
  rw [resume,hp]
  simp [Except.bind,collect,ok,step,bad]

def amount (s : Pair) (xs : List Entry) := total s (xs.map item)

theorem collect_total {f : Engine} (hf : exactStep f) {s : Pair} (hs : fits s)
    {xs : List Entry} (good : xs.all enabled = true) :
    collect f s xs =
      if fits (amount s xs) then .ok (amount s xs) else .error 7 := by
  rw [collect_same hf _ _ hs]
  have bridge : collect step s xs = (match run s (xs.map item) with
    | some u => .ok u
    | none => .error 7) := by
    induction xs generalizing s with
    | nil => rfl
    | cons x xs ih =>
      obtain ⟨valid,rest⟩ := Bool.and_eq_true_iff.mp good
      rw [collect,ite_eq_left valid,List.map_cons,run]
      cases h : step s (item x) with
      | none => rfl
      | some u => exact ih (step_fits h) rest
  rw [bridge,exact_run s _ hs,amount]
  by_cases h : fits (total s (xs.map item)) <;> simp [h]

theorem cost_limit (xs : List Entry) :
    fits (amount (0,0) xs) ↔ (amount (0,0) xs).1 < limit := by
  have bounded := no_overdraw (xs.map item)
  exact ⟨And.left,fun h => ⟨h,Nat.lt_of_le_of_lt bounded h⟩⟩

structure Group where
  entries : List Entry
  earned : UInt64
  has : UInt64

def finishGroup (g : Charge) (withQuote : Bool) (x : Group) (s : Pair) :
    Except Nat (List Nat) :=
  if withQuote then
    match g s x.earned x.has with
    | some r => .ok r
    | none => .error 7
  else .ok [s.1,s.2]

def group (f : Engine) (g : Charge) (withQuote : Bool) (x : Group) :=
  (collect f (0,0) x.entries).bind (finishGroup g withQuote x)

theorem group_same {f : Engine} {g : Charge} (hf : exactStep f) (hg : exactCharge g)
    (withQuote : Bool) : group f g withQuote = group step charge withQuote := by
  funext x
  rw [group,group,collect_same hf _ _ (by decide)]
  cases h : collect step (0,0) x.entries with
  | error => rfl
  | ok u =>
    have safe := collect_fits (by decide) h
    simp only [Except.bind,finishGroup,hg _ safe,charge]

theorem group_total {f : Engine} {g : Charge} (hf : exactStep f) (hg : exactCharge g)
    (withQuote : Bool) (x : Group) (ok : x.entries.all enabled = true) :
    let s := amount (0,0) x.entries
    group f g withQuote x =
      if s.1 < limit then finishGroup charge withQuote x s else .error 7 := by
  rw [group_same hf hg,group,collect_total (fun _ _ _ _ => rfl) (by decide) ok]
  dsimp only
  simp only [cost_limit]
  split <;> rfl

end Price
