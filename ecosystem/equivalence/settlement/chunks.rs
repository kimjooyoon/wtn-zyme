include!("pages.rs");
use page::{Rows, digits};

const CHUNK: usize = 1024;

pub enum Record {
    Items(Vec<Value>),
    Chunks { data: Box<[u8]>, stride: usize },
}

impl From<Vec<Value>> for Record {
    fn from(rows: Vec<Value>) -> Self {
        Self::Items(rows)
    }
}

impl Record {
    pub fn bytes(buffer: Vec<u8>, stride: usize) -> Self {
        Self::Chunks {
            data: buffer.into_boxed_slice(),
            stride,
        }
    }
}

impl Rows for Record {
    fn count(&self) -> usize {
        match self {
            Self::Items(items) => items.len(),
            Self::Chunks { data, .. } => data.len().div_ceil(CHUNK),
        }
    }
    fn weight(&self, i: usize) -> u64 {
        match self {
            Self::Items(items) => items.weight(i),
            Self::Chunks { data, stride } => {
                let n = (data.len() - i * CHUNK).min(CHUNK);
                digits(i * stride) + 7 + 2 * n as u64
            }
        }
    }
    fn select(&self, i: usize) -> Value {
        match self {
            Self::Items(items) => items.select(i),
            Self::Chunks { data, stride } => {
                let start = i * CHUNK;
                let end = data.len().min(start + CHUNK);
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
            0, 1, 19, 1023, 1024, 1025, 2048, 2049, 10240, 4194303, 4194304,
        ] {
            let data: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
            for stride in [1, CHUNK] {
                let r = Record::bytes(data.clone(), stride);
                assert_eq!(r.count(), data.chunks(CHUNK).len());
                for i in [0, 1, 9, 10, 99, 100, 999, 1000, r.count().saturating_sub(1)] {
                    if i < r.count() {
                        let bytes = data.chunks(CHUNK).nth(i).unwrap();
                        let wanted = json!([i * stride, lines::to_hex(bytes)]);
                        assert_eq!(r.select(i), wanted);
                        assert_eq!(r.weight(i) + 7, charge(&wanted));
                    }
                }
            }
        }
    }
}
