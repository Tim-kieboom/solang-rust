//! Shared test harness: a minimal "parser" that is only a cursor and a depth guard.

use ast::Fault;
use tokenizer::Cursor;
use utils::{collections::shared_str::SharedStrFactory, span::FileId};

use crate::{Depth, HasCursor};

pub struct Host<'src, 'a> {
    pub cur: Cursor<'src, 'a, Fault>,
    pub depth: Depth,
}

impl<'src, 'a> HasCursor<'src, 'a> for Host<'src, 'a> {
    fn cursor(&mut self) -> &mut Cursor<'src, 'a, Fault> {
        &mut self.cur
    }

    fn depth(&mut self) -> &mut Depth {
        &mut self.depth
    }
}

/// Result of [`run`]: what the production returned, the faults it recorded, the tokens it left.
pub struct Run<R> {
    pub result: R,
    pub faults: Vec<Fault>,
    pub left: String,
}

pub fn run<R>(src: &str, f: impl FnOnce(&mut Host) -> R) -> Run<R> {
    let mut factory = SharedStrFactory::new();
    let mut faults: Vec<Fault> = vec![];
    let (result, left) = {
        let cur = Cursor::new(src.as_bytes(), FileId::ERROR, &mut factory, &mut faults);
        let mut host = Host {
            cur,
            depth: Depth::new(),
        };
        let result = f(&mut host);
        let mut left = vec![];
        while !host.cur.at_endfile() {
            left.push(host.cur.bump().kind.to_string());
        }
        (result, left.join(" "))
    };

    Run {
        result,
        faults,
        left,
    }
}
