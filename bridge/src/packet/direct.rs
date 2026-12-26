use super::*;
use serde::de::{DeserializeSeed, Deserializer, Error, SeqAccess, Visitor};
use std::{fmt, marker::PhantomData};

struct Limited<T, const N: usize>(Vec<T>);

impl<'de, T: Deserialize<'de>, const N: usize> Deserialize<'de> for Limited<T, N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Array::<T, N>(PhantomData))
    }
}

struct Array<T, const N: usize>(PhantomData<T>);

impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Array<T, N> {
    type Value = Limited<T, N>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut v = Vec::new();
        while let Some(x) = seq.next_element()? {
            if v.len() == N {
                return Err(A::Error::custom(4));
            }
            v.push(x)
        }
        if v.is_empty() {
            return Err(A::Error::custom(4));
        }
        Ok(Limited(v))
    }
}

struct Row<'a>(&'a mut [u64]);

impl<'de> DeserializeSeed<'de> for Row<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_tuple(self.0.len(), self)
    }
}

impl<'de> Visitor<'de> for Row<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[u64]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        for v in self.0 {
            *v = seq.next_element()?.ok_or_else(|| A::Error::custom(25))?;
        }
        Ok(())
    }
}

struct Rows<'a, 'p>(usize, &'a mut wtn_zyme::Kernel<'p>);

impl<'de> DeserializeSeed<'de> for Rows<'_, '_> {
    type Value = R<Vec<Event>>;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Rows<'_, '_> {
    type Value = R<Vec<Event>>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[[]]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let Rows(width, kernel) = self;
        let mut words = vec![0; width * 64];
        let mut events = Vec::<Event>::new();
        let mut fault = None;
        let mut count = 0;
        loop {
            let mut n = 0;
            while n != 64
                && seq
                    .next_element_seed(Row(&mut words[width * n..width * (n + 1)]))?
                    .is_some()
            {
                n += 1;
            }
            if n == 0 {
                break;
            }
            if count + n > MAX_EVENTS {
                return Err(A::Error::custom(4));
            }
            if fault.is_none() && kernel.check_events(count + n).is_ok() {
                events.resize(count + n, [0; 4]);
                if width == 0 {
                    let value = kernel.apply(&[]).map_err(|e| A::Error::custom(e.0))?;
                    events[count..].fill(value.try_into().unwrap());
                } else if let Err((code, i)) =
                    kernel.batch(&words[..width * n], events[count..].as_flattened_mut())
                {
                    fault = Some((code, count + i));
                }
            }
            count += n;
            if n < 64 {
                break;
            }
        }
        if count == 0 {
            return Ok(Err((4, 0)));
        }
        Ok(kernel.check_events(count).and(match fault {
            Some(e) => Err(e),
            None => Ok(events),
        }))
    }
}

struct Compiled;

impl<'de> Visitor<'de> for Compiled {
    type Value = R<Request>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[u8,rev,code,rows]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let bad = || A::Error::custom(27);
        let mode = seq.next_element()?.ok_or_else(bad)?;
        let expected = Some(seq.next_element()?.ok_or_else(bad)?);
        let code: Code = seq.next_element()?.ok_or_else(bad)?;
        let plan = compile(&code.0).map_err(|_| bad())?;
        let mut kernel = plan.kernel().map_err(|_| bad())?;
        let result = seq
            .next_element_seed(Rows(plan.arity(), &mut kernel))?
            .ok_or_else(bad)?;
        Ok(result.map(|events| Request {
            mode,
            expected,
            extended: false,
            events,
        }))
    }
}

type Events = Limited<Event, MAX_EVENTS>;
type Code = Limited<u8, { wtn_zyme::LIMIT }>;

