import SerialTrace

namespace Handles.Serial

run_cmd Refine.inspectProofs [
  ``canonical,``roundtrip,``unique_packet,``no_trailing,
  ``no_uint64,``assigned,``exhausted,``same_serial,
  ``at_row,``checked_at,``transition,``reported,
  ``verified]

end Handles.Serial
