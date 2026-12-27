use std::collections::BTreeMap;

pub const MAX: usize = 256;
pub const WIDTH: usize = 100;

pub struct Slots {
    pub first: Vec<u8>,
    pub order: Vec<u8>,
    pub uses: Vec<u16>,
}

pub fn compile<'a>(names: impl Iterator<Item = &'a str>) -> Result<Slots, usize> {
    let mut slots = BTreeMap::new();
    let mut first = Vec::new();
    let mut order = Vec::new();
    let mut uses = Vec::new();
    for (i, name) in names.enumerate() {
        if i >= MAX
            || name.is_empty()
            || name == "-"
            || name.len() > WIDTH
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        {
            return Err(i);
        }
        let slot = *slots.entry(name).or_insert_with(|| {
            let index = first.len() as u8;
            first.push(i as u8);
            uses.push(0);
            index
        });
        order.push(slot);
        uses[slot as usize] += 1;
    }
    if order.is_empty() {
        return Err(0);
    }
    Ok(Slots { first, order, uses })
}
