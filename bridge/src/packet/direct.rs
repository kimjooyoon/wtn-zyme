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

#[derive(Default)]
struct Matrix {
    count: usize,
    width: usize,
    words: Vec<u64>,
}

impl<'de> Deserialize<'de> for Matrix {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Self::default())
    }
}

impl<'de> Visitor<'de> for Matrix {
    type Value = Self;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[[]]")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Self, A::Error> {
        while let Some(width) = seq.next_element_seed(&mut self)? {
            if self.count == MAX_EVENTS || self.count != 0 && self.width != width {
                return Err(A::Error::custom(25));
            }
            self.width = width;
            self.count += 1;
        }
        if self.count == 0 {
            return Err(A::Error::custom(4));
        }
        Ok(self)
    }
}

impl<'de> DeserializeSeed<'de> for &mut Matrix {
    type Value = usize;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<usize, D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for &mut Matrix {
    type Value = usize;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[u64]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<usize, A::Error> {
        let start = self.words.len();
        while let Some(word) = seq.next_element::<u64>()? {
            if self.words.len() - start == 256 || self.words.len() == 1 << 22 {
                return Err(A::Error::custom(4));
            }
            self.words.push(word);
        }
        Ok(self.words.len() - start)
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
                    let (mode, rev, code, rows): (u8, Revision, Code, Matrix) =
                        serde_json::from_slice(bytes).ok()?;
                    let result = program_words(&code.0, rows.count, |arity| {
                        if rows.width != arity {
                            return Err((25, 0));
                        }
                        Ok(rows.words)
                    });
                    return Some(result.map(|events| Self {
                        mode,
                        expected: Some(rev),
                        extended: false,
                        events,
                    }));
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
                json!([mode, rev, events]),
                json!([mode, rev, code, vec![[2, 0, 0, 1, 2]; 2]]),
                json!([mode, rev, code, [[2, 0, 0, 1, u64::MAX]]]),
                json!([mode, rev, [129, 48, 130, 48, 128, 48, 128, 48], [[], []]]),
                json!([mode, rev, code, [[2, 0, 0, 1]]]),
                json!([mode, rev, [0], [[]]]),
                json!([mode, rev, [129, 48], [[]]]),
            ] {
                verify(&serde_json::to_vec(&frame).unwrap(), true);
            }
            for frame in [
                json!([mode, [0], events]),
                json!([mode, rev, 8, events]),
                json!([mode, rev, events, null]),
                json!([mode, rev, code, [[1, 2], []]]),
                json!([mode, rev, code, [vec![0; 257]]]),
                json!([mode, rev, code, []]),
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
    fn bounds() {
        let mut events = vec![[0u64, 0, 0, 0]; MAX_EVENTS];
        verify(&serde_json::to_vec(&(0, &events)).unwrap(), true);
        events.push([0; 4]);
        verify(&serde_json::to_vec(&(0, &events)).unwrap(), false);
    }
}
