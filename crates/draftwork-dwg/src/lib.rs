// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! # draftwork-dwg
//!
//! DWG support.
//!
//! **Reading** uses the [`native`] reader first (AutoCAD 2000 to 2018+ files,
//! no external tools). When it cannot read a file, the file is converted to DXF
//! with an external engine and read with `draftwork-dxf`.
//!
//! **Writing** uses the native writer ([`native::write`], AutoCAD 2000 files, no
//! external tools). A newer DWG version can be produced with an external engine,
//! when one is installed.
//!
//! External engines, in order of preference:
//! 1. **ODA File Converter** (free, Open Design Alliance);
//! 2. **LibreDWG** (`dwg2dxf` / `dxf2dwg` in PATH);
//! 3. **AutoCAD Core Console** (`accoreconsole.exe`, when AutoCAD is installed).
//!
//! New engines are added by implementing [`DwgBackend`].

pub mod native;

use draftwork_core::Document;
use draftwork_dxf::ImportReport;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum DwgError {
    #[error(
        "no DWG converter available. Install ODA File Converter \
         (free: https://www.opendesign.com/guestfiles/oda_file_converter) or LibreDWG"
    )]
    NoBackend,
    #[error("DWG conversion failed ({backend}): {msg}")]
    Conversion { backend: String, msg: String },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Dxf(#[from] draftwork_dxf::DxfError),
}

pub type Result<T> = std::result::Result<T, DwgError>;

/// DWG version used when saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DwgVersion {
    #[default]
    R2000,
    R2004,
    R2007,
    R2010,
    R2013,
    R2018,
}

impl DwgVersion {
    pub const ALL: [DwgVersion; 6] = [
        DwgVersion::R2000,
        DwgVersion::R2004,
        DwgVersion::R2007,
        DwgVersion::R2010,
        DwgVersion::R2013,
        DwgVersion::R2018,
    ];

    /// The version of a file, from its first six characters.
    pub fn of_file(magic: &str) -> Option<Self> {
        Some(match magic {
            "AC1015" => Self::R2000,
            "AC1018" => Self::R2004,
            "AC1021" => Self::R2007,
            "AC1024" => Self::R2010,
            "AC1027" => Self::R2013,
            "AC1032" => Self::R2018,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            DwgVersion::R2000 => "AutoCAD 2000",
            DwgVersion::R2004 => "AutoCAD 2004",
            DwgVersion::R2007 => "AutoCAD 2007",
            DwgVersion::R2010 => "AutoCAD 2010",
            DwgVersion::R2013 => "AutoCAD 2013",
            DwgVersion::R2018 => "AutoCAD 2018",
        }
    }

    fn year(self) -> &'static str {
        match self {
            DwgVersion::R2000 => "2000",
            DwgVersion::R2004 => "2004",
            DwgVersion::R2007 => "2007",
            DwgVersion::R2010 => "2010",
            DwgVersion::R2013 => "2013",
            DwgVersion::R2018 => "2018",
        }
    }
}

/// DWG ⇄ DXF conversion engine.
pub trait DwgBackend: Send + Sync {
    fn name(&self) -> &str;
    fn dwg_to_dxf(&self, dwg: &Path, dxf_out: &Path) -> Result<()>;
    fn dxf_to_dwg(&self, dxf: &Path, dwg_out: &Path, version: DwgVersion) -> Result<()>;
}

const TIMEOUT: Duration = Duration::from_secs(180);

