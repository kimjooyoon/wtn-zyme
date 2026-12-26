struct Store {
    dir: PathBuf,
    revision: String,
}
fn snapshot(dir: &Path) -> R<Value> {
    let file = match File::open(dir.join("0")) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!([])),
        _ => return Err((11, 0)),
    };
    let mut data = vec![];
    file.take(1 << 23)
        .read_to_end(&mut data)
        .map_err(|_| (11, 0))?;
    if data.len() >= 1 << 23 {
        return Err((4, 0));
    }
    serde_json::from_slice(&data).map_err(|_| (31, 0))
}
impl Store {
    fn save(&mut self, bank: &Bank) -> R<()> {
        let dir = &self.dir;
        fs::create_dir_all(dir).map_err(|_| (11, 0))?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("1"))
            .map_err(|_| (11, 0))?;
        lock.try_lock().map_err(|_| (19, 0))?;
        if hash(&snapshot(dir)?) != self.revision {
            return Err((19, 0));
        }
        let data = bank.snapshot();
        let tmp = dir.join(format!("2.{}", std::process::id()));
        let mut f = File::create_new(&tmp).map_err(|_| (11, 0))?;
        if f.write_all(&serde_json::to_vec(&data).unwrap())
            .and_then(|_| f.sync_all())
            .and_then(|_| fs::rename(&tmp, dir.join("0")))
            .is_err()
        {
            let _ = fs::remove_file(tmp);
            return Err((11, 0));
        }
        self.revision = hash(&data);
        Ok(())
    }
}
