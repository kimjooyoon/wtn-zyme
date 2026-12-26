import Book

namespace Book

inductive Kind where
  | free | earned
  deriving DecidableEq

def Coins.part (p : Coins) : Kind → Nat
  | .free => p.free
  | .earned => p.earned

theorem part_plus (p q : Coins) (k : Kind) : (plus p q).part k = p.part k + q.part k := by
  cases k <;> rfl

theorem part_take {p : Coins} {n : Nat} (h : n ≤ p.total) (k : Kind) :
    (minus p (take p n)).part k + (take p n).part k = p.part k := by
  rw [← part_plus, refund h]

def sum (f : Nat → Nat) := ((List.range limit).map f).sum

theorem sum_edit {i : Nat} (hi : i < limit) (f g : Nat → Nat)
    (same : ∀ j, i ≠ j → f j = g j) : sum g + f i = sum f + g i := by
  suffices ∀ l : List Nat, l.Nodup → i ∈ l →
      (l.map g).sum + f i = (l.map f).sum + g i from
    this _ List.nodup_range (List.mem_range.mpr hi)
  intro l
  induction l with
  | nil => simp
  | cons a l ih =>
    intro nd mem
    obtain ⟨hn, hd⟩ := List.nodup_cons.mp nd
    simp only [List.map_cons, List.sum_cons]
    rcases List.mem_cons.mp mem with h | h
    · subst a
      have eq : l.map f = l.map g :=
        List.map_congr_left fun j hj => same j (by rintro rfl; contradiction)
      rw [eq]
      omega
    · have eq := same a (by rintro rfl; contradiction)
      have tail := ih hd h
      omega

theorem sum_bound (f : Nat → Nat) {i : Nat} (hi : i < limit) : f i ≤ sum f := by
  suffices ∀ l : List Nat, i ∈ l → f i ≤ (l.map f).sum from this _ (List.mem_range.mpr hi)
  intro l
  induction l with
  | nil => simp
  | cons a l ih =>
    simp only [List.map_cons, List.sum_cons, List.mem_cons]
    rintro (rfl | h)
    · omega
    · have := ih h; omega

def liquid (s : State) (k : Kind) := sum fun i => (s.balance i).part k
def escrow (s : State) (k : Kind) := sum fun i => (s.claim i).reward.part k
def assets (s : State) (k : Kind) :=
  liquid s k + escrow s k + s.fees.part k + if k = .earned then s.withdrawn else 0

