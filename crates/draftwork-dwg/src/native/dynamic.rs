// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! The parameters and the actions of the dynamic blocks (ACAD_EVALUATION_GRAPH).

use super::Ver;
use super::bits::{Bits, Eof, R};
use super::objects::string_stream;
use draftwork_core::dynamic::{Act, Action, Kind, Param};
use draftwork_core::geom::Point2;

/// Reader of an object: data, texts and handles.
struct Rd<'a> {
    d: Bits<'a>,
    s: Bits<'a>,
    ver: Ver,
    handles: std::vec::IntoIter<u64>,
    /// Where the texts start (the data end there).
    end: usize,
}

impl Rd<'_> {
    fn text(&mut self) -> R<String> {
        if self.ver >= Ver::R2007 { self.s.tu() } else { self.d.t8() }
    }

    fn count(&mut self) -> R<usize> {
        let n = self.d.bl()?;
        if (0..1 << 16).contains(&n) { Ok(n as usize) } else { Err(Eof) }
    }

    fn pt(&mut self) -> R<Point2> {
        let p = self.d.bd3()?;
        Ok(Point2::new(p[0], p[1]))
    }

    /// A value of another node: its number and its name.
    fn link(&mut self) -> R<(i32, String)> {
        Ok((self.d.bl()? as i32, self.text()?))
    }

    fn links(&mut self, n: usize) -> R<Vec<(i32, String)>> {
        (0..n).map(|_| self.link()).collect()
    }

    fn handles(&mut self, n: usize) -> R<Vec<u64>> {
        let v: Vec<u64> = self.handles.by_ref().take(n).collect();
        if v.len() == n { Ok(v) } else { Err(Eof) }
    }

    /// The node, after the head common to all the objects.
    fn head(&mut self) -> R<i32> {
        self.d.bl()?; // reactors
        if self.ver >= Ver::R2004 {
            self.d.b()?;
        }
        if self.ver >= Ver::R2013 {
            self.d.b()?;
        }
        // The expression: parent, version, value.
        self.d.bl()?;
        self.d.bl()?;
        self.d.bl()?;
        match self.d.bs()? {
            40 => drop(self.d.bd()?),
            10 | 11 => {
                self.d.rd()?;
                self.d.rd()?;
            }
            1 => drop(self.text()?),
            90 => drop(self.d.bl()?),
            70 => drop(self.d.bs()?),
            _ => {}
        }
        let node = self.d.bl()? as i32;
        // The element.
        self.text()?;
        self.d.bl()?;
        self.d.bl()?;
        self.d.bl()?;
        Ok(node)
    }

    fn parameter(&mut self) -> R<Param> {
        let node = self.head()?;
        let shown = self.d.b()?;
        self.d.b()?;
        Ok(Param { node, shown, ..Default::default() })
    }

    /// A parameter with one point.
    fn one(&mut self) -> R<Param> {
        let mut p = self.parameter()?;
        p.base = self.pt()?;
        p.end = p.base;
        for _ in 0..2 {
            let n = self.count()?;
            self.links(n)?;
        }
        self.d.bl()?; // its grip
        Ok(p)
    }

    /// A parameter with two points.
    fn two(&mut self) -> R<Param> {
        let mut p = self.parameter()?;
        p.base = self.pt()?;
        p.end = self.pt()?;
        for _ in 0..4 {
            let n = self.count()?;
            self.links(n)?;
        }
        for _ in 0..4 {
            self.d.bl()?; // its grips
        }
        p.middle = self.d.bs()? != 0;
        Ok(p)
    }

    /// The values a parameter may have.
    fn values(&mut self, p: &mut Param) -> R<()> {
        p.limits = self.d.bl()? as u32;
        p.min = self.d.bd()?;
        p.max = self.d.bd()?;
        p.step = self.d.bd()?;
        for _ in 0..self.d.bs()?.max(0) {
            p.list.push(self.d.bd()?);
        }
        Ok(())
    }

    fn action(&mut self) -> R<Action> {
        let node = self.head()?;
        self.d.bd3()?;
        let n = self.count()?;
        let objects = self.handles(n)?;
        for _ in 0..self.count()? {
            self.d.bl()?; // the nodes it goes with
        }
        Ok(Action { node, objects, param: -1, act: Act::Flip })
    }

    fn with_base(&mut self) -> R<(Action, Point2)> {
        let mut a = self.action()?;
        let offset = self.pt()?;
        let links = self.links(2)?;
        self.d.b()?;
        let base = self.pt()?;
        a.param = links[0].0;
        let _ = offset;
        Ok((a, base))
    }

    /// Everything was read, and nothing else.
    fn done<T>(&self, v: T) -> R<T> {
        if self.d.pos == self.end { Ok(v) } else { Err(Eof) }
    }
}

