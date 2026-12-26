import Wire

namespace Zyme

def meaning (p : Packet) (ρ : Inputs) : Result := do
  evalDag ρ (← parsePlan p.code p.roots)

def invoke (p : Packet) (ρ : Inputs) : Result := do
  evalStack ρ (← decode p.src)

theorem implementation {p : Packet} (h : Preserves p) : invoke p = meaning p := by
  obtain ⟨j,s,q,_,hs,hq,_,_,_,_,_,_,he⟩ := h
  funext ρ
  simp only [invoke,meaning,hs,hq]
  exact (he ρ).1.symm.trans (he ρ).2

def kernel (p : Packet) (next : σ → Result → σ × α) (args : σ → ι → Inputs)
    (s : σ) (i : ι) := next s (invoke p (args s i))

def stream (step : σ → ι → σ × α) (s : σ) : List ι → σ × List α
  | [] => (s, [])
  | i :: is =>
    let t := step s i
    let u := stream step t.1 is
    (u.1, t.2 :: u.2)

theorem replacement {p q : Packet} (hp : check p = some ()) (hq : check q = some ())
    (same : ∀ ρ, meaning p ρ = meaning q ρ)
    (next : σ → Result → σ × α) (args : σ → ι → Inputs) (s : σ) (xs : List ι) :
    stream (kernel p next args) s xs = stream (kernel q next args) s xs := by
  have equal : invoke p = invoke q := by
    rw [implementation (check_sound _ hp), implementation (check_sound _ hq)]
    exact funext same
  unfold kernel
  rw [equal]

theorem extension_set (xs : List Packet) (h : xs.all (fun q => (check q).isSome) = true) :
    ∀ q ∈ xs, Preserves q := by
  intro q hq
  apply check_sound
  have yes := List.all_eq_true.mp h q hq
  cases e : check q with
  | none => simp [e] at yes
  | some u => rfl

end Zyme