theorem sum_zero : sum (fun _ => 0) = 0 := by
  simp [sum, List.map_const']

theorem assets_empty (k : Kind) : assets {} k = 0 := by
  have hb : (fun i => (({} : State).balance i).part k) = (fun _ => 0) := by
    funext i; cases k <;> rfl
  have hc : (fun i => (({} : State).claim i).reward.part k) = (fun _ => 0) := by
    funext i; cases k <;> rfl
  rw [assets, liquid, escrow, hb, hc, sum_zero]
  cases k <;> rfl

theorem assets_put (s : State) (k : Kind) {i : Nat} (hi : i < limit) (p : Coins) :
    assets (s.put i p) k + (s.balance i).part k = assets s k + p.part k := by
  have h := sum_edit hi (fun j => (s.balance j).part k)
    (fun j => ((s.put i p).balance j).part k) (by intros; simp_all)
  change liquid (s.put i p) k + _ = liquid s k + _ at h
  rw [balance_put, ite_eq_left rfl] at h
  unfold assets
  have he : escrow (s.put i p) k = escrow s k := rfl
  have hf : (s.put i p).fees = s.fees := rfl
  have hw : (s.put i p).withdrawn = s.withdrawn := rfl
  rw [he, hf, hw]
  omega

theorem assets_save (s : State) (k : Kind) {i : Nat} (hi : i < limit) (c : Claim) :
    assets (s.save i c) k + (s.claim i).reward.part k = assets s k + c.reward.part k := by
  have h := sum_edit hi (fun j => (s.claim j).reward.part k)
    (fun j => ((s.save i c).claim j).reward.part k) (by intros; simp_all)
  change escrow (s.save i c) k + _ = escrow s k + _ at h
  rw [claim_save, ite_eq_left rfl] at h
  unfold assets
  have hl : liquid (s.save i c) k = liquid s k := rfl
  have hf : (s.save i c).fees = s.fees := rfl
  have hw : (s.save i c).withdrawn = s.withdrawn := rfl
  rw [hl, hf, hw]
  omega

theorem assets_cashout (s : State) (k : Kind) (n : Nat) :
    assets (s.cashout n) k = assets s k + if k = .earned then n else 0 := by
  unfold assets
  change liquid s k + escrow s k + s.fees.part k + (if k = .earned then s.withdrawn + n else 0) = _
  split <;> omega

theorem assets_charge (s : State) (k : Kind) (p : Coins) :
    assets (s.charge p) k = assets s k + p.part k := by
  unfold assets
  change liquid s k + escrow s k + (plus s.fees p).part k +
    (if k = .earned then s.withdrawn else 0) = _
  rw [part_plus]
  omega

def influx (e : Event) (k : Kind) :=
  if e.op = 2 ∧ k = .earned ∨ e.op = 3 ∧ k = .free then e.n else 0

def received (k : Kind) (e : Event) (r : Row) := if r = failed then 0 else influx e k

theorem conservation (s : State) (e : Event) (k : Kind) :
    assets (after s e) k = assets s k + received k e (step s e).2 := by
  unfold received
  split
  · rw [failure_atomic ‹_›, Nat.add_zero]
  rename_i ok
  have h : allowed s e = true := by simpa [failed_iff] using ok
  rw [(accepted h).1]
  have hw : e.who < limit := by simp [allowed] at h; exact h.1.1
  have ha : e.arg < limit := by simp [allowed] at h; exact h.1.2.1
  simp only [commit]
  split
  · rename_i hop
    have hp := assets_put s k hw (plus (s.balance e.who) ⟨0, e.n⟩)
    rw [part_plus] at hp
    cases k <;> simp [influx, hop, Coins.part] at hp ⊢ <;> omega
  · rename_i hop
    have hp := assets_put s k hw (plus (s.balance e.who) ⟨e.n, 0⟩)
    rw [part_plus] at hp
    cases k <;> simp [influx, hop, Coins.part] at hp ⊢ <;> omega
  · rename_i hop
    simp [allowed, hop] at h
    have hp := assets_put s k hw (minus (s.balance e.who) ⟨0, e.n⟩)
    rw [assets_cashout]
    cases k <;> simp [influx, hop, Coins.part, minus] at hp ⊢ <;> omega
  · rename_i hop
    simp [allowed, hop] at h
    let d := take (s.balance e.who) e.n
    let p := minus (s.balance e.who) d
    have hp := assets_put s k hw p
    have hs := assets_save (s.put e.who p) k ha (.offered e.who d)
    have hd : p.part k + d.part k = (s.balance e.who).part k := part_take h.2.2.2 k
    have zero : ({} : Coins).part k = 0 := by cases k <;> rfl
    simp only [claim_put, h.2.2.1, Claim.reward, zero] at hs
    simp only [p,d] at hs hp hd
    simp [influx, hop]
    omega
  · rename_i hop
    let p := plus (s.balance e.who) (s.claim e.arg).reward
    have hp := assets_put s k hw p
    have hs := assets_save (s.put e.who p) k ha (.cancelled e.who)
    have zero : ({} : Coins).part k = 0 := by cases k <;> rfl
    rw [claim_put, show (Claim.cancelled e.who).reward = {} from rfl, zero] at hs
    simp only [p] at hs
    simp only [p, part_plus] at hp
    simp [influx, hop]
    omega
  · rename_i hop
    simp [allowed, hop] at h
    let d := take (s.balance e.who) e.n
    let f := take d (fee e.n)
    let p := minus (s.balance e.who) d
    have hp := assets_put s k hw p
    have hq := assets_put (s.put e.who p) k ha (plus (s.balance e.arg) (minus d f))
    have hd : p.part k + d.part k = (s.balance e.who).part k := part_take h.2.2.2 k
    have hf : (minus d f).part k + f.part k = d.part k := part_take
      (show fee e.n ≤ d.total by rw [show d.total = e.n from take_total _ _]; exact (fee_ceiling _).2.2.1) k
    simp only [balance_put, ite_eq_right h.2.2.1, part_plus] at hq
    simp only [p,f,d] at hp hq hd hf
    rw [assets_charge]
    simp [influx, hop]
    omega
  · simp_all [influx]

end Book