impl Request {
    pub fn direct(bytes: &[u8]) -> Option<R<Self>> {
        let (mode, expected, events) = match bytes {
            [b'[', b'0', b',', ..] => {
                let (mode, events): (u8, Events) = serde_json::from_slice(bytes).ok()?;
                (mode, None, events.0)
            }
            [b'[', b'1' | b'3', b',', ..] => {
                if let Ok((mode, rev, events)) =
                    serde_json::from_slice::<(u8, Revision, Events)>(bytes)
                {
                    (mode, Some(rev), events.0)
                } else {
                    let mut decoder = serde_json::Deserializer::from_slice(bytes);
                    let request = (&mut decoder).deserialize_tuple(4, Compiled).ok()?;
                    decoder.end().ok()?;
                    return Some(request);
                }
            }
            _ => return None,
        };
        Some(Ok(Self {
            mode,
            expected,
            extended: false,
            events,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn verify(bytes: &[u8], direct: bool) {
        let parsed = serde_json::from_slice(bytes)
            .map_err(|_| (13, 0))
            .and_then(Request::parse);
        let typed = Request::direct(bytes);
        assert_eq!(typed.is_some(), direct);
        if let Some(actual) = typed {
            assert_eq!(actual, parsed);
        }
    }

    #[test]
    fn requests() {
        let rev = [254; 32];
        let events = [[0, 1, 0, 0], [3, 65535, 0, u64::MAX]];
        let code = [10, 0, 48, 10, 1, 48, 10, 2, 48, 10, 3, 10, 4, 32, 48];
        for mode in [1, 3] {
            for frame in [
                json!([mode, rev, code, []]),
                json!([mode, rev, events]),
                json!([mode, rev, code, vec![[2, 0, 0, 1, 2]; 2]]),
                json!([mode, rev, code, [[2, 0, 0, 1, u64::MAX]]]),
                json!([mode, rev, [129, 48, 130, 48, 128, 48, 128, 48], [[], []]]),
                json!([mode, rev, [129, 48], [[]]]),
            ] {
                verify(&serde_json::to_vec(&frame).unwrap(), true);
            }
            for frame in [
                json!([mode, rev, code, [[2, 0, 0, 1]]]),
                json!([mode, rev, [0], [[]]]),
                json!([mode, [0], events]),
                json!([mode, rev, 8, events]),
                json!([mode, rev, events, null]),
                json!([mode, rev, code, [[1, 2], []]]),
                json!([mode, rev, code, [vec![0; 257]]]),
            ] {
                verify(&serde_json::to_vec(&frame).unwrap(), false);
            }
        }
        verify(&serde_json::to_vec(&(0, events)).unwrap(), true);
        for input in [
            "[0]",
            "[0,[]]",
            " [0,[[0,0,0,0]]]",
            "[0,[[false,0,0,0]]]",
            "[0,[[0,0,0,-0]]]",
            "[0,[[0,1.0,0,0]]]",
            "[0,[[0,1,0,0]]",
            "[0,[[0,1,0,0]]]0",
            "[0,8,[[1,1,0,0]]]",
            "[3,[],[]]",
            "[41,[]]",
        ] {
            verify(input.as_bytes(), false);
        }
    }

    #[test]
    fn lanes() {
        let rev = [0; 32];
        let code = [10, 0, 48, 10, 1, 48, 10, 2, 48, 10, 3, 10, 4, 32, 48];
        for n in [1, 63, 64, 65, 127, 128, 129, 257] {
            let mut rows = vec![[2, 3, 0, 1, 2u64]; n];
            verify(&serde_json::to_vec(&(3, rev, code, &rows)).unwrap(), true);
            for i in [0, n / 2, n - 1] {
                rows[i][4] = u64::MAX;
                let bytes = serde_json::to_vec(&(3, rev, code, &rows)).unwrap();
                verify(&bytes, true);
                assert_eq!(Request::direct(&bytes).unwrap().unwrap_err(), (7, i));
                rows[i][4] = 2;
            }
        }
        let mut rows = vec![vec![2, 3, 0, 1, 2u64]; 129];
        rows[0][4] = u64::MAX;
        rows[128].push(5);
        verify(&serde_json::to_vec(&(3, rev, code, &rows)).unwrap(), false);
        for code in [vec![128, 48], vec![128, 48, 128, 48, 128, 48, 128, 48]] {
            verify(
                &serde_json::to_vec(&(3, rev, code, Vec::<Event>::new())).unwrap(),
                true,
            );
        }
    }

    #[test]
    fn bounds() {
        let mut events = vec![[0u64, 0, 0, 0]; MAX_EVENTS];
        verify(&serde_json::to_vec(&(0, &events)).unwrap(), true);
        events.push([0; 4]);
        verify(&serde_json::to_vec(&(0, &events)).unwrap(), false);
    }
}
