import HandleChecks

namespace Handles

run_cmd Refine.inspectProofs [
  ``empty_valid,``positive,``newest,``remember_valid,
  ``step_valid,``run_valid,``saturated,``clip,
  ``raw_count,``serial,``before_serial,``shrink,
  ``aged,``placed,``room,``lane,
  ``find_hits,``lifetime,``projected_insert,``projected_fold,
  ``projected,``untouched,``no_future,``final_slot,
  ``serial_gap,``old_or_new,``subset_insert,``key_bound,
  ``unique_insert,``unique_step,``unique_run,``found_iff,
  ``put_mem,``order_mem,``lookup_effect,``ids_iff,
  ``guard_iff,``verify_append,``sample_correct]

end Handles
