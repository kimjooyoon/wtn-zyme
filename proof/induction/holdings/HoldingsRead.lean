import HoldingsTrace
import EventAudit

namespace Holdings

open Book Book.Held

structure Reply where
  cursor : Nat
  purse : Coins
  result : Part

structure Walk where
  actor : Nat
  start : Nat
  receipts : List Reply

namespace Walk

def parts (w : Walk) : List Part := w.receipts.map Reply.result

def links (w : Walk) :=
  some w.start :: w.parts.map Prod.snd = w.receipts.map (fun r => some r.cursor) ++ [none]

instance (w : Walk) : Decidable w.links := by unfold links; infer_instance

def reads (s : State) (w : Walk) :=
  ∀ r ∈ w.receipts, r.cursor < limit ∧ r.purse = s.balance w.actor

instance (s : State) (w : Walk) : Decidable (w.reads s) := by unfold reads; infer_instance

def checked (s : State) (w : Walk) :=
  decide (w.actor < limit ∧ w.start < limit ∧ w.links ∧ w.reads s) &&
  scan (catalog s w.actor) w.start w.parts

def items (w : Walk) := contents w.parts

end Walk

variable {s t : State} {w : Walk}

theorem aligned_reads (align : Aligned s t) (w : Walk) :
    w.checked s = w.checked t := by
  have eq : w.reads s = w.reads t := by simp only [Walk.reads,align.balances]
  unfold Walk.checked
  simp only [unchanged align,eq]

structure Exact (s : State) (w : Walk) : Prop where
  actor : w.actor < limit
  start : w.start < limit
  follow : w.links
  balances : w.reads s
  pages : scan (catalog s w.actor) w.start w.parts = true
  unique : ∀ ps, scan (catalog s w.actor) w.start ps = true → ps = w.parts
  rows : w.items = seek (catalog s w.actor) w.start
  nodup : (w.items.map Prod.fst).Nodup
  sorted : Ordered w.items
  included : ∀ id v, (id,v) ∈ w.items ↔
    s.claim id = .offered w.actor v ∧ rank w.start ≤ rank id
  count : w.receipts.length = if w.items.length = 0 then 1 else (w.items.length + 49) / 50

theorem verified (ok : w.checked s = true) : Exact s w := by
  simp only [Walk.checked,Bool.and_eq_true,decide_eq_true_eq] at ok
  obtain ⟨⟨actor,start,links,balances⟩,pages⟩ := ok
  have rows := complete (ordered_catalog _ _) pages
  obtain ⟨nodup,sorted,mem⟩ := exact_result pages
  refine ⟨actor,start,links,balances,pages,fun _ h => deterministic h pages,rows,nodup,sorted,mem,?_⟩
  rw [Walk.items,rows]
  simpa only [Walk.parts,List.length_map] using exact_count (ordered_catalog _ _) pages

theorem snapshot (log : List Event) (ok : w.checked (run {} log).1 = true) :
    Exact (run {} log).1 w ∧ Exact (Streaming.replay {} log) w := by
  have both := aligned_reads (Matched.aligned ⟨log,0,0⟩) w
  exact ⟨verified ok,verified (both.symm.trans ok)⟩

def bounded (walks : List Walk) :=
  0 < walks.length ∧ (walks.map (fun w => w.receipts.length)).sum ≤ limit ∧
    (walks.map (fun w => w.items.length)).sum ≤ limit

instance (walks : List Walk) : Decidable (bounded walks) := by unfold bounded; infer_instance

def executed (p : Zyme.Packet) (inputs : Lanes.Rows) (log : List Event) :=
  EventFrame.execute p ⟨[],inputs⟩ = .inr log ∧ (∀ e ∈ log, 2 ≤ e.op ∧ e.op ≤ 7) ∧
    failed ∉ (run {} log).2

instance (p : Zyme.Packet) (inputs : Lanes.Rows) (log : List Event) : Decidable (executed p inputs log) :=
  by unfold executed; infer_instance

theorem compiled {p : Zyme.Packet} {inputs : Lanes.Rows} {log : List Event} {walks : List Walk}
    (packet : Zyme.check p = some ()) (accepted : executed p inputs log)
    (capacity : bounded walks) (live : walks.all (Walk.checked (run {} log).1) = true) :
    EventFrame.Generated p inputs log ∧ failed ∉ (run {} log).2 ∧ bounded walks ∧
    ∀ w ∈ walks, Exact (run {} log).1 w ∧ Exact (Streaming.replay {} log) w := by
  have issued := EventFrame.ready (b := ⟨[],inputs⟩) packet (by simp [EventFrame.Blocks.full]) accepted.1
  exact ⟨issued,accepted.2.2,capacity,fun r h => snapshot _ (List.all_eq_true.mp live r h)⟩

end Holdings