pub enum Node {
    Param(Param),
    Action(Action),
}

/// A parameter or an action; those of other kinds have only their node. `handles`: those
/// after the common ones.
pub fn read(ver: Ver, class: &str, body: &[u8], from: usize, end: usize, handles: Vec<u64>) -> Option<Node> {
    let s = string_stream(body, ver, end);
    let data_end = if ver < Ver::R2007 {
        end
    } else if s.pos < s.end {
        s.pos
    } else {
        end - 1
    };
    let rd = || Rd { d: Bits::at(body, ver, from, end), s: string_stream(body, ver, end), ver, handles: handles.clone().into_iter(), end: data_end };
    let mut o = rd();
    match one(&mut o, class) {
        Ok(n) => Some(n),
        Err(_) => {
            let node = rd().head().ok()?;
            Some(if class.ends_with("ACTION") {
                Node::Action(Action { node, objects: vec![], param: -1, act: Act::Other })
            } else {
                Node::Param(Param { node, ..Default::default() })
            })
        }
    }
}

fn one(o: &mut Rd, class: &str) -> R<Node> {
    let n = match class {
        "BLOCKLINEARPARAMETER" => {
            let mut p = o.two()?;
            p.name = o.text()?;
            o.text()?;
            o.d.bd()?;
            o.values(&mut p)?;
            p.kind = Kind::Linear;
            Node::Param(p)
        }
        "BLOCKROTATIONPARAMETER" => {
            let mut p = o.two()?;
            p.name = o.text()?;
            o.text()?;
            p.origin = o.pt()?;
            o.d.bd()?;
            o.values(&mut p)?;
            p.kind = Kind::Rotation;
            Node::Param(p)
        }
        "BLOCKFLIPPARAMETER" => {
            let mut p = o.two()?;
            p.name = o.text()?;
            o.text()?;
            p.states = [o.text()?, o.text()?];
            p.origin = o.pt()?;
            o.link()?;
            p.kind = Kind::Flip;
            Node::Param(p)
        }
        "BLOCKALIGNMENTPARAMETER" => {
            let mut p = o.two()?;
            o.d.b()?;
            p.kind = Kind::Alignment;
            Node::Param(p)
        }
        "BLOCKPOINTPARAMETER" => {
            let mut p = o.one()?;
            p.name = o.text()?;
            o.text()?;
            o.d.bd3()?;
            p.kind = Kind::Point;
            Node::Param(p)
        }
        "BLOCKMOVEACTION" => {
            let mut a = o.action()?;
            let links = o.links(2)?;
            let (times, turn) = (o.d.bd()?, o.d.bd()?);
            o.d.rc()?;
            a.param = links[0].0;
            a.act = if links[0].1.starts_with("Base") { Act::Base } else { Act::Move { times, turn } };
            Node::Action(a)
        }
        "BLOCKSTRETCHACTION" => {
            let mut a = o.action()?;
            let links = o.links(2)?;
            for _ in 0..o.count()? {
                o.d.rd()?;
                o.d.rd()?;
            }
            let mut points = vec![];
            for _ in 0..o.count()? {
                let h = o.handles(1)?[0];
                let n = o.count()?;
                points.push((h, (0..n).map(|_| Ok(o.d.bl()? as usize)).collect::<R<Vec<usize>>>()?));
            }
            let mut params = vec![];
            for _ in 0..o.count()? {
                params.push(o.d.bl()? as i32);
                for _ in 0..o.count()? {
                    o.d.bl()?;
                }
            }
            let (times, turn) = (o.d.bd()?, o.d.bd()?);
            o.d.rc()?;
            a.param = links[0].0;
            a.act = if links[0].1.starts_with("Base") { Act::Base } else { Act::Stretch { points, params, times, turn } };
            Node::Action(a)
        }
        "BLOCKSCALEACTION" => {
            let (mut a, base) = o.with_base()?;
            let links = o.links(3)?;
            a.param = links[0].0;
            o.d.rc()?;
            a.act = Act::Scale { base };
            Node::Action(a)
        }
        "BLOCKROTATEACTION" => {
            let (mut a, base) = o.with_base()?;
            a.param = o.link()?.0;
            a.act = Act::Rotate { base };
            Node::Action(a)
        }
        "BLOCKFLIPACTION" => {
            let mut a = o.action()?;
            a.param = o.links(4)?[0].0;
            a.act = Act::Flip;
            Node::Action(a)
        }
        _ => return Err(Eof),
    };
    o.done(n)
}
