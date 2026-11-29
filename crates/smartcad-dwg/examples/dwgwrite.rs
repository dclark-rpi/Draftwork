//! Converts a DXF (or DWG) file to an AutoCAD 2000 DWG with the native writer
//! (AutoCAD 2004 when `SMARTCAD_DWG_2004` is set).
//!
//! ```sh
//! cargo run -p smartcad-dwg --example dwgwrite -- drawing.dxf out.dwg [internal.dxf]
//! ```

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("input path");
    let out = args.next().expect("output DWG path");
    let doc = if input.to_lowercase().ends_with(".dwg") {
        smartcad_dwg::read_file(&input).expect("read DWG").0
    } else {
        smartcad_dxf::read_file(&input).expect("read DXF").0
    };
    let bytes = if std::env::var_os("SMARTCAD_DWG_2004").is_some() {
        smartcad_dwg::native::write::write_r2004(&doc)
    } else {
        smartcad_dwg::native::write::write_r2000(&doc)
    }
    .expect("native writer");
    std::fs::write(&out, &bytes).expect("write");
    println!("{out}: {} bytes", bytes.len());
    if let Some(dxf) = args.next() {
        std::fs::write(dxf, smartcad_dxf::write_string(&doc)).expect("write DXF");
    }
}
