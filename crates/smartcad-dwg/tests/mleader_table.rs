//! MULTILEADER and ACAD_TABLE in the native reader. The files of `tests/data` were
//! made with AutoCAD: two multileaders ("Hello leader" from 10,10 to 40,30 and
//! "Second") and a 3 x 2 table at 100,0 whose cells read "Cell 1", "Cell 2"...
//! (title row merged, so "Cell 2" and "Cell 3" are hidden).

use smartcad_core::{Document, EntityKind};

fn read(name: &str) -> Document {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    let data = std::fs::read(&path).unwrap();
    let (_, stats) = smartcad_dwg::native::to_dxf(&data).unwrap();
    assert_eq!(stats.failed, 0, "{name}: {stats:?}");
    assert!(stats.skipped_entities.is_empty(), "{name}: {stats:?}");
    smartcad_dwg::native::read_document(&data).unwrap().0
}

/// Texts of the MTEXT entities of a block.
fn texts(doc: &Document, block: &str) -> Vec<String> {
    doc.block(block)
        .map(|b| {
            b.entities
                .iter()
                .filter_map(|e| match &e.kind {
                    EntityKind::MText(m) => Some(m.value.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn tables(doc: &Document) -> Vec<smartcad_core::Table> {
    doc.entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// The AutoCAD table, read as an editable table: merged title row, a header
/// row and two data rows of three columns.
fn check_table(t: &smartcad_core::Table, name: &str, scale: f64, rotation: f64) {
    assert!((t.insert.x - 100.0).abs() < 1e-9 && t.insert.y.abs() < 1e-9, "{name}: {:?}", t.insert);
    assert!((t.rotation - rotation).abs() < 1e-9, "{name}: {}", t.rotation);
    assert!(t.title, "{name}");
    assert_eq!((t.rows(), t.cols()), (4, 3), "{name}");
    assert!(t.col_widths.iter().all(|w| (w - 2.5 * scale).abs() < 1e-9), "{name}: {:?}", t.col_widths);
    assert!((t.text_height - 0.18 * scale).abs() < 1e-9, "{name}");
    assert_eq!(t.cell(0, 0), "Cell 1");
    let rows: Vec<Vec<&str>> = (1..4).map(|r| (0..3).map(|c| t.cell(r, c)).collect()).collect();
    assert_eq!(rows, [["Cell 4", "Cell 5", "Cell 6"], ["Cell 7", "Cell 8", "Cell 9"], ["Cell 10", "Cell 11", "Cell 12"]], "{name}");
}

fn check(name: &str) {
    let doc = read(name);
    let inserts: Vec<_> = doc
        .entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some((i.block.clone(), i.insert, e.layer.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(inserts.len(), 2, "{name}: {inserts:?}");
    assert!(inserts.iter().all(|(_, _, layer)| layer == "0"), "{name}: {inserts:?}");
    // Multileaders: one block each, with the leader polyline and the text.
    let leader = inserts.iter().find(|(b, ..)| texts(&doc, b).iter().any(|t| t.contains("Hello leader")));
    let (block, ..) = leader.unwrap_or_else(|| panic!("{name}: no multileader text"));
    let polyline = doc.block(block).unwrap().entities.iter().find_map(|e| match &e.kind {
        EntityKind::Polyline(p) => Some(p.vertices.iter().map(|v| (v.pos.x, v.pos.y)).collect::<Vec<_>>()),
        _ => None,
    });
    assert_eq!(polyline, Some(vec![(10.0, 10.0), (40.0, 30.0)]), "{name}");
    assert!(inserts.iter().any(|(b, ..)| texts(&doc, b).iter().any(|t| t.contains("Second"))), "{name}");
    let t = tables(&doc);
    assert_eq!(t.len(), 1, "{name}");
    check_table(&t[0], name, 1.0, 0.0);
    // The "*T" block of the table is no longer needed.
    assert!(!doc.blocks().any(|b| b.name.starts_with("*T")), "{name}");
}

/// The same table rotated by 30 degrees and scaled by 2 in AutoCAD (which
/// transforms the drawing of the block, not the insert).
#[test]
fn rotated_and_scaled() {
    let doc = read("table_rotated_2018.dwg");
    let t = tables(&doc);
    assert_eq!(t.len(), 1);
    check_table(&t[0], "table_rotated_2018.dwg", 2.0, 30f64.to_radians());
}

#[test]
fn r2000() {
    check("mleader_table_2000.dwg");
}

#[test]
fn r2007() {
    check("mleader_table_2007.dwg");
}

#[test]
fn r2018() {
    check("mleader_table_2018.dwg");
}
