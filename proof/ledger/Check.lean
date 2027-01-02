import Frame
import Projection
import Commit
import Compact
import Index
import Streaming
import Matched
import Held
import ProgramScope
import Supply
import Delivery
import Quotes
import Claims
import Market
import Session
import Preference
import Budget
import Transfer
import Intake
import ReuseRead
import Incremental
import Pages
import Sparse
import Lean.Data.Json
import Lean.Elab.Command
import Lean.Util.CollectAxioms

open Lean Book

run_cmd do
  for name in [``read_balance, ``read_claim, ``balance_after, ``claim_after, ``accepted,
      ``deposit, ``grant, ``withdraw, ``offer, ``cancel_iff, ``cancel, ``pay, ``offer_cancel,
      ``free_first, ``fee_ceiling, ``failure_continue, ``trace_account, ``trace_claim,
      ``totals_local, ``run_append, ``conservation, ``trace_conservation, ``claim_width,
      ``account_safe, ``reserve_safe, ``no_replay, ``audit, ``certify, ``projection_empty, ``reject_batch, ``invalid_batch,
      ``committed, ``revision_once, ``committed_assets, ``snapshot_read,
      ``compact_empty, ``retirement_sound, ``unpack_pack, ``mark_prefix, ``mark_gap,
      ``Book.Index.lossless, ``Book.Index.sealed_word, ``Book.Index.replace, ``Book.Index.append,
      ``Book.Index.first, ``Book.Index.checked_append, ``Book.Index.unique, ``Book.Index.lookup,
      ``Book.Index.predecessor, ``Book.Index.recent, ``Book.Index.previous,
      ``Book.Index.update, ``Book.Index.grow, ``Book.Index.expanded, ``Book.Index.fallback,
      ``Book.Sparse.ordered, ``Book.Sparse.strict, ``Book.Sparse.shifted,
      ``Book.Sparse.replace, ``Book.Sparse.insert, ``Book.Sparse.read_write,
      ``Book.Sparse.fits_seven, ``Book.Sparse.unpack_read, ``Book.Sparse.packed,
      ``Book.Sparse.fits_decoded, ``Book.Sparse.widen, ``Book.Sparse.widen_small,
      ``Book.Sparse.bounds, ``Book.Sparse.split_key, ``Book.Sparse.set_read,
      ``Book.Sparse.single_bucket, ``Book.Sparse.layout, ``Book.Sparse.distinct,
      ``Book.Sparse.coherent, ``Book.Sparse.trace, ``Book.Sparse.spill,
      ``Streaming.replay_aligned, ``Streaming.lookup, ``Streaming.stream,
      ``Streaming.snapshot, ``Streaming.receipts, ``Streaming.committed_view,
      ``Streaming.projection, ``Streaming.projection_aligned, ``Streaming.publish,
      ``Matched.aligned, ``Matched.decision, ``Matched.equivalent, ``Matched.atomic, ``Matched.once,
      ``Matched.lossless, ``Matched.hit_miss, ``Matched.snapshot,
      ``Matched.page_fits, ``Matched.rss_floor,
      ``Held.rank_bound, ``Held.distinct, ``Held.packed, ``Held.before, ``Held.offered,
      ``Held.indexed, ``Held.same_page, ``Held.resume, ``Held.terminal,
      ``CommitView.same, ``CommitView.denied, ``CommitView.atomic_reject,
      ``CommitView.exact_commit, ``CommitView.stale,
      ``CommitView.pushed, ``CommitView.restored, ``CommitView.replay_exact,
      ``CommitView.expanded_size, ``CommitView.streamed,
      ``CommitView.checked_prefix, ``CommitView.checked_view,
      ``CommitView.field_bound, ``CommitView.checked_fold,
      ``CommitView.word_bound, ``CommitView.word_exact, ``CommitView.words_exact,
      ``CommitView.checked_writes, ``CommitView.checked_commit,
      ``CommitView.cycle_members, ``CommitView.cycle_permit, ``CommitView.unbound,
      ``CommitView.program_view, ``CommitView.program_exact, ``CommitView.program_reject,
      ``CommitView.program_stale, ``CommitView.attempts_extend, ``CommitView.program_after_writes,
      ``CommitView.interval_exact, ``CommitView.bits_exact, ``CommitView.bits_add,
      ``CommitView.write_fits, ``CommitView.write_fold, ``CommitView.read_fold,
      ``CommitView.initial_fits, ``CommitView.scope_exact, ``CommitView.scope_refusal,
      ``CommitView.guarded_program,
      ``Supply.retains, ``Supply.contains, ``Supply.fixed, ``Supply.bounded, ``Supply.least,
      ``Supply.unique, ``Supply.redundant, ``Supply.limits,
      ``Supply.outputs, ``Supply.only_outputs, ``Supply.filter_ready, ``Supply.selected, ``Supply.savings,
      ``Supply.prior_singleton, ``Supply.coverage_without_evidence,
      ``Delivery.reference, ``Delivery.earlier, ``Delivery.reset, ``Delivery.withheld, ``Delivery.indirect,
      ``Delivery.aligned, ``Delivery.distinct, ``Delivery.gains, ``Delivery.overhead,
      ``Delivery.literals, ``Delivery.advances, ``Delivery.ordered, ``Delivery.bounded,
      ``Delivery.empty_page, ``Delivery.no_cross_page, ``Delivery.two_passes,
      ``Delivery.Inputs.exact_input, ``Delivery.Inputs.no_inherited_grant,
      ``Delivery.Inputs.included, ``Delivery.Inputs.once, ``Delivery.Inputs.minimum_reads,
      ``Delivery.Inputs.decision, ``Delivery.Inputs.run_equivalent,
      ``Quotes.hit, ``Quotes.failed, ``Quotes.keep, ``Quotes.ordered, ``Quotes.fresh, ``Quotes.slots, ``Quotes.two_windows,
      ``Quotes.blocked, ``Quotes.rebound, ``Quotes.bounded, ``Quotes.stale, ``Quotes.expanded,
      ``Claims.admitted, ``Claims.covered, ``Claims.balances, ``Claims.conservation, ``Claims.fresh,
      ``Claims.distinct, ``Claims.rejected, ``Claims.short, ``Claims.denied, ``Claims.committed,
      ``Claims.stale, ``Claims.ordered, ``Claims.withheld,
      ``Claims.executable, ``Claims.prepared, ``Claims.no_grant,
      ``Claims.expanded, ``Claims.same_program, ``Claims.same_order, ``Claims.changed, ``Claims.selected_balance,
      ``Claims.direct_eq, ``Claims.direct_approved,
      ``Market.lower, ``Market.tight, ``Market.optimal, ``Market.reserve_optimal,
      ``ClaimSession.terminal, ``ClaimSession.no_approval, ``ClaimSession.stale,
      ``ClaimSession.verified, ``ClaimSession.equivalent, ``ClaimSession.once,
      ``ClaimPreference.chosen_session, ``ClaimPreference.chosen_fresh,
      ``ClaimPreference.fallback, ``ClaimPreference.rejects_slow_reference,
      ``ClaimPreference.no_faults, ``ClaimPreference.all_clear,
      ``ClaimPreference.table_replay, ``ClaimPreference.table_capability,
      ``Transfer.exact_terms, ``Transfer.matched, ``Transfer.unresolved, ``Transfer.incomplete, ``Transfer.aligned,
      ``Intake.exact_bytes, ``Intake.reorder, ``Intake.conflict, ``Intake.no_overwrite,
      ``Intake.replay, ``Intake.stop_iff, ``Intake.unknown,
      ``Reuse.choices, ``Reuse.trans, ``Reuse.lift, ``Reuse.optimal, ``Reuse.budget,
      ``Reuse.threshold, ``Reuse.tie, ``Reuse.word_bounds, ``Reuse.bounded,
      ``Reuse.member, ``Reuse.original, ``Reuse.discard, ``Reuse.retain, ``Reuse.replace,
      ``Reuse.chosen, ``Reuse.empty_fit, ``Reuse.upper, ``Reuse.lower, ``Reuse.equivalent,
      ``Reuse.packed, ``Reuse.layout,
      ``Reuse.Read.missing, ``Reuse.Read.filtered, ``Reuse.Read.found,
      ``Reuse.Read.projected, ``Reuse.Read.selection,
      ``Budget.stop_safe, ``Budget.invariant, ``Budget.maximal,
      ``Budget.fragment_prefix, ``Budget.delivery_iff, ``Budget.fragment_charge,
      ``total_increment, ``held_increment, ``cached_audit, ``incremental_sound, ``incremental_empty,
      ``Book.Storage.required_fit, ``Book.Storage.minimal, ``Book.Storage.unchanged,
      ``Book.Storage.roundtrip, ``Book.Storage.read_promote, ``Book.Storage.from_empty] do
    for ax in ← Lean.collectAxioms name do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains ax do throwError "{name} {ax}"

def parseEvent (row : Json) : Option Event := do
  let [op, who, arg, n] ← (fromJson? (α := List Nat) row).toOption | none
  return ⟨op,who,arg,n⟩

def answer (j : Json) : Option Json := do
  let #[op,body] ← j.getArr?.toOption | none
  guard (op.getNat?.toOption = some 38)
  let rows ← body.getArr?.toOption
  let events := (← rows.mapM parseEvent).toList
  guard (admissible events)
  return toJson [op, toJson (run {} events).2]

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  repeat
    let line ← stdin.getLine
    if line.isEmpty then break
    let some result := (Json.parse line).toOption.bind answer | throw (IO.userError "38")
    stdout.putStrLn result.compress
    stdout.flush
