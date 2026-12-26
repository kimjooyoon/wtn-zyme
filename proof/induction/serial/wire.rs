use serde_json::{Value, json};
use std::{
    env,
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

pub fn reference(id: u32) -> Vec<u8> {
    let mut out = vec![0x92, 53];
    match id {
        0..128 => out.push(id as u8),
        128..256 => out.extend([0xcc, id as u8]),
        256..65536 => {
            out.push(0xcd);
            out.extend((id as u16).to_be_bytes());
        }
        _ => {
            out.push(0xce);
            out.extend(id.to_be_bytes());
        }
    }
    out
}

pub fn restore(image: &[u8]) -> Vec<u8> {
    let mut out = vec![0x92, 53, 0xc4, u8::try_from(image.len()).unwrap()];
    out.extend(image);
    out
}

pub struct Wire {
    child: Child,
    left: u64,
    replies: Vec<Vec<u8>>,
}

impl Wire {
    pub fn open(seed: Option<u32>) -> Self {
        let mut cmd =
            Command::new(env::var_os(if seed.is_some() { "SERIAL_BIN" } else { "ZYME" }).unwrap());
        if let Some(n) = seed {
            cmd.env("SERIAL_SEED", n.to_string());
        }
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            child,
            left: 4096,
            replies: vec![],
        }
    }

    pub fn frame(&mut self, bytes: &[u8]) -> Vec<u8> {
        let tx = self.child.stdin.as_mut().unwrap();
        let n = u32::try_from(bytes.len()).unwrap();
        tx.write_all(&n.to_le_bytes()).unwrap();
        tx.write_all(bytes).unwrap();
        tx.flush().unwrap();
        let rx = self.child.stdout.as_mut().unwrap();
        let mut header = [0; 4];
        rx.read_exact(&mut header).unwrap();
        let n = u32::from_le_bytes(header) as usize;
        assert!((1..1 << 24).contains(&n));
        let mut buf = vec![0; n];
        rx.read_exact(&mut buf).unwrap();
        self.replies.push([&header[..], &buf].concat());
        buf
    }

    pub fn warm(&mut self, n: u32, image: &[u8]) {
        let bytes = restore(image);
        for id in 1..=n {
            assert_eq!(self.frame(&bytes), reference(id));
            self.replies.clear();
        }
    }

    pub fn capture(&self) -> &[u8] {
        self.replies.last().unwrap()
    }

    pub fn call(&mut self, frame: Value) -> Value {
        let bytes = self.frame(&rmp_serde::to_vec(&frame).unwrap());
        let reply: Value = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(rmp_serde::to_vec(&reply).unwrap(), bytes);
        reply
    }

    pub fn page(&mut self, mut q: Value) -> Value {
        let op = if q.is_array() { 56 } else { 52 };
        let cap = q.get("tokens").and_then(Value::as_u64).unwrap_or(4096);
        let frame = if op == 52 {
            self.left = 65536;
            q["tokens"] = json!(cap);
            q["remaining"] = json!(self.left);
            q["reserve"] = json!(17);
            json!([52, q])
        } else {
            json!([56, q, cap])
        };
        let mut reply = self.call(frame);
        assert_eq!(reply[0], op);
        let mut r = reply[1].take();
        let left = r["left"].as_u64().unwrap();
        r["left"] = json!(self.left);
        let charge = serde_json::to_vec(&r.to_string()).unwrap().len() as u64 + 5;
        assert_eq!(left + charge, self.left);
        assert!(charge <= cap && left >= 17);
        self.left = left;
        r.as_object_mut().unwrap().remove("left");
        r
    }

    pub fn program(&mut self, id: u32, input: Option<&[u8]>) -> Option<Vec<u8>> {
        let mut msg = reference(id);
        if let Some(data) = input {
            msg[0] = 0x93;
            msg.extend([0xc4, u8::try_from(data.len()).unwrap()]);
            msg.extend(data);
        }
        let reply = self.frame(&msg);
        if reply == [0x93, 255, 36, 0] {
            return None;
        }
        assert_eq!(&reply[..3], &[0x92, 53, 0xc6]);
        assert_eq!(
            u32::from_be_bytes(reply[3..7].try_into().unwrap()) as usize,
            reply.len() - 7
        );
        Some(reply[7..].to_vec())
    }

    pub fn finish(mut self) -> Vec<Vec<u8>> {
        drop(self.child.stdin.take());
        let mut rest = vec![];
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut rest)
            .unwrap();
        assert!(rest.is_empty() && self.child.wait().unwrap().success());
        self.replies
    }
}
