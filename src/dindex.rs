use crate::{R, Value, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod cursor;
mod page;
pub(crate) use page::retained;
use page::{Mode, Page};

const STAMP: &str = "host:[market,session,actor0,revision]";
const ORDERS: &str = "orders:[id,offset,lower_hex,visible]*";
const MODE: &str = "[hex|original,same_text:bool]";
const PRIOR: &str = "cursor:[position,token]|null";
const BUDGET: &str = "budget_bytes";
const MAX: usize = 256;

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:940, key:"delivery_index.source_slot_registry", name:"page_slots", fields:&[STAMP,ORDERS], tags:"page_slots pinned source registry origin token conflict", out:"[revision,slot_count,slots|null]", after:None },
    Step { id:941, key:"delivery_index.withheld_position_mask", name:"page_mask", fields:&[STAMP,ORDERS], tags:"page_mask denied alias withheld redacted order", out:"(id|null)*", after:Some(940) },
    Step { id:942, key:"delivery_index.visible_anchor_selection", name:"page_anchors", fields:&[STAMP,ORDERS,"same_text:bool"], tags:"page_anchors first visible literal source", out:"(local_first|null)*", after:Some(941) },
    Step { id:943, key:"delivery_index.escaped_item_sizer", name:"page_costs", fields:&[STAMP,ORDERS,MODE], tags:"page_costs escaped utf8 hex index json compact size", out:"[item_bytes,array_bytes]", after:Some(942) },
    Step { id:944, key:"delivery_index.alias_mode_selection", name:"page_mode", fields:&[STAMP,ORDERS,"hex|original"], tags:"page_mode same_text visible alias savings", out:"[same_text,array_bytes,saved]", after:Some(943) },
    Step { id:945, key:"delivery_index.prefix_page_solver", name:"page_prefix", fields:&[STAMP,ORDERS,MODE,PRIOR,BUDGET], tags:"page_prefix maximal fitting prefix compact items budget", out:"items bytes count next_index|hold", after:Some(944) },
    Step { id:946, key:"delivery_index.oversize_head_fallback", name:"page_fallback", fields:&["host_visible:bool","first_item_bytes",BUDGET,"required:1=body+2=claim+4=pin","options:[read|project,fields,bytes]*"], tags:"page_fallback oversize head keep fields read project", out:"[method,bytes]|hold", after:Some(945) },
    Step { id:947, key:"delivery_index.suffix_cursor_binding", name:"page_suffix", fields:&[STAMP,ORDERS,MODE,PRIOR,BUDGET,"accepted_count"], tags:"page_suffix cursor pin id order duplicate position", out:"[next_position,token]|null", after:Some(945) },
    Step { id:948, key:"delivery_index.missing_range_plan", name:"page_ranges", fields:&[STAMP,ORDERS,MODE,PRIOR,"cache:[position,host,id,offset,lower_hex]*"], tags:"page_ranges missing authorized cache holes local remap", out:"ranges:[start,end)* slots:read|cache|null", after:Some(947) },
    Step { id:949, key:"delivery_index.visible_row_materializer", name:"page_expand", fields:&[STAMP,ORDERS,MODE,PRIOR,"items:(literal|index|null)*"], tags:"page_expand ordered original bytes backward local references", out:"(lower_hex|null)*", after:Some(948) },
];

fn list(v: &Value, min: usize, max: usize) -> Option<&[Value]> {
    let a = v.as_array()?;
    (min..=max).contains(&a.len()).then_some(a)
}

fn number(v: &Value) -> Option<usize> {
    v.as_u64()
        .filter(|n| *n <= 1_000_000_000)
        .map(|n| n as usize)
}

fn budget(v: &Value) -> Option<usize> {
    number(v).filter(|n| (1..=1_048_576).contains(n))
}

fn fallback(
    visible: &Value,
    first: &Value,
    cap: &Value,
    required: &Value,
    offers: &Value,
) -> Option<Value> {
    let show = visible.as_bool()?;
    let cost = budget(first)? + 2;
    let limit = budget(cap)?;
    let mask = |v: &Value| number(v).filter(|m| *m <= 7 && *m & 1 != 0);
    let need = mask(required)?;
    let mut best = None;
    for offer in list(offers, 0, 8)? {
        let [method, flags, bytes] = offer.as_array()?.as_slice() else {
            return None;
        };
        let flags = mask(flags)?;
        let bytes = budget(bytes)?;
        let method = match method.as_str()? {
            "read" if flags == 1 => "read",
            "project" => "project",
            _ => return None,
        };
        if flags & need == need && bytes <= limit && best.is_none_or(|(n, _)| bytes < n) {
            best = Some((bytes, method));
        }
    }
    Some(if !show {
        json!({"hold":"withheld"})
    } else if cost <= limit {
        json!(["page", cost])
    } else if let Some((bytes, method)) = best {
        json!([method, bytes])
    } else {
        json!({"hold":"oversize_head"})
    })
}

fn preview(name: &str, params: &[&Value]) -> Option<Value> {
    if let ("page_fallback", [visible, first, cap, required, offers]) = (name, params) {
        return fallback(visible, first, cap, required, offers);
    }
    let [stamp, orders, rest @ ..] = params else {
        return None;
    };
    let page = Page::new(stamp, orders)?;
    match (name, rest) {
        ("page_slots", []) => Some(page.slots()),
        ("page_mask", []) => Some(page.mask()),
        ("page_anchors", [same]) => Some(json!(page.anchors(0, same.as_bool()?))),
        ("page_costs", [mode]) => page.costs(Mode::parse(mode)?),
        ("page_mode", [format]) => page.select(format),
        ("page_prefix", [mode, prior, cap]) => page.prefix(Mode::parse(mode)?, prior, budget(cap)?),
        ("page_suffix", [mode, prior, cap, count]) => {
            page.advance(Mode::parse(mode)?, prior, budget(cap)?, number(count)?)
        }
        ("page_ranges", [mode, prior, cache]) => page.missing(Mode::parse(mode)?, prior, cache),
        ("page_expand", [mode, prior, items]) => page.expand(Mode::parse(mode)?, prior, items),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