fn run(backend: &str, mut cmd: Command) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    log::info!("{backend}: {cmd:?}");
    let mut child = cmd.spawn().map_err(|e| DwgError::Conversion {
        backend: backend.into(),
        msg: format!("could not start: {e}"),
    })?;
    let start = Instant::now();
    loop {
        if let Some(_status) = child.try_wait()? {
            // Some converters return unreliable exit codes: success is
            // checked by the existence of the produced file.
            return Ok(());
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            return Err(DwgError::Conversion { backend: backend.into(), msg: "timed out".into() });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ensure_output(backend: &str, path: &Path) -> Result<()> {
    match std::fs::metadata(path) {
        Ok(m) if m.len() > 0 => Ok(()),
        _ => Err(DwgError::Conversion {
            backend: backend.into(),
            msg: "the converter produced no file".into(),
        }),
    }
}

// ------------------------------------------------------------------ ODA

pub struct OdaConverter {
    exe: PathBuf,
}

impl OdaConverter {
    pub fn find() -> Option<Self> {
        let roots = [r"C:\Program Files\ODA", r"C:\Program Files (x86)\ODA"];
        for root in roots {
            let Ok(dirs) = std::fs::read_dir(root) else { continue };
            let mut found: Vec<PathBuf> = dirs
                .flatten()
                .map(|d| d.path().join("ODAFileConverter.exe"))
                .filter(|p| p.exists())
                .collect();
            found.sort();
            if let Some(exe) = found.pop() {
                return Some(Self { exe });
            }
        }
        which("ODAFileConverter").map(|exe| Self { exe })
    }

    fn convert(&self, input: &Path, out: &Path, version: &str, kind: &str) -> Result<()> {
        let in_dir = tempfile::tempdir()?;
        let out_dir = tempfile::tempdir()?;
        let fname = input.file_name().unwrap_or_default();
        std::fs::copy(input, in_dir.path().join(fname))?;
        let mut cmd = Command::new(&self.exe);
        cmd.arg(in_dir.path()).arg(out_dir.path()).arg(version).arg(kind).arg("0").arg("1");
        run(self.name(), cmd)?;
        let ext = if kind == "DXF" { "dxf" } else { "dwg" };
        let produced = std::fs::read_dir(out_dir.path())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
            .ok_or_else(|| DwgError::Conversion {
                backend: self.name().into(),
                msg: "no file produced".into(),
            })?;
        std::fs::copy(produced, out)?;
        ensure_output(self.name(), out)
    }
}

impl DwgBackend for OdaConverter {
    fn name(&self) -> &str {
        "ODA File Converter"
    }
    fn dwg_to_dxf(&self, dwg: &Path, dxf_out: &Path) -> Result<()> {
        self.convert(dwg, dxf_out, "ACAD2018", "DXF")
    }
    fn dxf_to_dwg(&self, dxf: &Path, dwg_out: &Path, version: DwgVersion) -> Result<()> {
        self.convert(dxf, dwg_out, &format!("ACAD{}", version.year()), "DWG")
    }
}

// ------------------------------------------------------------------ LibreDWG

pub struct LibreDwg {
    dwg2dxf: PathBuf,
    dxf2dwg: Option<PathBuf>,
}

impl LibreDwg {
    pub fn find() -> Option<Self> {
        Some(Self { dwg2dxf: which("dwg2dxf")?, dxf2dwg: which("dxf2dwg") })
    }
}

impl DwgBackend for LibreDwg {
    fn name(&self) -> &str {
        "LibreDWG"
    }
    fn dwg_to_dxf(&self, dwg: &Path, dxf_out: &Path) -> Result<()> {
        let mut cmd = Command::new(&self.dwg2dxf);
        cmd.arg("-y").arg("-o").arg(dxf_out).arg(dwg);
        run(self.name(), cmd)?;
        ensure_output(self.name(), dxf_out)
    }
    fn dxf_to_dwg(&self, dxf: &Path, dwg_out: &Path, _version: DwgVersion) -> Result<()> {
        let exe = self.dxf2dwg.as_ref().ok_or_else(|| DwgError::Conversion {
            backend: self.name().into(),
            msg: "dxf2dwg not found".into(),
        })?;
        let mut cmd = Command::new(exe);
        cmd.arg("-y").arg("-o").arg(dwg_out).arg(dxf);
        run(self.name(), cmd)?;
        ensure_output(self.name(), dwg_out)
    }
}

// ------------------------------------------------------------------ AutoCAD Core Console

pub struct AutoCadConsole {
    exe: PathBuf,
}

impl AutoCadConsole {
    pub fn find() -> Option<Self> {
        let root = Path::new(r"C:\Program Files\Autodesk");
        let mut found: Vec<PathBuf> = std::fs::read_dir(root)
            .ok()?
            .flatten()
            .filter(|d| d.file_name().to_string_lossy().starts_with("AutoCAD"))
            .map(|d| d.path().join("accoreconsole.exe"))
            .filter(|p| p.exists())
            .collect();
        found.sort();
        found.pop().map(|exe| Self { exe })
    }

    fn run_script(&self, input: &Path, script: &str) -> Result<()> {
        let dir = tempfile::tempdir()?;
        let scr = dir.path().join("draftwork.scr");
        std::fs::write(&scr, script)?;
        let mut cmd = Command::new(&self.exe);
        cmd.arg("/i").arg(input).arg("/s").arg(&scr).arg("/l").arg("en-US");
        run(self.name(), cmd)
    }
}

fn scr_path(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

impl DwgBackend for AutoCadConsole {
    fn name(&self) -> &str {
        "AutoCAD Core Console"
    }
    fn dwg_to_dxf(&self, dwg: &Path, dxf_out: &Path) -> Result<()> {
        let script = format!(
            "(setvar \"FILEDIA\" 0)\n_.DXFOUT\n{}\n_V\n2018\n16\n_.QUIT\n_Y\n",
            scr_path(dxf_out)
        );
        self.run_script(dwg, &script)?;
        ensure_output(self.name(), dxf_out)
    }
    fn dxf_to_dwg(&self, dxf: &Path, dwg_out: &Path, version: DwgVersion) -> Result<()> {
        let script = format!(
            "(setvar \"FILEDIA\" 0)\n_.SAVEAS\n{}\n{}\n_.QUIT\n_Y\n",
            version.year(),
            scr_path(dwg_out)
        );
        self.run_script(dxf, &script)?;
        ensure_output(self.name(), dwg_out)
    }
}

// ------------------------------------------------------------------ API

fn which(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            exts.iter().map(|e| dir.join(format!("{name}{e}"))).find(|p| p.is_file())
        })
    })
}

