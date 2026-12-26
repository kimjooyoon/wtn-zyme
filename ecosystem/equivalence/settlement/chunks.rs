include!("pages.rs");
use page::{Rows, digits};

const CHUNK: usize = 1024;

pub enum Record {
    Items(Vec<Value>),
    Chunks {
        data: Box<[u8]>,
        stride: usize,
        chunk: usize,
    },
}

impl From<Vec<Value>> for Record {
    fn from(rows: Vec<Value>) -> Self {
        Self::Items(rows)
    }
}

impl Record {
    pub fn bytes(buffer: Vec<u8>, stride: usize) -> Self {
        Self::pieces::<CHUNK>(buffer, stride)
    }
    pub fn pieces<const SIZE: usize>(buffer: Vec<u8>, stride: usize) -> Self {
        const { assert!(SIZE > 0) };
        Self::Chunks {
            data: buffer.into_boxed_slice(),
            chunk: SIZE,
            stride,
        }
    }
}

impl Rows for Record {
    fn count(&self) -> usize {
        match self {
            Self::Items(items) => items.len(),
            Self::Chunks { data, chunk, .. } => data.len().div_ceil(*chunk),
        }
    }
    fn weight(&self, i: usize) -> u64 {
        match self {
            Self::Items(items) => items.weight(i),
            Self::Chunks {
                data,
                stride,
                chunk,
            } => {
                let n = (data.len() - i * chunk).min(*chunk);
                digits(i * stride) + 7 + 2 * n as u64
            }
        }
    }
    fn select(&self, i: usize) -> Value {
        match self {
            Self::Items(items) => items.select(i),
            Self::Chunks {
                data,
                stride,
                chunk,
            } => {
                let start = i * chunk;
                let end = data.len().min(start + chunk);
                json!([i * stride, lines::to_hex(&data[start..end])])
            }
        }
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    #[test]
    fn records_match_literal_bytes_and_escaped_sizes() {
        for n in [
            0, 1, 19, 1023, 1024, 1025, 1791, 1792, 1793, 2048, 2049, 10240, 4194303, 4194304,
        ] {
            let data: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
            for (chunk, stride) in [(CHUNK, 1), (CHUNK, CHUNK), (1792, 1792)] {
                let r = if chunk == CHUNK {
                    Record::bytes(data.clone(), stride)
                } else {
                    Record::pieces::<1792>(data.clone(), stride)
                };
                assert_eq!(r.count(), data.chunks(chunk).len());
                for i in [0, 1, 9, 10, 99, 100, 999, 1000, r.count().saturating_sub(1)] {
                    if i < r.count() {
                        let bytes = data.chunks(chunk).nth(i).unwrap();
                        let wanted = json!([i * stride, lines::to_hex(bytes)]);
                        assert_eq!(r.select(i), wanted);
                        assert_eq!(r.weight(i) + 7, charge(&wanted));
                    }
                }
            }
        }
    }
}
