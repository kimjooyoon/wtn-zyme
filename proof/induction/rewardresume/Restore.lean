import BoundReceipt

namespace RewardResume

open Book Rewards RewardFlow

abbrev Key := Nat × Nat

def transfers (xs : List Event) := xs.filter fun e => e.op == 7

def tags (source : Nat) (ids : Row) := ids.map fun id => (source,id)

def pack (source : Nat) (ks : List Key) := source :: ks.map Prod.snd

def rebuild (source : Nat) (log : List Event) (ks : List Key) : Journal :=
  ⟨source,(run {} log).1,(List.zipWith recover ks (transfers log)).reverse⟩

def load (source : Nat) (log : List Event) : Row → Option Journal
  | [] => none
  | src :: ids =>
    let ks := tags src ids
    if src = source ∧ (transfers log).length = ids.length ∧ ks.reverse.Nodup then
      some (rebuild src log ks)
    else none

def restore (source : Nat) (log : List Event) (trusted : List Key) (data : Row) :=
  (load source log data).bind fun s => if s.keys = trusted.reverse then some s else none

theorem zip_keys (ks : List Key) (es : List Event) (len : es.length = ks.length) :
    (List.zipWith recover ks es).map Payment.key = ks := by
  induction ks generalizing es with
  | nil => simp
  | cons k ks ih =>
    cases es with
    | nil => simp at len
    | cons e es =>
      rw [List.zipWith_cons_cons,List.map_cons,ih es (by simpa using len)]
      rfl

theorem loaded {source : Nat} {log : List Event} {data : Row} {s : Journal}
    (h : load source log data = some s) :
    s.source = source ∧ s.keys.Nodup ∧ (transfers log).length = s.keys.length ∧
    data = pack source s.keys.reverse ∧ s.book = (run {} log).1 := by
  cases data with
  | nil => simp [load] at h
  | cons src ids =>
    simp only [load] at h
    split at h
    · rename_i ok
      obtain ⟨rfl,len,nd⟩ := ok
      cases h
      have eq : (rebuild src log (tags src ids)).keys = (tags src ids).reverse := by
        simp only [Journal.keys,rebuild,List.map_reverse]
        rw [zip_keys _ _ (by simpa [tags] using len)]
      rw [eq]
      exact ⟨rfl,nd,by simpa [tags] using len,by simp [pack,tags,Function.comp_def],rfl⟩
    · contradiction

theorem authenticated {source : Nat} {log : List Event} {ks : List Key} {data : Row} {s : Journal}
    (h : restore source log ks data = some s) :
    load source log data = some s ∧ s.keys = ks.reverse ∧ data = pack source ks := by
  obtain ⟨t,ok,h⟩ := Option.bind_eq_some_iff.mp h
  split at h
  · rename_i same
    cases h
    have encoded := (loaded ok).2.2.2.1
    exact ⟨ok,same,by simpa [same] using encoded⟩
  · contradiction

theorem corrupt {source : Nat} {log : List Event} {ks : List Key} {data : Row}
    (h : data ≠ pack source ks) : restore source log ks data = none := by
  cases eq : restore source log ks data with
  | none => rfl
  | some s => exact False.elim (h (authenticated eq).2.2)

theorem torn {source : Nat} {log : List Event} {src : Nat} {ids : Row}
    (h : (transfers log).length ≠ ids.length) :
    load source log (src :: ids) = none := by simp [load,h]

theorem source_record (s : Journal) (e : Evidence) : (record s e).source = s.source := by
  unfold record
  split <;> rfl

theorem source_replay (s : Journal) (es : List Evidence) : (replay s es).source = s.source := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih => exact (ih (record s e)).trans (source_record _ _)

theorem same_source (s : Journal) (es : List Evidence) :
    tags s.source ((keys (selected s es)).map Prod.snd) = keys (selected s es) := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    have tail := ih (record s e)
    rw [source_record] at tail
    rw [selected]
    split
    · rename_i ok
      change (s.source,e.p.receipt) :: _ = e.p.key :: _
      rw [show (s.source,e.p.receipt) = e.p.key from
        congrArg (fun x => (x,e.p.receipt)) (authorized ok).1.1.symm]
      exact congrArg (List.cons e.p.key) tail
    · exact tail

theorem transfer_events (es : List Evidence) : transfers (events es) = events es := by
  induction es with
  | nil => rfl
  | cons e es ih =>
    change transfers (e.p.event :: events es) = e.p.event :: events es
    exact congrArg (List.cons e.p.event) ih

theorem journal (source : Nat) (pre : List Event) (es : List Evidence)
    (base : transfers pre = []) :
    let s := initial source pre
    rebuild source (batch source pre es) (keys (selected s es)) = replay s es := by
  have all : transfers (batch source pre es) = events (selected (initial source pre) es) := by
    unfold batch transfers
    rw [List.filter_append,show pre.filter (fun e => e.op == 7) = [] from base,List.nil_append]
    exact transfer_events _
  simp only [rebuild,all,RewardFlow.projected,recover_all]
  have src := source_replay (initial source pre) es
  have hist := history (initial source pre) es
  rw [show (initial source pre).history = [] from rfl,List.append_nil] at hist
  rw [←hist]
  let t := replay (initial source pre) es
  exact congrArg (fun a => Journal.mk a t.book t.history) src.symm

theorem restored (source : Nat) (pre : List Event) (es : List Evidence)
    (base : transfers pre = []) :
    let s := initial source pre
    let ks := keys (selected s es)
    load source (batch source pre es) (pack source ks) = some (replay s es) := by
  have nd := (no_duplicates (initial source pre) es List.nodup_nil).1
  have src := same_source (initial source pre) es
  rw [show (initial source pre).source = source from rfl] at src
  have len : (transfers (batch source pre es)).length =
      ((keys (selected (initial source pre) es)).map Prod.snd).length := by
    unfold batch transfers
    rw [List.filter_append,show pre.filter (fun e => e.op == 7) = [] from base,List.nil_append]
    rw [show List.filter (fun e => e.op == 7) (events _) = _ from transfer_events _]
    simp [keys,events]
  simp only [pack,load,src,nd,len,true_and,ite_true,journal source pre es base]

theorem exact_restore (source : Nat) (pre : List Event) (es : List Evidence)
    (base : transfers pre = []) (data : Row) :
    let s := initial source pre
    let ks := keys (selected s es)
    restore source (batch source pre es) ks data =
      if data = pack source ks then some (replay s es) else none := by
  dsimp only
  split
  · rename_i correct
    rw [correct,restore,restored source pre es base]
    have h := ledger_keys (initial source pre) es
    rw [show (initial source pre).keys = [] from rfl,List.append_nil] at h
    simp [h]
  · apply corrupt
    assumption

end RewardResume
