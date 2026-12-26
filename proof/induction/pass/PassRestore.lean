import PassLayout

namespace PassGraph

open Zyme Adaptive

variable {r : Layout} {q : Packet} {code roots : Rows}

theorem backward {ns : List Node} {s : State Value} {op : Op} {k arg : Nat}
    (simple : ∀ n ∈ ns, Direct.Simple n)
    (run : ns.foldlM (node (concrete (fun _ => 0))) {} = some s)
    (test : ns[k]? = some (.bin op arg arg)) : arg < k := by
  obtain ⟨hk,eq⟩ := List.getElem?_eq_some_iff.mp test
  have parts : ns.take k ++ .bin op arg arg :: ns.drop (k+1) = ns := by
    rw [← eq,← List.drop_eq_getElem_cons hk,List.take_append_drop]
  rw [← parts,List.foldlM_append] at run
  obtain ⟨before,done,tail⟩ := Option.bind_eq_some_iff.mp run
  have model := Direct.evaluation _ (fun n h => simple n (List.take_subset k ns h)) done
  rw [List.foldlM_cons] at tail
  obtain ⟨after,step,_⟩ := Option.bind_eq_some_iff.mp tail
  rw [node,model.1] at step
  obtain ⟨v,read,_⟩ := Option.bind_eq_some_iff.mp step
  obtain ⟨lt,_⟩ := List.getElem?_eq_some_iff.mp read
  simpa only [List.length_map,List.length_take,Nat.min_eq_left (Nat.le_of_lt hk)] using lt

theorem topo (valid : check q = some ()) (m : Matches q.code q.roots r) :
    r.arg < r.k := by
  obtain ⟨ns,_,s,hn,_,run⟩ := Direct.executable (fun _ => 0) valid
  obtain ⟨len,lookup⟩ := Direct.mapped hn
  have raw : ∃ op, (op = Op.ge ∨ op = Op.eq) ∧ ns[r.k]? = some (.bin op r.arg r.arg) := by
    rw [lookup,m.guardAt]
    rcases m.op with sign|sign
    · rw [sign]
      exact ⟨.ge,.inl rfl,rfl⟩
    · rw [sign]
      exact ⟨.eq,.inr rfl,rfl⟩
  obtain ⟨op,sign,test⟩ := raw
  have a : ns[r.a]? = some (.slot 0) := by rw [lookup,m.first]; rfl
  have b : ns[r.b]? = some (.slot 1) := by rw [lookup,m.second]; rfl
  have c : ns[r.c]? = some (.slot 2) := by rw [lookup,m.third]; rfl
  have d : ns[r.d]? = some (.slot 3) := by rw [lookup,m.fourth]; rfl
  exact backward (Direct.coverage (len.trans m.size) sign test a b c d) run test

theorem rebuilt (m : Matches code roots r) : words r = code := by
  obtain ⟨k,a,b,c,d⟩ := bounds m
  apply List.ext_getElem?
  intro i
  simp only [words,List.getElem?_set,List.length_set,List.length_replicate,List.getElem?_replicate,
    a,b,c,d,ite_true]
  split
  · subst i
    exact m.fourth.symm
  split
  · subst i
    exact m.third.symm
  split
  · subst i
    exact m.second.symm
  split
  · subst i
    exact m.first.symm
  split
  · rename_i small
    have eq : i = r.k := by
      have inside := cover m small
      simp only [slots,List.mem_cons,List.not_mem_nil,or_false] at inside
      omega
    exact eq.symm ▸ m.guardAt.symm
  · exact (List.getElem?_eq_none (by rw [m.size]; omega)).symm

theorem byte_exact (valid : check q = some ()) (m : Matches q.code q.roots r) :
    widen (narrow r) = r := by
  have all := bounds m
  have test := m.op
  have arg := topo valid m
  have fits {x : Nat} (h : x < 256) : (UInt8.ofNat x).toNat = x := UInt8.toNat_ofNat_of_lt' h
  simp only [narrow,widen,fits (x:=r.k) (by omega),fits (x:=r.a) (by omega),
    fits (x:=r.b) (by omega),fits (x:=r.c) (by omega),fits (x:=r.d) (by omega),
    fits (x:=r.test) (by omega),fits (x:=r.arg) (by omega)]

end PassGraph
