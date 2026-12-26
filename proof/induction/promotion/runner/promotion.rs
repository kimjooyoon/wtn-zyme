impl Case {
    fn counterexample(&mut self, e: &mut Evidence, b: usize) {
        assert_eq!(self.states.last().unwrap().3[0].0, b);
        let p = &self.handles[b];
        let prepared = &self.schedules.last().unwrap().1;
        let good = p.kernel().unwrap().apply(&[17]).unwrap()[0];
        let bad = prepared.bind(p).apply(&[17]).unwrap()[0];
        assert_eq!((good, bad), (162, 75));
        self.witness = Some((good, bad));
        let id = self.id;
        let path = self.path();
        writeln!(
            e.text,
            "def crossed{id} := run {{}} {path}\ndef ticket{id} : Ticket := ⟨{b},k1⟩"
        )
        .unwrap();
        e.fact(
            format!("owner{id}"),
            format!("Holds crossed{id}.history ticket{id} := by unfold Holds; decide +kernel"),
        );
        e.fact(format!("wrong{id}"),format!("Reuse.bad (selectPlan program (wrongSlot crossed{id}) ticket{id}) [17] = some [{bad}] ∧ Reuse.bad (program k1) [17] = some [{good}] := by decide +kernel"));
        e.fact(format!("rejected{id}"),format!("¬ Sound (wrongSlot crossed{id}) ∧ Reuse.scalar (selectPlan program (wrongSlot crossed{id}) ticket{id}) (fun _ => 0) (Lanes.lookup [17]) ≠ Zyme.invoke q1 (Lanes.lookup [17]) ∧ Reuse.scalar (selectPlan program (publish crossed{id} true) ticket{id}) (fun _ => 0) = Zyme.invoke q1 := detect (s := crossed{id}) (table := program) (t := ticket{id}) (args := [17]) (trace empty {path}) owner{id} cert1 wrong{id}.2 (by rw [wrong{id}.1]; decide +kernel)"));
        e.counterexamples += 1;
    }

    fn exercise(&mut self, e: &mut Evidence, n: usize, program: usize, hot: bool) {
        let path = self.path();
        let p = &self.handles[n];
        assert_eq!(
            p.artifact(),
            compile(&e.packets[program]).unwrap().artifact()
        );
        let before = self.session.daemon.stats()[7];
        let mut kernel = self.session.daemon.kernel(p).unwrap();
        assert_eq!(self.session.daemon.stats()[7], before + u64::from(hot));
        for size in [3usize, 64, 129] {
            let mut input = (0..size as u64).map(|x| 17 + x).collect::<Vec<_>>();
            let fault = match size {
                64 => Some(1),
                129 => Some(128),
                _ => None,
            };
            if let Some(j) = fault {
                input[j] = u64::MAX;
            }
            let old = (0..size as u64).map(|j| 10001 + j).collect::<Vec<_>>();
            let mut output = old.clone();
            let mut expected = old.clone();
            for (j, x) in input.iter().enumerate() {
                match p.eval_with(&[*x], &[]) {
                    Ok(values) => expected[j] = values[0][1].as_u64().unwrap(),
                    Err((7, _)) => {
                        assert_eq!(fault, Some(j));
                        break;
                    }
                    Err(err) => panic!("{err:?}"),
                }
            }
            assert_eq!(
                kernel.batch(&input, &mut output),
                fault.map_or(Ok(()), |j| Err((7, j)))
            );
            assert_eq!(output, expected);
            e.batches += 1;
            e.faults += usize::from(fault.is_some());
            let args = input.into_iter().map(|x| vec![x]).collect::<Vec<_>>();
            e.sample(&path, n, program, &args, &old, &output, fault);
        }
        self.events.push(format!(".kernel {n} {}", self.clock));
        self.cut();
    }

    fn edit(&mut self, e: &mut Evidence, src: &[u8]) {
        assert_eq!(
            self.session.request(&json!([0, src])).unwrap(),
            json!([0, 1, [], 1])
        );
        let p = self.session.current();
        let a = self.issue(p);
        let cost = self.session.daemon.stats()[3];
        self.events.push(format!(".build k0 {cost} 0"));
        assert_eq!(
            self.session.request(&json!([1, 1, [], [17]])).unwrap(),
            json!([1, 2, [[0, 75]]])
        );
        self.events.push(".touch 0 0".into());
        self.cut();
        self.start(a, Some(2));
        assert_eq!(self.session.request(&json!([6, 2, 1, 5, 1])), Err((4, 33)));
        assert!(matches!(
            self.session.request(&json!([6, 2, 1, u64::MAX, 33])),
            Err((7, _))
        ));
        assert!(Arc::ptr_eq(&self.session.current(), &self.handles[a]));
        assert_eq!(
            self.session.request(&json!([6, 2, 1, 5, 33])).unwrap(),
            json!([6, 3, 33, [[0, 162]]])
        );
        let b = self.issue(self.session.current());
        assert_ne!(a, b);
        self.events.push(".detached k1".into());
        self.cut();
        self.finish(true);
        assert_eq!(self.session.request(&json!([9, 2, [[17]]])), Err((14, 0)));
        self.exercise(e, b, 1, false);
        assert_eq!(
            self.session.request(&json!([9, 3, [[17]]])).unwrap(),
            json!([9, 3, [[162]]])
        );
        self.events.push(format!(".kernel {b} 0"));
        self.cut();
        assert_eq!(
            self.session.request(&json!([0, src])).unwrap(),
            json!([0, 4, [], 1])
        );
        assert!(Arc::ptr_eq(&self.session.current(), &self.handles[a]));
        self.events.push(format!(".build k0 {cost} 0"));
        self.cut();
        assert_eq!(
            self.session.request(&json!([9, 4, [[17]]])).unwrap(),
            json!([9, 4, [[75]]])
        );
        self.events.push(format!(".kernel {a} 0"));
        self.cut();
        self.exercise(e, a, 0, true);
    }

    fn scenario(&mut self, e: &mut Evidence) {
        let src = e.packets[0].clone();
        let other = e.packets[1].clone();
        if self.id == 5 {
            self.edit(e, &src);
            return;
        }
        let growth = if self.id == 4 { 10000 } else { 0 };
        let a = self.open(&src, growth, Kind::Source);
        self.cut();
        self.start(a, None);
        let b = match self.id {
            0 => {
                let b = self.open(&other, 0, Kind::Source);
                self.session.daemon.touch(&self.handles[a]);
                self.events.push(format!(".touch {a} 0"));
                self.cut();
                self.counterexample(e, b);
                b
            }
            1 | 2 => {
                self.expire();
                let b = self.open(if self.id == 1 { &src } else { &other }, 0, Kind::Source);
                assert_ne!(a, b);
                self.cut();
                if self.id == 2 {
                    self.counterexample(e, b);
                }
                b
            }
            3 => {
                let b = self.open(&other, 0, Kind::Source);
                for j in 0..14 {
                    self.open(&[10, 0, 128 + j, 44, 48], 0, Kind::Source);
                }
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], LIMIT as u64);
                assert_eq!(self.session.daemon.stats()[9], 0);
                self.open(&[10, 0, 177, 44, 48], 0, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[9], 1);
                assert_eq!(self.open(&other, 0, Kind::Source), b);
                self.cut();
                b
            }
            4 => {
                assert!(self.session.daemon.stats()[3] > MAX_BYTES as u64 / 2);
                let b = self.open(&other, growth, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], 1);
                assert_eq!(self.session.daemon.stats()[9], 1);
                b
            }
            6 => {
                for kind in [Kind::Image, Kind::Graph, Kind::Inferred] {
                    assert!(matches!(
                        self.session.daemon.build(kind, &src, || Err((27, 9))),
                        Err((27, 9))
                    ));
                }
                let alias = self.open(&src, 0, Kind::Inferred);
                assert_ne!(alias, a);
                let b = self.open(&other, 17000, Kind::Source);
                self.cut();
                assert_eq!(self.session.daemon.stats()[1], 2);
                self.finish(true);
                let before = self.session.daemon.stats()[7];
                self.session.daemon.kernel(&self.handles[alias]).unwrap();
                assert_eq!(self.session.daemon.stats()[7], before);
                self.events.push(format!(".kernel {alias} 0"));
                self.cut();
                self.exercise(e, a, 0, true);
                self.exercise(e, b, 1, false);
                return;
            }
            _ => unreachable!(),
        };
        self.finish(self.id == 0);
        if self.id == 1 {
            self.start(b, None);
            self.finish(true);
            self.exercise(e, b, 0, true);
        } else {
            self.exercise(e, b, 1, false);
        }
        self.exercise(e, a, 0, self.id == 0);
    }
}
