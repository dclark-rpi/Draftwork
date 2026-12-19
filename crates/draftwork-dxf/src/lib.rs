// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! # draftwork-dxf
//!
//! Native DXF reader and writer:
//! - ASCII and binary reading, versions R12 (AC1009) to R2018 (AC1032);
//! - UTF-8 / Windows-1252 decoding and `\U+XXXX` sequences;
//! - mirrored OCS handling (negative Z extrusion);
//! - writing in R2000 format (AC1015), readable by AutoCAD and every other CAD.

mod codes;
mod encoding;
mod keep;
mod reader;
mod writer;

pub use reader::{ImportReport, read_bytes, read_bytes_with};
pub use writer::{PolyVertices, Written, write_string, write_string_apart};

use draftwork_core::Document;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum DxfError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid DXF at line {line}: {msg}")]
    Parse { line: usize, msg: String },
    #[error("invalid DXF: {0}")]
    Format(String),
}

pub type Result<T> = std::result::Result<T, DxfError>;

/// Reads a DXF file.
pub fn read_file(path: impl AsRef<Path>) -> Result<(Document, ImportReport)> {
    let bytes = std::fs::read(path.as_ref())?;
    let (mut doc, report) = read_bytes(&bytes)?;
    doc.file_path = Some(path.as_ref().to_path_buf());
    Ok((doc, report))
}

/// Writes a DXF file (R2000).
pub fn write_file(doc: &Document, path: impl AsRef<Path>) -> Result<()> {
    let s = write_string(doc);
    std::fs::write(path, s.as_bytes())?;
    Ok(())
}
