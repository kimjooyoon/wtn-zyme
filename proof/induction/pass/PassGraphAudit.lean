import PassDistinct

namespace PassGraph

run_cmd Adaptive.Direct.inspectProofs [
  ``matched,``selected,``bounds,``distinct,
  ``cover,``backward,``topo,``rebuilt,
  ``byte_exact,``reject_forward,``relabel,``compress,
  ``round_trip,``recovered,``injective,``join,
  ``transfer,``agrees,``certified,``strict,
  ``different_bytes,``same_output]

end PassGraph
