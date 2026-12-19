// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! What a DWG file has that the program does not read: kept as it is in the file, to be
//! written back when the drawing is saved in the same version.

use std::collections::{HashMap, HashSet};

/// An object kept as it is: the bits of its data, and its handles apart (they change
/// when the drawing is written).
#[derive(Clone, Debug)]
pub struct Opaque {
    pub typ: u16,
    pub entity: bool,
    /// Extended data: application and bytes.
    pub eed: Vec<(String, Vec<u8>)>,
    /// Data from the end of the extended data to the handles, left aligned.
    pub data: Vec<u8>,
    pub bits: usize,
    /// Tables: where their insertion point is in the data, in bits.
    pub place: Option<(usize, usize)>,
    /// Reference code and absolute handle.
    pub handles: Vec<(u8, u64)>,
}

/// A class of objects, as the file defines it.
#[derive(Clone, Debug)]
pub struct ClassDef {
    pub dxf: String,
    pub cpp: String,
    pub app: String,
    pub flags: i64,
    pub zombie: bool,
    pub entity: bool,
    pub version: i64,
    pub maintenance: i64,
}

/// Table a named object belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableKind {
    Layer,
    Linetype,
    TextStyle,
    DimStyle,
    Block,
}

#[derive(Clone, Debug, Default)]
pub struct Preserved {
    /// Version of the file ("AC1032").
    pub version: String,
    pub objects: HashMap<u64, Opaque>,
    /// Entities that are read, to be copied when nothing touched them.
    pub read: HashMap<u64, Opaque>,
    /// The tables as they were read: one that was only moved is still copied.
    pub tables_read: HashMap<u64, crate::entity::Entity>,
    pub classes: HashMap<u16, ClassDef>,
    /// Extension dictionaries of the objects that are read.
    pub dictionaries: HashMap<u64, u64>,
    /// Reactors of the objects that are read.
    pub reactors: HashMap<u64, Vec<u64>>,
    /// Extended data of the objects that are read.
    pub eed: HashMap<u64, Vec<(String, Vec<u8>)>>,
    /// Visibility parameters, by the block they are of.
    pub visibility: HashMap<u64, crate::dynamic::Visibility>,
    /// Parameters and actions, by the block they are of.
    pub graphs: HashMap<u64, crate::dynamic::Graph>,
    /// What is known of the references to dynamic blocks.
    pub representations: HashMap<u64, crate::dynamic::Representation>,
    /// Table entries by handle.
    pub tables: HashMap<u64, (TableKind, String)>,
    /// The named object dictionary.
    pub root_handle: u64,
    /// Its entries.
    pub root: Vec<(String, u64)>,
    /// Entities not read, by block record.
    pub entities: HashMap<u64, Vec<u64>>,
    /// Draw order tables: entity → the handle that gives its place, by block record.
    pub order: HashMap<u64, HashMap<u64, u64>>,
    /// Names, in `Document::dropped`, of what comes back.
    pub kept: HashSet<String>,
}

/// A DXF record kept as it is: its type and its group codes, with the handles of the
/// file it comes from.
#[derive(Clone, Debug, Default)]
pub struct DxfRecord {
    pub kind: String,
    pub pairs: Vec<(i32, String)>,
}

impl DxfRecord {
    /// First value of a group code.
    pub fn get(&self, code: i32) -> Option<&str> {
        self.pairs.iter().find(|p| p.0 == code).map(|p| p.1.as_str())
    }

    /// Its own handle (code 5, 105 for dimension styles).
    pub fn handle(&self) -> u64 {
        let code = if self.kind == "DIMSTYLE" { 105 } else { 5 };
        self.get(code).and_then(|h| u64::from_str_radix(h.trim(), 16).ok()).unwrap_or(0)
    }
}

/// What an object kept from a DXF file hangs from: written only when that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// The named object dictionary.
    Root,
    /// An object that is read (an entity, a table or a table entry), by its handle.
    Read(u64),
    /// An entity kept, by its handle.
    Kept(u64),
}

/// What a DXF file has that the program does not read, kept to be written back when the
/// drawing is saved in DXF. Handles are those of the file.
#[derive(Clone, Debug, Default)]
pub struct DxfKept {
    /// Version of the file ("AC1032").
    pub version: String,
    /// Entities not read; their owner (code 330) is their block record.
    pub entities: Vec<DxfRecord>,
    /// The vertices or attributes (and their end) of the entities kept, by handle.
    pub followers: HashMap<u64, Vec<DxfRecord>>,
    /// Objects not read, with what they hang from.
    pub objects: Vec<(Anchor, DxfRecord)>,
    /// Classes of what is kept.
    pub classes: Vec<DxfRecord>,
    /// Registered applications of the file.
    pub apps: Vec<String>,
    /// Sections the program does not read (ACDSDATA), whole.
    pub sections: Vec<(String, Vec<DxfRecord>)>,
    /// The named object dictionary and its entries that are kept.
    pub root_handle: u64,
    pub root: Vec<(String, u64)>,
    /// Table entries and tables by handle: kind ("LAYER", "TABLE" for a table) and name.
    pub names: HashMap<u64, (String, String)>,
    /// Extension dictionaries of the objects that are read.
    pub dictionaries: HashMap<u64, u64>,
    /// Kept objects that react to the objects that are read.
    pub reactors: HashMap<u64, Vec<u64>>,
    /// Extended data of the entities that are read: code and value from the first 1001.
    pub xdata: HashMap<u64, Vec<(i32, String)>>,
    /// Names, in `Document::dropped`, of what comes back.
    pub kept: HashSet<String>,
}
