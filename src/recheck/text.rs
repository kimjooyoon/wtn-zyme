enum Test<'a> {
    Has(&'a str),
    Lacks(&'a str),
    Starts(&'a str),
    Ends(&'a str),
    Count(&'a str, &'a str, u64),
}

struct Clause<'a> {
    each: bool,
    test: Test<'a>,
}

impl<'a> Clause<'a> {
    fn parse(source: &'a str) -> Option<Self> {
        let source = source.trim();
        let line = source.strip_prefix("each ");
        let rule = line.unwrap_or(source).trim();
        let (name, args) = rule.split_at(rule.find([' ', '<', '=', '>'])?);
        let value = args.trim();
        if value.is_empty() {
            return None;
        }
        let test = match name {
            "bytes" | "words" | "lines" => {
                let (op, n) = value.split_at(value.find(|c| !"<>=".contains(c))?);
                if !matches!(op, "=" | "<=" | ">=") {
                    return None;
                }
                Test::Count(name, op, n.trim().parse().ok()?)
            }
            _ if !args.starts_with(' ') => return None,
            "has" => Test::Has(value),
            "lacks" => Test::Lacks(value),
            "starts" => Test::Starts(value),
            "ends" => Test::Ends(value),
            _ => return None,
        };
        Some(Self {
            each: line.is_some(),
            test,
        })
    }

    fn matches(&self, text: &str) -> bool {
        let check = |s: &str| match self.test {
            Test::Has(t) => s.contains(t),
            Test::Lacks(t) => !s.contains(t),
            Test::Starts(t) => s.starts_with(t),
            Test::Ends(t) => s.trim_end().ends_with(t),
            Test::Count(name, op, n) => {
                let count = match name {
                    "bytes" => s.len(),
                    "words" => s.split_whitespace().count(),
                    _ => s.lines().count(),
                } as u64;
                match op {
                    ">=" => count >= n,
                    "<=" => count <= n,
                    _ => count == n,
                }
            }
        };
        if self.each {
            text.lines().all(check)
        } else {
            check(text)
        }
    }
}

fn visible(c: char) -> bool {
    !c.is_control()
        && !c.is_whitespace()
        && !matches!(c as u32,
            0xad | 0x34f | 0x61c | 0x115f..=0x1160 | 0x17b4..=0x17b5 |
            0x180b..=0x180f | 0x200b..=0x200f | 0x202a..=0x202e |
            0x2060..=0x206f | 0x2800 | 0x3164 | 0xfe00..=0xfe0f |
            0xfeff | 0xffa0 | 0xe0000..=0xe0fff
        )
}

pub(super) fn validate(rules: &str) -> Option<usize> {
    if rules
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return None;
    }
    rules
        .split(';')
        .try_fold(0, |n, r| Clause::parse(r).map(|_| n + 1))
}

pub(super) fn accepts(rules: &str, source: &str) -> bool {
    source.chars().any(visible)
        && rules
            .split(';')
            .all(|r| Clause::parse(r).is_some_and(|c| c.matches(source)))
}
