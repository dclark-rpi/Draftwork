//! MULTILEADER and ACAD_TABLE in the native reader. The files of `tests/data` were
//! made with AutoCAD: two multileaders ("Hello leader" from 10,10 to 40,30 and
//! "Second") and a 3 x 2 table at 100,0 whose cells read "Cell 1", "Cell 2"...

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

fn check(name: &str) {
    let doc = read(name);
    let inserts: Vec<_> = doc
        .entities()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some((i.block.clone(), i.insert, e.layer.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(inserts.len(), 3, "{name}: {inserts:?}");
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
    // Table: the insert of its "*T" block, at the table position, with the cells.
    let (table, at, _) = inserts.iter().find(|(b, ..)| texts(&doc, b).iter().any(|t| t.contains("Cell"))).unwrap_or_else(|| panic!("{name}: no table"));
    assert_eq!((at.x, at.y), (100.0, 0.0), "{name}");
    assert_eq!(texts(&doc, table).len(), 10, "{name}: {:?}", texts(&doc, table));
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
