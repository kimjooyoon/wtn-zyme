use super::{Kernel, Value};
use crate::{
    crash::Replies,
    fdelta::Retired,
    findex::{Origins, Prefix},
};

pub(super) enum Stage {
    Empty,
    Log(usize, Replies),
    Names(usize, Prefix),
    Source(usize, Origins),
    Routes(usize, usize, Retired),
    Actions(usize, usize, crate::resume::Branch<String>),
}

impl Stage {
    pub(super) fn run(&mut self, k: &Kernel, ids: &[usize], args: &[&Value]) -> Option<Value> {
        macro_rules! single {
            ($case:ident,$ty:ident,$input:expr,$query:expr)=>{
                {
                    if !matches!(self,Self::$case(id,_) if *id==ids[0]){
                        *self=Self::Empty;
                        *self=Self::$case(ids[0],$ty::parse($input)?);
                    }
                    let Self::$case(_,state)=self else{return None};
                    state.query($query)
                }
            }
        }
        match (k.name, args) {
            ("crash_reply", [log, query]) => single!(Log, Replies, log, query),
            ("fx_prefix", [keys, query]) => single!(Names, Prefix, keys, query),
            ("fx_origin", [defs, query]) => single!(Source, Origins, defs, query),
            ("fd_retired", [live, retired, query]) => {
                if !matches!(self,Self::Routes(a,b,_) if (*a,*b)==(ids[0],ids[1])) {
                    *self = Self::Empty;
                    *self = Self::Routes(ids[0], ids[1], Retired::parse(live, retired)?);
                }
                let Self::Routes(_, _, state) = self else {
                    return None;
                };
                state.query(query)
            }
            ("resume_branch" | "resume_stop", [actions, attempts, grants]) => {
                if !matches!(self,Self::Actions(a,b,_) if (*a,*b)==(ids[0],ids[1])) {
                    *self = Self::Empty;
                    *self = Self::Actions(
                        ids[0],
                        ids[1],
                        crate::resume::Branch::parse(actions, attempts)?,
                    );
                }
                let Self::Actions(_, _, state) = self else {
                    return None;
                };
                state.query(grants, k.name == "resume_stop")
            }
            _ => k.preview(args),
        }
    }
}
