import Preserve

namespace Adaptive.Feedback

open Book

theorem step_width : Fixed step 11 := by
  intro d e
  unfold step
  split <;> rfl

theorem audit_width : Fixed audited 8 := by intro s e; rfl

variable {q : Zyme.Packet} {p : Config} {D S : Type} {handler : Handler S} {d : D}
variable {seed : Row} {s : S} {xs : List Scan.Input} {r : Report S}

theorem same {base : Engine D} {other : Report S}
    (a : Matches q p base handler d seed s xs r)
    (b : Matches q p base handler d seed s xs other) : r = other := a.1.symm.trans b.1

theorem receipts (valid : Zyme.check q = some ()) (config : p.valid q seed)
    (view : p.reply = 11) (sample : execute q p step handler {} seed s xs = r) :
    Matches q p step handler {} seed s xs r ∧ execute q p compact handler {} seed s xs = r := by
  have fixed : Fixed step p.reply := view.symm ▸ step_width
  have eq : Simulates Eq (fun _ => True) step step := by
    intro a b e h _
    rw [h]
    exact ⟨rfl,rfl⟩
  have source := compiled valid config eq (fun _ _ => trivial) fixed handler (d:={}) rfl s xs
  rw [sample] at source
  exact ⟨source,same (compiled valid config compact_sim (fun _ _ => trivial) fixed handler
    ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ s xs) source⟩

theorem mixed (valid : Zyme.check q = some ()) (config : p.valid q seed)
    (view : p.reply = 8)
    (sample : execute q p (cacheEngine false) handler {} seed s xs = r) :
    Matches q p audited handler {} seed s xs r ∧
      ∀ b, execute q p (cacheEngine b) handler {} seed s xs = r := by
  have fixed : Fixed audited p.reply := view.symm ▸ audit_width
  have all (b : Bool) := compiled valid config (cache_sim b) (fun _ _ => trivial)
    fixed handler empty_cache s xs
  have source := all false
  rw [sample] at source
  exact ⟨source,fun b => same (all b) source⟩

theorem credits (valid : Zyme.check q = some ()) (config : p.valid q seed)
    (view : p.reply = 8) (hm : p.mask = 4 ∨ p.mask = 8 ∨ p.mask = 12)
    (sample : execute q p Direct.creditCell handler 0 seed s xs = r) :
    Matches q p audited handler {} seed s xs r ∧
      (∀ b, execute q p (cacheEngine b) handler {} seed s xs = r) ∧
      execute q p Direct.creditCell handler 0 seed s xs = r := by
  have sim : Simulates Reduced credit audited Direct.creditCell := by
    rw [show Direct.creditCell = Adaptive.projected from funext fun _ => funext (Direct.credit_cell _)]
    exact credit_sim
  have fixed : Fixed audited p.reply := view.symm ▸ audit_width
  have start : Reduced {} 0 := ⟨⟨rfl,rfl,rfl⟩,by rw [total,assets_empty,assets_empty]⟩
  have source := compiled valid config sim (Scan.credit_scope hm) fixed handler start s xs
  rw [sample] at source
  exact ⟨source,fun b => same (compiled valid config (cache_sim b)
    (fun _ _ => trivial) fixed handler empty_cache s xs) source,sample⟩

theorem hidden {engine : Engine D} (h : 2 ≤ p.view) (c : Control Row)
    (emitted : Nat) (buf : Row) (stack : List Entry) :
    let t := loop q p engine handler d c emitted s buf stack xs
    t.effect = s ∧ t.trace.attempts = stack.reverse := by
  induction xs generalizing d c emitted buf with
  | nil => exact ⟨rfl,rfl⟩
  | cons x xs ih =>
    rw [loop]
    split
    · exact ⟨rfl,rfl⟩
    · dsimp only
      split
      · exact ⟨rfl,rfl⟩
      · exact ih _ _ _
      · simp only [signal,save,ite_eq_right (Nat.not_lt.mpr h)]
        exact ih _ _ _

def meter (ceiling : Nat) : Handler Nat := fun count a =>
  let next := count + a.index + 1 + a.event.op + (a.receipt.head?.getD 0) +
    a.receipt[2]?.getD 0 % 17
  (next,if next > ceiling then some (92,count) else none)

theorem stale :
    let row := [1,2,3,4]
    let old := fill blank row [7] [1,0,9]
    let short := fill old row [8] []
    read short 7 = 9 ∧ ports [8] [] row 7 = 0 := by decide +kernel

theorem rejection :
    let a : Entry := ⟨2,⟨4,3,0,20⟩,failed⟩
    signal 0 (meter 10) 6 a = (13,some (92,6)) ∧
    signal 2 (meter 10) 6 a = (6,none) := by decide +kernel

end Adaptive.Feedback

open Adaptive

run_cmd Direct.inspectProofs [``Feedback.initial,``Feedback.segment,``Feedback.layout,
  ``Feedback.restore,``Feedback.extend,``Feedback.refreshed,``Feedback.result_size,
  ``Feedback.updated,``Feedback.padded,``Feedback.ports_eq,``Feedback.grows,
  ``Feedback.slot_bound,``Feedback.local_eval,``Feedback.slice,``Feedback.apply_eq,
  ``Feedback.loaded,``Feedback.rollback,``Feedback.skipped,``Feedback.published,
  ``Feedback.buffer_size,``Feedback.preservation,``Feedback.compiled,``Feedback.step_width,
  ``Feedback.audit_width,``Feedback.same,``Feedback.receipts,``Feedback.mixed,``Feedback.credits,
  ``Feedback.hidden,``Feedback.stale,``Feedback.rejection]
