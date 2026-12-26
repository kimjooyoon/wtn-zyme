struct Policy {
    spec: Value,
    prior: Value,
    reader: inspect::Policy,
    plan: wtn_zyme::Plan,
}

impl Policy {
    fn load() -> R<Self> {
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        let prior: Value = serde_json::from_slice(purchase::SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(purchase::SPEC)
            || prior["base"][1] != deals::hash(earn::SPEC)
        {
            return Err((31, 2));
        }
        earn::verify()?;
        let reader = inspect::Policy::load()?;
        let plan = policy(&spec, CODE, 12, 2)?;
        Ok(Self {
            spec,
            prior,
            reader,
            plan,
        })
    }

    fn rules<'a>(&'a self, actor: &'a str, by_reference: bool) -> R<Rules<'a>> {
        Ok(Rules {
            actor,
            spec: &self.spec,
            prior: &self.prior,
            reader: &self.reader,
            kernel: self.plan.kernel()?,
            by_reference,
            scope: None,
        })
    }
}

pub(super) fn run(mut frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    enum Source<'a> {
        Full(Request<'a>),
        Stored(span::Span<'a>, std::fs::File),
    }
    let grant = (frame.version == 26)
        .then(|| approved::Approval::decode(&mut frame.data))
        .transpose()?;
    let stored = frame.version == 23 || grant.as_ref().is_some_and(|g| g.stored);
    let mut scope;
    let source = if stored {
        let reference = span::Span::decode(&frame)?;
        scope = Scope::open(true)?;
        Source::Stored(reference, scope.bound.as_ref().ok_or((18, 0))?.records()?)
    } else {
        let query = Request::decode(frame.data, frame.n)?;
        scope = Scope::open(true)?;
        Source::Full(query)
    };
    let policy = Policy::load()?;
    scope.paired(&frame.versions, |_, db| {
        let rows;
        let expanded;
        let request = match &source {
            Source::Full(request) => request,
            Source::Stored(reference, file) => {
                rows = reference.load(file, db)?;
                expanded = reference.request(&rows)?;
                &expanded
            }
        };
        let mut rules = policy.rules(actor, stored)?;
        let extra = if let Some(grant) = &grant {
            rules.scope = Some((&grant.domain, &grant.binding));
            grant.extra
        } else {
            0
        };
        let (reply, status) = request.evaluate(db, &frame.versions[1], rules)?;
        if extra != 0 && status >= 2 {
            return Err((18, 0));
        }
        follow::sequence::batch(reply, request.first, frame.n, request.mode, extra)
    })
}
