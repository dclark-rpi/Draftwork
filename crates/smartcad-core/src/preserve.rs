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
