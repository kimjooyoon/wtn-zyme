use super::{SCOPE, launch, write};
use crate::hash;
use std::{
    path::Path,
    sync::{RwLock, mpsc},
    thread,
};

pub(super) const LANES: usize = 8;
type Reply = (bool, Vec<u8>, Vec<u8>);

fn deposit(lane: usize) -> Vec<u8> {
    format!("deposit a{lane} {}\n", 100 + lane).into_bytes()
}

fn stale(reply: &Reply) -> bool {
    !reply.0 && reply.1.is_empty() && reply.2 == b"[-1,19,0]\n"
}

fn verify(
    replies: &[Reply],
    mut image: impl FnMut(&[u8]) -> crate::Result<()>,
    replay: impl FnOnce(&[u8]) -> crate::Result<Reply>,
) -> crate::Result<usize> {
    if replies.len() != LANES {
        return Err("pair_race_count".into());
    }
    let mut wins = 0;
    let mut expected = Vec::new();
    for (lane, reply) in replies.iter().enumerate() {
        if reply.0 && reply.1 == b"{\"added\":1}\n" && reply.2.is_empty() {
            wins += 1;
            expected = deposit(lane);
        } else if !stale(reply) {
            return Err("pair_race_reply".into());
        }
    }
    if wins != 1 {
        return Err("pair_race_winners".into());
    }
    image(&expected)?;
    let result = replay(&expected);
    image(&expected)?;
    if !stale(&result?) {
        return Err("pair_race_replay".into());
    }
    Ok(wins)
}

pub(super) fn race(bin: &Path, mode: u8) -> crate::Result<usize> {
    if !matches!(mode, 70 | 72) {
        return Err("pair_race_mode".into());
    }
    let dir = launch::fresh(b"")?;
    let root = &dir.0;
    let revision = hash(b"");
    let submit = |input: &[u8]| write(bin, mode, root, &revision, &SCOPE, input);
    contend(root, submit)
}

pub(super) fn contend(
    root: &Path,
    submit: impl Fn(&[u8]) -> crate::Result<Reply> + Sync,
) -> crate::Result<usize> {
    let gate = RwLock::new(false);
    let replies = thread::scope(|scope| -> crate::Result<Vec<Reply>> {
        let mut release = gate.write().map_err(|_| "pair_race_gate")?;
        let (ready, arrivals) = mpsc::channel();
        let mut handles = Vec::with_capacity(LANES);
        for lane in 0..LANES {
            let gate = &gate;
            let submit = &submit;
            let ready = ready.clone();
            let input = deposit(lane);
            handles.push(thread::Builder::new().spawn_scoped(scope, move || {
                ready.send(()).map_err(|_| "pair_race_ready")?;
                drop(ready);
                if !*gate.read().map_err(|_| "pair_race_gate")? {
                    return Err("pair_race_cancel");
                }
                submit(&input).map_err(|_| "pair_race_write")
            })?);
        }
        drop(ready);
        if arrivals.into_iter().count() != LANES {
            return Err("pair_race_ready".into());
        }
        *release = true;
        drop(release);
        let joined: Vec<_> = handles.into_iter().map(|h| h.join()).collect();
        let mut replies = Vec::with_capacity(LANES);
        for result in joined {
            replies.push(result.map_err(|_| "pair_race_join")??);
        }
        Ok(replies)
    })?;
    verify(&replies, |expected| launch::image(root, expected), submit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused() -> Reply {
        (false, Vec::new(), b"[-1,19,0]\n".to_vec())
    }

    fn winner() -> Reply {
        (true, b"{\"added\":1}\n".to_vec(), Vec::new())
    }

    fn replies() -> Vec<Reply> {
        let mut rows = vec![refused(); LANES];
        rows[6] = winner();
        rows
    }

    const LEDGER: &[u8] = b"deposit a6 106\n";

    fn check(rows: &[Reply], before: &[u8], after: &[u8], replay: Reply) -> crate::Result<usize> {
        let mut views = [before, after].into_iter();
        verify(
            rows,
            |expected| {
                if views.next() == Some(expected) {
                    Ok(())
                } else {
                    Err("bad_image".into())
                }
            },
            |input| {
                if input == LEDGER {
                    Ok(replay)
                } else {
                    Err("bad_replay".into())
                }
            },
        )
    }

    #[test]
    fn success_belongs_to_the_matching_request() {
        let mut rows = replies();
        assert_eq!(check(&rows, LEDGER, LEDGER, refused()).unwrap(), 1);
        rows.swap(6, 2);
        assert!(check(&rows, LEDGER, LEDGER, refused()).is_err());
        rows[6] = winner();
        assert!(check(&rows, LEDGER, LEDGER, refused()).is_err());
        rows.fill(refused());
        assert!(check(&rows, LEDGER, LEDGER, refused()).is_err());
    }

    #[test]
    fn refusals_are_exact_in_both_phases() {
        for bad in [
            (false, Vec::new(), b"[-1,19,1]\n".to_vec()),
            (false, Vec::new(), b"[-1,18,0]\n".to_vec()),
            (false, Vec::new(), b"[-1,19,0]".to_vec()),
            (false, vec![b'\n'], refused().2),
            (true, Vec::new(), refused().2),
        ] {
            let mut rows = replies();
            rows[7] = bad.clone();
            assert!(check(&rows, LEDGER, LEDGER, refused()).is_err());
            assert!(check(&replies(), LEDGER, LEDGER, bad).is_err());
        }
    }

    #[test]
    fn partial_winner_and_replay_mutation_fail() {
        let rows = replies();
        let partial = b"deposit a6 106";
        assert!(check(&rows, partial, LEDGER, refused()).is_err());
        assert!(check(&rows, LEDGER, partial, refused()).is_err());
        assert!(check(&rows, LEDGER, LEDGER, winner()).is_err());
    }
}
