import Retire

namespace Lanes

abbrev Stream := Zyme.Inputs → Zyme.Result

def dag (ns : List Zyme.Node) : Stream := fun ρ => Zyme.evalDag ρ ns
def job (p : Zyme.Packet) : Stream := fun ρ => do
  Zyme.evalDag ρ (← Zyme.parseJob p.job)

def batch (ns : List Zyme.Node) (i : Nat) (groups : List (Env 8)) (tail : List Zyme.Inputs) :=
  schedule (dag ns) (evaluate ns) i groups tail

theorem batch_eq (ns : List Zyme.Node) (i : Nat) (groups : List (Env 8)) (tail : List Zyme.Inputs) :
    batch ns i groups tail = retire (dag ns) i (inputs groups tail) :=
  schedule_eq (fun _ _ => (succeeds (by decide : 0 < 8)).mp) _ _ _

theorem replay_error {ns : List Zyme.Node} {ρ : Env 8} (bad : evaluate ns ρ = none)
    (i : Nat) (groups : List (Env 8)) (tail : List Zyme.Inputs) :
    ∃ ys j, batch ns i (ρ::groups) tail = ⟨ys,some j⟩ ∧ i ≤ j ∧ j < i+64 := by
  rw [batch_eq,show inputs (ρ::groups) tail = rows ρ ++ inputs groups tail by simp [inputs]]
  exact early (p := ρ) (f := dag ns) ((fails (ρ := ρ) (ns := ns) (by decide : 0 < 8)).mp bad) _

theorem first_row {ns : List Zyme.Node} {groups : List (Env 8)} {tail : List Zyme.Inputs}
    {i j : Nat} {ys : List Values} :
    batch ns i groups tail = ⟨ys,some j⟩ ↔
    ∃ pre x post, inputs groups tail = pre ++ x::post ∧ pre.mapM (dag ns) = some ys ∧
      Zyme.evalDag x ns = none ∧ j = i+pre.length := by
  rw [batch_eq,retire_fault]
  rfl

def roots : List Zyme.Node → Nat
  | [] => 0
  | .root .. :: ns => 1 + roots ns
  | _ :: ns => roots ns

theorem height {ns : List Zyme.Node} {ρ : Zyme.Inputs} {s t : Zyme.State UInt64}
    (ok : ns.foldlM (Zyme.node (Zyme.strict ρ)) s = some t) :
    t.outputs.length = s.outputs.length + roots ns := by
  induction ns generalizing s with
  | nil => cases ok; rfl
  | cons n ns ih =>
    rw [List.foldlM_cons] at ok
    obtain ⟨u,first,more⟩ := Option.bind_eq_some_iff.mp ok
    rw [ih more]
    cases n with
    | lit | slot => cases first; rfl
    | bin =>
      simp only [Zyme.node,Option.bind_eq_bind,Option.bind_eq_some_iff] at first
      obtain ⟨_,_,_,_,operation⟩ := first
      unfold Zyme.binary at operation
      split at operation
      · obtain ⟨_,_,eq⟩ := Option.bind_eq_some_iff.mp operation
        cases eq
        rfl
      · contradiction
    | root =>
      obtain ⟨_,_,out⟩ := Option.bind_eq_some_iff.mp first
      unfold Zyme.output at out
      split at out
      · cases out
        simp [roots,Nat.add_assoc]
      · contradiction

def words (values : Values) := values.map Prod.snd

theorem width (ns : List Zyme.Node) (ρ : Zyme.Inputs) (ys : Values) (ok : dag ns ρ = some ys) :
    (words ys).length = roots ns := by
  obtain ⟨s,pass,rfl⟩ := Option.map_eq_some_iff.mp ok
  simp [words,height pass]

theorem preserved {ns : List Zyme.Node} {groups : List (Env 8)} {tail : List Zyme.Inputs}
    {i j : Nat} {ys : List Values} (fail : batch ns i groups tail = ⟨ys,some j⟩)
    (old : List UInt64) :
    (ys.flatMap words).length = (j-i)*roots ns ∧
    (writeBack words (batch ns i groups tail) old).drop ((j-i)*roots ns) =
      old.drop ((j-i)*roots ns) := by
  rw [batch_eq] at fail ⊢
  exact untouched (width ns) fail old

theorem results {ns : List Zyme.Node} {groups : List (Env 8)} {tail : List Zyme.Inputs}
    {i : Nat} {ys : List Values} :
    batch ns i groups tail = ⟨ys,none⟩ ↔ (inputs groups tail).mapM (dag ns) = some ys := by
  rw [batch_eq,retire_ok]

theorem implemented {p : Zyme.Packet} {ns : List Zyme.Node}
    (cert : Zyme.check p = some ()) (plan : Zyme.parsePlan p.code p.roots = some ns) :
    job p = dag ns ∧ Zyme.invoke p = dag ns := by
  have ok := Zyme.check_sound p cert
  have meaning : Zyme.meaning p = dag ns := by
    funext ρ
    simp [Zyme.meaning,plan,dag]
  refine ⟨?_,(Zyme.implementation ok).trans meaning⟩
  obtain ⟨j,_,_,hj,_,hp,_,_,_,_,_,_,eq⟩ := ok
  rw [plan] at hp
  cases hp
  funext ρ
  simp only [job,hj,dag]
  exact (eq ρ).2

theorem compiled {p : Zyme.Packet} {ns : List Zyme.Node}
    (cert : Zyme.check p = some ()) (plan : Zyme.parsePlan p.code p.roots = some ns)
    (i : Nat) (groups : List (Env 8)) (tail : List Zyme.Inputs) :
    batch ns i groups tail = retire (job p) i (inputs groups tail) ∧
    batch ns i groups tail = retire (Zyme.invoke p) i (inputs groups tail) := by
  obtain ⟨left,right⟩ := implemented cert plan
  rw [left,right,batch_eq]
  exact ⟨rfl,rfl⟩

def offset (bias : UInt64) (x : UInt64) := Zyme.compute .add x bias

def addConstant (bias : UInt64) (parts : List (Vec 1)) (tail : List UInt64) :=
  schedule (offset bias) (fun xs => checked true xs (fun _ => bias)) 0 parts tail

theorem bias_eq (b : UInt64) (parts : List (Vec 1)) (tail : List UInt64) :
    addConstant b parts tail = retire (offset b) 0 (inputs parts tail) :=
  schedule_eq (f := offset b) (wide := fun x : Vec 1 => checked true x (fun _ => b))
    (fun x y => (checked_iff (add := true) (x := x) (y := fun _ => b) (z := y)).mp) 0 parts tail

theorem bias_preserved {b : UInt64} {parts : List (Vec 1)} {tail : List UInt64}
    {ys : List UInt64} {j : Nat} (fail : addConstant b parts tail = ⟨ys,some j⟩)
    (old : List UInt64) :
    ys.length = j ∧ (writeBack (fun v => [v]) (addConstant b parts tail) old).drop j = old.drop j := by
  rw [bias_eq] at fail ⊢
  simpa using untouched (pack := fun v => [v]) (w := 1) (fun _ _ _ => rfl) fail old

theorem bias_form {e : Layout.Expr} {b : UInt64} (form : Layout.form e = (1,b.toNat)) (x : UInt64) :
    (offset b x).map UInt64.toNat = Layout.eval x.toNat e := by
  rw [Layout.affine,form]
  simp only [offset,Zyme.compute,Zyme.checked,Layout.checked,Nat.mul_one]
  split <;> rfl

end Lanes
