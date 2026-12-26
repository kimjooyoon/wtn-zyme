fn reject(market: &Market<'_>, seed: &Seed, legacy: &str) -> usize {
    let mut count = 0;
    let mut fault = |frame: &[u8], code: u32, at: usize| {
        let dir = Root::new(seed);
        let paths = NAMES.map(|name| dir.0.join(name));
        let bad = pinned(
            &dir,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", "3", "1"],
            frame,
        );
        assert_eq!(bad.status.code(), Some(1), "{count}");
        assert!(bad.stdout.is_empty());
        assert_eq!(
            bad.stderr,
            format!("[-1,{code},{at}]\n").as_bytes(),
            "{count}"
        );
        assert_eq!(&dir.read(), seed);
        count += 1;
    };
    let spec = [128, 1, 0, 1];
    let packet = |ids: &[&str], trial: [u64; 4], mode: u8| {
        let mut bytes = cost_check::payload(POLICY, seed, ids, trial);
        bytes.push(mode);
        bytes
    };
    let base = packet(&[legacy], spec, 0);
    let valid = wrap17(&base);
    for (slot, at) in [(12, 2), (44, 0), (76, 1)] {
        let mut changed = valid.clone();
        changed[slot] ^= 1;
        fault(&changed, 31, at);
    }
    let mut wrong = valid.clone();
    wrong[6] = 16;
    fault(&wrong, 31, 2);
    for cut in [1, 2, 9, 17, 25] {
        fault(&wrap17(&base[..base.len() - cut]), 27, 0);
    }
    fault(&wrap17(&[base.as_slice(), &[0]].concat()), 27, 128);
    for (n, mode) in [(1, 3), (128, 130), (128, 255)] {
        fault(
            &wrap17(&packet(&[legacy], [n, 1, 0, u64::from(n > 1)], mode)),
            26,
            usize::from(mode) - 2,
        );
    }
    for (trial, code, at) in [
        ([0, 1, 0, 1], 4, 0),
        ([129, 1, 0, 1], 4, 0),
        ([1, 0, 0, 0], 26, 0),
        ([1, 1, 0, 1], 26, 0),
        ([2, 1, 0, 0], 26, 0),
        ([2, 1, 0, u64::MAX], 26, 1),
        ([128, (1 << 53) - 127, 0, 1], 26, 127),
        ([128, 1, 255_999_999_874, 1], 26, 127),
    ] {
        fault(&wrap17(&packet(&[legacy], trial, 2)), code, at);
    }
    let rejected: Value = serde_json::from_slice(ADMISSION).unwrap();
    let ids: Vec<Vec<u8>> = serde_json::from_value(rejected["rejected"].clone()).unwrap();
    for key in ids {
        let mut bytes = packet(&["A"], spec, 1);
        bytes[100..102].copy_from_slice(&(key.len() as u16).to_le_bytes());
        bytes.splice(102..103, key);
        fault(&wrap17(&bytes), 26, 0);
    }
    for name in ["A", legacy] {
        let mut bytes = packet(&[name], spec, 1);
        bytes[101] ^= 0x80;
        fault(&wrap17(&bytes), 26, 0);
    }
    fault(&wrap17(&packet(&[&format!("X{legacy}")], spec, 1)), 26, 0);
    fault(&wrap17(&packet(&[legacy, legacy], spec, 1)), 26, 1);
    let unbound = Root::new(seed);
    let (bad, _) = unbound.run(&market.lab.program, &["3", "3"], &valid, false);
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert_eq!(bad.stderr, b"[-1,18,0]\n");
    assert_eq!(&unbound.read(), seed);
    count + 1
}
