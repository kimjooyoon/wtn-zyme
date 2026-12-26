struct Catalog {
    jobs: Vec<packed::Job>,
    index: Value,
    bundles: Vec<Value>,
}

impl Catalog {
    fn load() -> R<Self> {
        let mut bank = Bank::standard()?;
        let parse = |s| serde_json::from_str::<Vec<Value>>(s).map_err(|_| (27, 0));
        for def in parse(include_str!("../../ecosystem/modules.json"))? {
            bank.insert(def)?;
        }
        let protocol: Value = serde_json::from_str(include_str!("../../ecosystem/protocol.json"))
            .map_err(|_| (27, 0))?;
        let mut index = vec![];
        let mut bundles = vec![];
        let mut jobs = vec![];
        for (i, job) in parse(include_str!("../../ecosystem/jobs.json"))?
            .iter()
            .enumerate()
        {
            let bundle = bank.pack(job)?;
            let (_, p) = bank.verify(&bundle[1], &bundle[2])?;
            let sig = &protocol["numeric"][i];
            if sig[0] != i
                || sig[2].as_array().map(Vec::len) != Some(p.plan.arity())
                || sig[3].as_array().map(Vec::len) != Some(p.plan.graph.roots.len())
            {
                return Err((27, i));
            }
            index.push(json!([
                i,
                bundle[1],
                p.plan.arity(),
                p.plan.reads(),
                p.plan.effects(),
                sig
            ]));
            jobs.push(packed::Job::new(i, p.plan, &sig[4])?);
            bundles.push(bundle);
        }
        Ok(Self {
            index: json!([28, index, protocol["domains"]]),
            bundles,
            jobs,
        })
    }

    fn get() -> R<&'static Self> {
        static CATALOG: std::sync::OnceLock<R<Catalog>> = std::sync::OnceLock::new();
        CATALOG.get_or_init(Self::load).as_ref().map_err(|e| *e)
    }
}
