import LaneBatch

namespace Lanes

abbrev Strip := Fin 128 → UInt64

def address (i : Ix 8) (port : Fin 2) : Fin 128 :=
  ⟨4*(i.val/2) + 2*(i.val%2) + port.val,by omega⟩

def split (xs : Strip) (port : Fin 2) : Vec 8 := fun i => xs (address i port)

def merge (a b : Vec 8) : Strip := fun k =>
  let row : Ix 8 := ⟨k.val/2,by omega⟩
  if k.val % 2 = 0 then a row else b row

theorem address_eq (i : Ix 8) (port : Fin 2) :
    (address i port).val = 2*i.val + port.val := by
  simp only [address]
  omega

theorem unshuffled (a b : Vec 8) :
    split (merge a b) 0 = a ∧ split (merge a b) 1 = b := by
  constructor
  · funext i
    have row : (⟨(address i 0).val/2,by omega⟩ : Ix 8) = i := by
      apply Fin.ext
      simp only [address_eq]
      omega
    unfold split merge
    dsimp only
    rw [row,ite_eq_left (by rw [address_eq]; omega)]
  · funext i
    have row : (⟨(address i 1).val/2,by omega⟩ : Ix 8) = i := by
      apply Fin.ext
      simp only [address_eq]
      omega
    unfold split merge
    dsimp only
    rw [row,ite_eq_right (by rw [address_eq]; omega)]

theorem shuffled (xs : Strip) : merge (split xs 0) (split xs 1) = xs := by
  funext k
  unfold merge split
  dsimp only
  split <;> congr 1 <;> apply Fin.ext <;> simp only [address_eq] <;> omega

theorem order :
    (List.finRange 64).flatMap (fun i => [address i 0,address i 1]) = List.finRange 128 := by
  decide +kernel

theorem packed (a b : Vec 8) :
    (List.finRange 128).map (merge a b) = (rows (fun i => [a i,b i])).flatten := by
  rw [← order,List.map_flatMap]
  have same := unshuffled a b
  unfold rows
  generalize List.finRange 64 = ids
  change _ = (ids.map (fun i => [a i,b i])).flatten
  induction ids with
  | nil => rfl
  | cons k ks ih =>
    have hi := congrFun same.1 k
    have hj := congrFun same.2 k
    unfold split at hi hj
    rw [List.flatMap_cons,ih]
    simp only [List.map_cons,List.map_nil,hi,hj,List.flatten_cons]

def ports (xs : Strip) : Env 8 := fun i p =>
  if p = 0 then split xs 0 i else if p = 1 then split xs 1 i else 0

theorem ports_row (xs : Strip) (i : Ix 8) :
    ports xs i 0 = xs ⟨2*i.val,by omega⟩ ∧ ports xs i 1 = xs ⟨2*i.val+1,by omega⟩ := by
  have left : address i 0 = ⟨2*i.val,by omega⟩ := Fin.ext (address_eq i 0)
  have right : address i 1 = ⟨2*i.val+1,by omega⟩ := Fin.ext (address_eq i 1)
  simp [ports,split,left,right]

def assign (a _b : Fin 2) (xs : Strip) : Vec 8 × Vec 8 :=
  if a = 0 then (split xs 0,split xs 1) else (split xs 1,split xs 0)

theorem inputs_swapped (a b : Fin 2) (distinct : a ≠ b) (xs : Strip) :
    assign a b xs = (split xs a,split xs b) := by
  have order : (a = 0 ∧ b = 1) ∨ (a = 1 ∧ b = 0) := by omega
  rcases order with ⟨rfl,rfl⟩|⟨rfl,rfl⟩ <;> rfl

theorem two_outputs {ρ : Env 8} {ns : List Zyme.Node} {a b : Vec 8} {t u : Zyme.Ty}
    (pass : evaluate ns ρ = some (fun i => [(t,a i),(u,b i)])) :
    batch ns 0 [ρ] [] = ⟨rows (fun i => [(t,a i),(u,b i)]),none⟩ ∧
    (batch ns 0 [ρ] []).written.flatMap words = (List.finRange 128).map (merge a b) := by
  have ok : batch ns 0 [ρ] [] = ⟨rows (fun i => [(t,a i),(u,b i)]),none⟩ := by
    rw [results,show inputs [ρ] [] = rows ρ by simp [inputs]]
    exact pointwise ((succeeds (by decide : 0 < 8)).mp pass)
  refine ⟨ok,?_⟩
  rw [ok,packed]
  simp [rows,List.flatMap_def,Function.comp_def,words]

end Lanes
