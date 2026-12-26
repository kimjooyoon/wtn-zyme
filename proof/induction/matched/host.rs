use super::{fixture::*, transport::*};
use std::{env, fs, path::PathBuf, process::Output};
use wtn_zyme::{Agent, Fault, book::Event};

pub struct Host {
    path: PathBuf,
    mode: u8,
}

impl Host {
    pub fn new(mode: u8) -> Self {
        let path = PathBuf::from(env::var_os("MATCH_ROOT").unwrap()).join(mode.to_string());
        fs::create_dir(&path).unwrap();
        fs::File::create_new(path.join("market.deals")).unwrap();
        Self { path, mode }
    }

    fn execute(&self, write: Option<(&[Event], Access)>, body: &str) -> Output {
        let mode = self.mode + u8::from(write.is_none());
        prepare(&self.path, mode, write, body)
            .wait_with_output()
            .unwrap()
    }

    fn disk(&self, log: &[Event]) {
        let bytes = fs::read(self.path.join("market.deals")).unwrap();
        assert_eq!(bytes, statements(log).as_bytes());
    }

    fn append(
        &self,
        log: &[Event],
        rev: &[Event],
        a: Access,
        es: &[Event],
    ) -> (Option<Fault>, Vec<u8>) {
        self.disk(log);
        let out = self.execute(Some((rev, a)), &statements(es));
        let actual = result(out, es);
        if actual.0.is_none() {
            self.disk(&[log, es].concat());
        } else {
            self.disk(log);
        }
        actual
    }

    fn read(&self, log: &[Event], ids: &[u16]) -> Vec<u8> {
        self.disk(log);
        let out = self.execute(None, &requests(ids));
        self.disk(log);
        response(out)
    }
}

pub fn write(
    hosts: &[Host; 2],
    log: &[Event],
    rev: &[Event],
    a: Access,
    es: &[Event],
) -> Option<Fault> {
    let first = hosts[0].append(log, rev, a, es);
    assert_eq!(first, hosts[1].append(log, rev, a, es));
    first.0
}

pub fn observe(hosts: &[Host; 2], log: &[Event], ids: &[u16], agent: &mut Agent) -> View {
    let bytes = hosts[0].read(log, ids);
    assert_eq!(bytes, hosts[1].read(log, ids));
    decode(&bytes, log, ids, agent)
}