/// Engines available on the system, in order of preference.
pub fn available_backends() -> Vec<Box<dyn DwgBackend>> {
    let mut v: Vec<Box<dyn DwgBackend>> = Vec::new();
    if let Some(b) = OdaConverter::find() {
        v.push(Box::new(b));
    }
    if let Some(b) = LibreDwg::find() {
        v.push(Box::new(b));
    }
    if let Some(b) = AutoCadConsole::find() {
        v.push(Box::new(b));
    }
    v
}

/// Name of the native reader, as returned by [`read_file`].
pub const NATIVE_READER: &str = "Draftwork";

/// Opens a DWG: native reader first, then the external converters. Also returns the
/// name of the engine used.
pub fn read_file(path: impl AsRef<Path>) -> Result<(Document, ImportReport, String)> {
    let path = path.as_ref();
    let data = std::fs::read(path)?;
    let native_err = match native::read_document(&data) {
        Ok((mut doc, report)) => {
            doc.file_path = Some(path.to_path_buf());
            return Ok((doc, report, NATIVE_READER.to_string()));
        }
        Err(e) => {
            log::warn!("native DWG reader: {e}");
            e
        }
    };
    let backends = available_backends();
    if backends.is_empty() {
        return Err(DwgError::Conversion { backend: NATIVE_READER.into(), msg: native_err });
    }
    let mut last_err = None;
    for b in backends {
        let dir = tempfile::tempdir()?;
        let dxf = dir.path().join("converted.dxf");
        match b.dwg_to_dxf(path, &dxf).and_then(|_| Ok(draftwork_dxf::read_file(&dxf)?)) {
            Ok((mut doc, report)) => {
                doc.file_path = Some(path.to_path_buf());
                return Ok((doc, report, b.name().to_string()));
            }
            Err(e) => {
                log::warn!("{}: {e}", b.name());
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or(DwgError::NoBackend))
}

/// The file of an external reference: its path, the same path from the folder of the
/// drawing, or its name in that folder (paths of other systems have backslashes).
pub fn xref_file(stored: &str, drawing: Option<&Path>) -> Option<PathBuf> {
    let stored = stored.trim();
    let slashes = stored.replace('\\', "/");
    let dir = drawing.and_then(Path::parent);
    let name = slashes.rsplit('/').next().filter(|n| !n.is_empty())?;
    let mut candidates = vec![PathBuf::from(stored), PathBuf::from(&slashes)];
    if let Some(d) = dir {
        candidates.extend([d.join(&slashes), d.join(name)]);
    }
    // A relative path is searched from the drawing only, never from the current folder.
    candidates.into_iter().find(|p| p.is_absolute() && p.is_file())
}

/// `file` as seen from `folder` (".\\plan.dwg", "..\\a\\plan.dwg"), as AutoCAD stores it;
/// `None` when they have nothing in common (another drive).
pub fn relative_path(file: &Path, folder: &Path) -> Option<String> {
    use std::path::Component;
    let parts = |p: &Path| p.components().filter(|c| !matches!(c, Component::CurDir)).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let same = |a: &str, b: &str| if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b };
    let (f, d) = (parts(file), parts(folder));
    let common = f.iter().zip(&d).take_while(|(a, b)| same(a, b)).count();
    if common == 0 || common >= f.len() || [&f, &d].iter().any(|v| v[common..].iter().any(|c| c == "..")) {
        return None;
    }
    let up = d.len() - common;
    let mut out = if up == 0 { ".\\".to_string() } else { "..\\".repeat(up) };
    out.push_str(&f[common..].join("\\"));
    Some(out)
}

/// Before `doc` is stored as `new`: the relative paths of its references that were
/// found, as seen from the new folder (absolute when there is none).
pub fn rebase_xrefs(doc: &mut Document, new: &Path) {
    let old = doc.file_path.clone();
    let (Some(from), Some(to)) = (old.as_deref().and_then(Path::parent), new.parent()) else { return };
    if from == to {
        return;
    }
    let modified = doc.modified;
    for name in doc.xrefs() {
        let Some(x) = doc.block(&name).and_then(|b| b.xref.clone()) else { continue };
        let p = x.path.replace('\\', "/");
        if Path::new(&x.path).is_absolute() || Path::new(&p).is_absolute() {
            continue;
        }
        let Some(file) = xref_file(&x.path, old.as_deref()).and_then(|f| f.canonicalize().ok()) else { continue };
        let dir = to.canonicalize().unwrap_or_else(|_| to.to_path_buf());
        let path = relative_path(&file, &dir).unwrap_or_else(|| file.to_string_lossy().trim_start_matches("\\\\?\\").to_string());
        doc.edit_xref(&name, |x| x.path = path);
    }
    doc.modified = modified;
}

/// Reads the drawings of the external references of `doc` (also nested ones); returns
/// those found and those missing. Neither the history nor the modified mark change.
pub fn load_xrefs(doc: &mut Document) -> (Vec<String>, Vec<String>) {
    let from = doc.file_path.clone().map(|p| p.canonicalize().unwrap_or(p));
    let mut open = from.iter().cloned().collect();
    load_nested(doc, &mut open)
}

fn load_nested(doc: &mut Document, open: &mut Vec<PathBuf>) -> (Vec<String>, Vec<String>) {
    let (mut found, mut missing) = (vec![], vec![]);
    let modified = doc.modified;
    for name in doc.xrefs() {
        let Some(x) = doc.block(&name).and_then(|b| b.xref.clone()) else { continue };
        if x.unloaded {
            continue;
        }
        let file = xref_file(&x.path, doc.file_path.as_deref()).map(|p| p.canonicalize().unwrap_or(p));
        // A drawing that refers to itself, even through others, is not followed.
        let file = file.filter(|f| !open.contains(f) && open.len() < 16);
        let read = file.and_then(|f| {
            let dwg = f.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
            let r = if dwg { read_file(&f).map(|r| r.0) } else { draftwork_dxf::read_file(&f).map(|r| r.0).map_err(Into::into) };
            r.inspect_err(|e| log::warn!("xref {}: {e}", f.display())).ok().map(|d| (f, d))
        });
        match read {
            Some((f, mut source)) => {
                open.push(f);
                load_nested(&mut source, open);
                open.pop();
                doc.fill_xref(&name, &source);
                found.push(name);
            }
            None => {
                doc.xref_missing(&name);
                missing.push(name);
            }
        }
    }
    doc.modified = modified;
    (found, missing)
}

/// What the drawing has that this DWG version cannot hold, and is written in a simpler
/// form (description → count). AutoCAD 2000 has no true colours (the nearest index
/// colour is written), no gradients (a solid fill) and no text backgrounds.
pub fn simplified(doc: &Document, version: DwgVersion) -> std::collections::BTreeMap<String, usize> {
    use draftwork_core::entity::EntityKind;
    use draftwork_core::Color;
    let mut out = std::collections::BTreeMap::new();
    if version != DwgVersion::R2000 {
        return out;
    }
    let (mut colors, mut gradients, mut backgrounds) = (0, 0, 0);
    let all = doc.entities().chain(doc.blocks().filter(|b| b.xref.is_none()).flat_map(|b| b.entities.iter()));
    for e in all {
        colors += matches!(e.color, Color::True(_)) as usize;
        match &e.kind {
            EntityKind::Hatch(h) => gradients += h.gradient.is_some() as usize,
            EntityKind::MText(m) => backgrounds += m.background.is_some() as usize,
            EntityKind::Insert(i) => colors += i.attributes.iter().filter(|a| a.props.as_ref().is_some_and(|p| matches!(p.color, Color::True(_)))).count(),
            _ => {}
        }
    }
    colors += doc.layers.iter().filter(|l| matches!(l.color, Color::True(_))).count();
    for (k, n) in [
        (draftwork_i18n::t!("true colors (nearest index color)"), colors),
        (draftwork_i18n::t!("gradients (solid fill)"), gradients),
        (draftwork_i18n::t!("text backgrounds (removed)"), backgrounds),
    ] {
        if n > 0 {
            out.insert(k.to_string(), n);
        }
    }
    out
}

/// Name of the native writer, as returned by [`write_file`].
pub const NATIVE_WRITER: &str = "Draftwork";

/// Writes the document with the native writer, in the requested version; AutoCAD
/// 2007 (which has a container of its own) is written as AutoCAD 2004.
pub fn write_native(doc: &Document, path: impl AsRef<Path>, version: DwgVersion) -> Result<DwgVersion> {
    let (ver, written) = match version {
        DwgVersion::R2000 => (native::Ver::R2000, DwgVersion::R2000),
        DwgVersion::R2004 | DwgVersion::R2007 => (native::Ver::R2004, DwgVersion::R2004),
        DwgVersion::R2010 => (native::Ver::R2010, DwgVersion::R2010),
        DwgVersion::R2013 => (native::Ver::R2013, DwgVersion::R2013),
        DwgVersion::R2018 => (native::Ver::R2018, DwgVersion::R2018),
    };
    let bytes = native::write::write_version(doc, ver)
        .map_err(|msg| DwgError::Conversion { backend: NATIVE_WRITER.into(), msg })?;
    std::fs::write(path, bytes)?;
    Ok(written)
}

/// Saves the document as DWG; returns the name of the engine used.
///
/// Every version is written natively except AutoCAD 2007, which goes through an
/// external converter when one is installed; without one (or when it fails) the file
/// is written natively as AutoCAD 2004, which every AutoCAD release since 2004 opens.
pub fn write_file(doc: &Document, path: impl AsRef<Path>, version: DwgVersion) -> Result<String> {
    let path = path.as_ref();
    let native = version != DwgVersion::R2007;
    let backends = if native { Vec::new() } else { available_backends() };
    if !backends.is_empty() {
        let dir = tempfile::tempdir()?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let dxf = dir.path().join(format!("{stem}.dxf"));
        draftwork_dxf::write_file(doc, &dxf)?;
        for b in backends {
            let tmp_out = dir.path().join(format!("{stem}.dwg"));
            match b.dxf_to_dwg(&dxf, &tmp_out, version) {
                Ok(()) => {
                    std::fs::copy(&tmp_out, path)?;
                    return Ok(b.name().to_string());
                }
                Err(e) => log::warn!("{}: {e}", b.name()),
            }
        }
    }
    let written = write_native(doc, path, version)?;
    Ok(format!("{NATIVE_WRITER} (AutoCAD {})", written.year()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_labels() {
        assert_eq!(DwgVersion::default().year(), "2000");
        assert_eq!(DwgVersion::ALL.len(), 6);
    }
}
