use super::{R, Value, array, hash, json};

const GROUPS: [[usize; 2]; 2] = [[0, 1], [2, 3]];

struct Window {
    total: [u64; 4],
    fixed: [u64; 4],
    owner: [usize; 2],
    seconds: [u64; 2],
}

fn positive(v: &Value, max: u64) -> R<u64> {
    v.as_u64().filter(|n| (1..=max).contains(n)).ok_or((27, 0))
}

impl Window {
    fn read(row: &Value) -> R<Self> {
        let [rev, run, attempt, runner, jobs, phases] = array(row, 0)? else {
            return Err((27, 0));
        };
        if !rev.as_str().is_some_and(|s| {
            s.len() == 40
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        }) || !matches!(runner.as_str(), Some("ubuntu-24.04-arm" | "macos-15"))
            || array(jobs, 0)?.len() != 4
            || array(phases, 0)?.len() != 4
        {
            return Err((27, 0));
        }
        positive(run, u64::MAX)?;
        positive(attempt, u64::MAX)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut fixed = [0; 4];
        for (i, job) in array(jobs, 0)?.iter().enumerate() {
            let [id, elapsed] = array(job, i)? else {
                return Err((27, i));
            };
            if !seen.insert(positive(id, u64::MAX)?) {
                return Err((31, i));
            }
            fixed[i] = positive(elapsed, 3600)?;
        }
        let total = fixed;
        let mut owner = [4; 2];
        let mut seconds = [0; 2];
        for (i, phase) in array(phases, 0)?.iter().enumerate() {
            let [key, lane, elapsed] = array(phase, i)? else {
                return Err((27, i));
            };
            let which = usize::from(i > 0);
            let lane = lane.as_u64().filter(|&n| n < 4).ok_or((27, i))? as usize;
            if *key != [1095, 1216, 1217, 1218][i]
                || !GROUPS[which].contains(&lane)
                || (owner[which] != 4 && owner[which] != lane)
            {
                return Err((31, i));
            }
            owner[which] = lane;
            let s = positive(elapsed, 3600)?;
            seconds[which] += s;
            fixed[lane] = fixed[lane]
                .checked_sub(s)
                .filter(|&n| n != 0)
                .ok_or((31, i))?;
        }
        Ok(Self {
            total,
            fixed,
            owner,
            seconds,
        })
    }

    fn predict(&self, lanes: [usize; 2]) -> [u64; 4] {
        let mut seconds = self.fixed;
        for (i, lane) in lanes.into_iter().enumerate() {
            seconds[lane] += self.seconds[i];
        }
        seconds
    }
}

fn peak(times: [u64; 4]) -> u64 {
    times.into_iter().max().unwrap()
}

pub(crate) fn select(data: &Value) -> R<Value> {
    let [train, test] = array(data, 0)? else {
        return Err((27, 0));
    };
    let windows = [Window::read(train)?, Window::read(test)?];
    let current = windows[0].owner;
    if current != windows[1].owner || train[1] == test[1] || train[3] != test[3] {
        return Err((31, 0));
    }
    let mut best = (10000, 0, current);
    for a in GROUPS[0] {
        for b in GROUPS[1] {
            let lanes = [a, b];
            let worst = windows
                .iter()
                .map(|w| (10000 * peak(w.predict(lanes))).div_ceil(peak(w.total)))
                .max()
                .unwrap();
            let changed = usize::from(current[0] != a) + usize::from(current[1] != b);
            if worst <= 9700 {
                best = best.min((worst, changed, lanes));
            }
        }
    }
    let forecast = windows.each_ref().map(|w| [w.total, w.predict(best.2)]);
    Ok(json!([55, 2, best.2, forecast, best.0, hash(data), false]))
}

pub(super) fn verify(dag: &Value, records: &Value) -> R<()> {
    let decision = select(records)?;
    let rows = array(dag, 0)?;
    if rows.len() != 4 {
        return Err((35, 0));
    }
    for (i, row) in rows.iter().enumerate() {
        let ops = array(&row[3], i)?;
        for (group, action) in [40, 38].into_iter().enumerate() {
            if ops.iter().filter(|&x| *x == action).count() != usize::from(decision[2][group] == i)
            {
                return Err((35, i));
            }
        }
    }
    Ok(())
}
