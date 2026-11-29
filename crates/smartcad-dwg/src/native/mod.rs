//! Native DWG reader (no external tools), written from the Open Design Alliance
//! "Open Design Specification for .dwg files".
//!
//! Pipeline: file container → sections (header, classes, object map, objects) →
//! decoded objects → an in-memory DXF that the DXF reader turns into a
//! [`Document`](smartcad_core::Document). Going through DXF reuses all the entity
//! conversion logic (OCS, blocks, layouts, dimensions...).
//!
//! The [`write`] module is the native writer of AutoCAD 2000 files.

pub mod bits;
pub mod container;
pub mod container2007;

/// DWG format version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ver {
    R2000,
    R2004,
    R2007,
    R2010,
    R2013,
    R2018,
}

impl Ver {
    pub fn from_magic(m: &[u8]) -> Option<Ver> {
        Some(match m.get(..6)? {
            b"AC1015" => Ver::R2000,
            b"AC1018" => Ver::R2004,
            b"AC1021" => Ver::R2007,
            b"AC1024" => Ver::R2010,
            b"AC1027" => Ver::R2013,
            b"AC1032" => Ver::R2018,
            _ => return None,
        })
    }
}

pub mod emit;
pub mod header;
pub mod objects;
pub mod write;

/// Decoding statistics.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub objects: usize,
    pub decoded: usize,
    pub unsupported: usize,
    pub failed: usize,
    /// Entity types that are not converted, with their count.
    pub skipped_entities: std::collections::BTreeMap<String, usize>,
}

/// Reads the data sections of the file container of version `ver`.
pub fn read_sections(
    data: &[u8],
    ver: Ver,
) -> Result<std::collections::HashMap<String, Vec<u8>>, String> {
    match ver {
        Ver::R2004 | Ver::R2010 | Ver::R2013 | Ver::R2018 => container::read_sections(data),
        Ver::R2007 => container2007::read_sections(data),
        Ver::R2000 => r2000_sections(data),
    }
}

/// R13-R2000 files have no container: the section locator records after the file
/// header give the address and size of each section, and the object map holds
/// absolute file addresses (the objects "section" is the whole file).
fn r2000_sections(data: &[u8]) -> Result<std::collections::HashMap<String, Vec<u8>>, String> {
    let rl = |p: usize| -> Result<usize, String> {
        data.get(p..p + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "truncated file header".to_string())
    };
    let count = rl(0x15)?;
    let mut out = std::collections::HashMap::new();
    for i in 0..count.min(16) {
        let p = 0x19 + i * 9;
        let number = *data.get(p).ok_or("truncated file header")?;
        let (addr, size) = (rl(p + 1)?, rl(p + 5)?);
        let name = match number {
            0 => "AcDb:Header",
            1 => "AcDb:Classes",
            2 => "AcDb:Handles",
            _ => continue,
        };
        let body = data.get(addr..addr + size).ok_or_else(|| format!("section {name} outside the file"))?;
        out.insert(name.to_string(), body.to_vec());
    }
    out.insert("AcDb:AcDbObjects".to_string(), data.to_vec());
    Ok(out)
}

/// Converts a DWG file image to DXF text.
pub fn to_dxf(data: &[u8]) -> Result<(String, Stats), String> {
    let ver = Ver::from_magic(data).ok_or("unsupported DWG version")?;
    let maint = *data.get(0x0B).unwrap_or(&0);
    let sections = read_sections(data, ver)?;
    let get = |n: &str| {
        sections
            .get(n)
            .map(|v| v.as_slice())
            .ok_or_else(|| format!("section {n} missing"))
    };
    let map = objects::object_map(get("AcDb:Handles")?, ver);
    let classes = objects::classes(get("AcDb:Classes")?, ver, maint);
    let dec = objects::Decoder {
        ver,
        data: get("AcDb:AcDbObjects")?,
        classes,
    };
    let mut stats = Stats {
        objects: map.len(),
        ..Default::default()
    };
    let mut objs = Vec::with_capacity(map.len());
    for (_, off) in map {
        match dec.decode(off) {
            Ok(Some(o)) => {
                stats.decoded += 1;
                objs.push(o);
            }
            Ok(None) => {
                stats.unsupported += 1;
                if let Some(name) = dec
                    .type_at(off)
                    .ok()
                    .and_then(|(t, _)| objects::skipped_entity_name(t, &dec.classes))
                {
                    *stats.skipped_entities.entry(name).or_default() += 1;
                }
            }
            Err(_) => stats.failed += 1,
        }
    }
    let version = String::from_utf8_lossy(&data[..6]).into_owned();
    let header = sections.get("AcDb:Header").map(|h| header::read(h, ver, maint)).unwrap_or_default();
    Ok((emit::to_dxf(&version, &header, &objs), stats))
}

/// Reads a DWG file into a document with the native reader.
pub fn read_document(
    data: &[u8],
) -> Result<(smartcad_core::Document, smartcad_dxf::ImportReport), String> {
    let (dxf, stats) = to_dxf(data)?;
    if stats.decoded == 0 {
        return Err("no object could be decoded".into());
    }
    let (mut doc, mut report) = smartcad_dxf::read_bytes(dxf.as_bytes()).map_err(|e| e.to_string())?;
    for (k, v) in stats.skipped_entities {
        *report.unsupported.entry(k).or_default() += v;
    }
    if stats.failed > 0 {
        log::warn!(
            "native DWG reader: {} of {} objects could not be decoded",
            stats.failed,
            stats.objects
        );
        *report
            .unsupported
            .entry(smartcad_i18n::t!("undecodable objects").to_string())
            .or_default() += stats.failed;
    }
    doc.dropped = report.unsupported.clone();
    Ok((doc, report))
}
