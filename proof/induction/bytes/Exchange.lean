import Envelope

namespace Octets

open Price

theorem admitted_payload {fmt : Bin} {bs : Bytes} (h : admissible fmt bs) :
    bs.length ≤ limit := by
  cases fmt with
  | short => exact Nat.le_trans (Nat.le_of_lt h.1) (by decide)
  | medium => exact Nat.le_trans (Nat.le_of_lt h.1) (by decide)
  | long => exact admitted.mp h

theorem exact_frame (k : Handler) (mode : Bool) {fmt : Bin} {bs : Bytes}
    (h : admissible fmt bs) :
    serve k mode (frame mode fmt bs) = some (stream k mode bs) := by
  rw [serve_frame k mode h,payload,ite_eq_right (Nat.not_lt.mpr (admitted_payload h))]

theorem success (k : Handler) {mode : Bool} {packet : Bytes} {ws : List Nat} :
    serve k mode packet = some (.ok ws) ↔
      ∃ fmt xs, Ready mode xs ∧ admissible fmt (pack mode xs) ∧
        packet = frame mode fmt (pack mode xs) ∧ batch k mode 0 xs = .ok ws := by
  constructor
  · intro h
    simp only [serve,Option.bind_eq_bind,Option.bind_eq_some_iff] at h
    obtain ⟨inner,peelEq,eq⟩ := h
    cases binEq : parseBin inner with
    | error => rw [binEq] at eq; cases eq
    | ok data =>
      obtain ⟨fmt,adm,rfl⟩ := parse_frame.mp ⟨inner,peelEq,binEq⟩
      have got : serve k mode (frame mode fmt data) = some (.ok ws) := by
        rw [serve,peelEq]
        exact eq
      rw [exact_frame k mode adm] at got
      obtain ⟨xs,ready,rfl,ok⟩ := (accepted k).mp (Option.some.inj got)
      exact ⟨fmt,xs,ready,adm,rfl,ok⟩
  · rintro ⟨fmt,xs,h,a,rfl,ok⟩
    rw [exact_frame k mode a,complete k h,ok]

theorem reply_lossless {mode : Bool} {packet : Bytes} {ws : List Nat}
    (h : serve (reference mode) mode packet = some (.ok ws)) :
    ∃ bin bs, peel mode (render mode (.ok ws)) = some bin ∧ parseBin bin = .ok bs ∧
      bs.length = ws.length * 8 ∧ readOutput ws.length bs = some (ws,[]) := by
  obtain ⟨fmt,xs,ready,_,_,out⟩ := (success _).mp h
  have ok := (complete _ ready).trans out
  obtain ⟨_,bound,lossless⟩ := delivered ok
  have fits := admitted.mpr bound
  exact ⟨_,output ws,routed fits,parse_exact fits.1,output_size _,lossless⟩

theorem malformed (k : Handler) (mode : Bool) {inner : Bytes} {pos : Nat}
    (fits : 3 + inner.length < maxFrame) (bad : parseBin inner = .error pos) :
    exchange k mode (wrap (route mode ++ inner)) = some (render mode (.error 13 pos)) := by
  rw [exchange,serve,peel_iff.mpr ⟨fits,rfl⟩]
  simp only [Option.bind_eq_bind,Option.bind_some,bad]
  rfl

theorem carried (k : Handler) {mode : Bool} {fmt : Bin} {xs : List Group} {r : Bytes}
    (ready : Ready mode xs) (last : decode mode r = none)
    (h : admissible fmt (pack mode xs ++ r)) :
    exchange k mode (frame mode fmt (pack mode xs ++ r)) =
      some (render mode (join (batch k mode 0 xs) (endReply xs.length r))) := by
  rw [exchange,exact_frame k mode h,stream_split k ⟨ready,rfl,last⟩]
  rfl

theorem atomic_cut (k : Handler) {mode : Bool} {fmt : Bin} {xs : List Group} {x : Group}
    {n : Nat} {ws : List Nat} (ready : Ready mode xs) (ok : batch k mode 0 xs = .ok ws)
    (hx : valid mode x) (lo : 0 < n) (hi : n < (encode mode x).length)
    (h : admissible fmt (pack mode xs ++ (encode mode x).take n)) :
    exchange k mode (frame mode fmt (pack mode xs ++ (encode mode x).take n)) =
      some (render mode (.error 9 xs.length)) := by
  rw [exchange,exact_frame k mode h,truncated k ready hx lo hi,ok]
  rfl

theorem first_fault (k : Handler) {mode : Bool} {fmt : Bin} {xs : List Group}
    {code pos : Nat} (ready : Ready mode xs) (bad : batch k mode 0 xs = .error code pos)
    (tail : Bytes) (h : admissible fmt (pack mode xs ++ tail)) :
    exchange k mode (frame mode fmt (pack mode xs ++ tail)) =
      some (render mode (.error code pos)) := by
  have bound : xs.length ≤ (pack mode xs ++ tail).length := by
    have := pack_size mode xs
    rw [List.length_append]
    omega
  rw [exchange,exact_frame k mode h,stream,resume k mode _ _ _ ready bound,bad]
  rfl

def program (p : Zyme.Packet) (q : Snapshot.Sample) := group (source p) (sourceCharge q)
def specialized (a t : Table) := group (compiled a) (quote t)

theorem equivalent {b : Source} {p : Zyme.Packet} {q : Snapshot.Sample} {a t : Table}
    (hp : Linked b p a) (hs : Projected q t) (mode : Bool) :
    exchange (specialized a t mode) mode = exchange (program p q mode) mode ∧
    exchange (specialized a t mode) mode = exchange (reference mode) mode := by
  unfold specialized program reference
  rw [group_same (compiled_step hp) (compiled_charge hs),
    group_same (source_step hp) (source_charge hs)]
  exact ⟨rfl,rfl⟩

theorem compiled_frame {b : Source} {p : Zyme.Packet} {q : Snapshot.Sample} {a t : Table}
    (hp : Linked b p a) (hs : Projected q t) {fmt : Bin} {mode : Bool} {xs : List Group}
    (ready : Ready mode xs) (adm : admissible fmt (pack mode xs)) :
    exchange (specialized a t mode) mode (frame mode fmt (pack mode xs)) =
      some (render mode (dispatch (source p) (sourceCharge q) mode xs)) := by
  rw [(equivalent hp hs mode).1,exchange,exact_frame _ mode adm,complete _ ready]
  rfl

end Octets
