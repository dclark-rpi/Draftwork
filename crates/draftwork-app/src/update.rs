// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Updates. At every start, and once a day after that while the program stays open, a
//! background thread asks GitHub for the latest release of Draftwork. When it is newer than
//! this build, an Update button appears in the title bar; it opens a window with the version,
//! the release notes, Update now, Skip this version and Remind me later.
//!
//! The request is the only thing sent: no identifiers, no usage data. A failed check (offline,
//! rate limited) stays silent and is tried again later. Options ▸ Open and Save ▸ Check for
//! updates at startup turns the automatic checks off; Check now still works.
//!
//! Update now (Windows, portable package): the zip of the release is downloaded, its SHA-256
//! checked against the `SHA256SUMS.txt` of the same release (nothing is replaced if it does
//! not match), the running `Draftwork.exe` is renamed to `Draftwork.exe.old` (Windows allows
//! renaming a running program), the new one takes its name, and Draftwork offers to restart.
//! The `.old` file is deleted at the next start. Elsewhere Update now opens the release page.
//!
//! The approach follows SolidCraft's updater (MIT OR Apache-2.0, see docs/THIRD_PARTY.md).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const LATEST_API: &str = "https://api.github.com/repos/manufino/Draftwork/releases/latest";
const RELEASE_PREFIX: &str = "https://github.com/manufino/Draftwork/releases/";
const SUMS: &str = "SHA256SUMS.txt";
/// While the program stays open, a check a day.
const CHECK_INTERVAL_S: f64 = 24.0 * 3600.0;
/// After a failed check, another one an hour later.
const RETRY_S: f64 = 3600.0;
/// Remind me later: three days.
pub const REMIND_DELAY_S: u64 = 3 * 24 * 3600;
/// Caps on what comes from the network.
const MAX_JSON: u64 = 4 << 20;
const MAX_PACKAGE: u64 = 1 << 30;
const MAX_NOTES: usize = 16 * 1024;

/// A release of Draftwork.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    pub notes: String,
    /// The portable package for this system and the list of checksums, if the release has them.
    pub package: Option<(String, String)>,
    /// The size of the package, as the release says.
    pub size: u64,
    pub sums: Option<String>,
}

/// Where an update stands.
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking(Receiver<Result<Option<Release>, String>>),
    Available(Release),
    Downloading(Receiver<Result<PathBuf, String>>, Release, Arc<Progress>),
    /// The new version is in place: restart to use it.
    Ready(PathBuf, String),
    Failed(String),
}

/// How far the download is: bytes received and expected (0: not known yet).
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}

#[derive(Default)]
pub struct Updater {
    pub state: State,
    /// The window is open.
    pub window: bool,
    /// The last check asked by the user: it says when there is nothing new.
    manual: bool,
    pub message: Option<String>,
    next_check: f64,
}

/// `0.2.0`, `v0.2.0`: its numbers (a pre-release part is ignored).
pub fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty() && p.len() <= 4)
}

/// True when `latest` is a version after `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// The name of the portable package of this system.
fn package_suffix() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("-windows-x64-portable.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("-linux-x64-portable.tar.gz")
    } else {
        None
    }
}

/// The release from the answer of GitHub (`releases/latest`).
pub fn parse_release(json: &serde_json::Value) -> Option<Release> {
    let tag = json.get("tag_name")?.as_str()?;
    let page = json.get("html_url")?.as_str()?.to_string();
    if !page.starts_with(RELEASE_PREFIX) || json.get("draft").and_then(|d| d.as_bool()) == Some(true) || json.get("prerelease").and_then(|d| d.as_bool()) == Some(true) {
        return None;
    }
    let notes: String = json.get("body").and_then(|b| b.as_str()).unwrap_or_default().chars().take(MAX_NOTES).collect();
    let assets: Vec<(String, String, u64)> = json
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .take(200)
                .filter_map(|x| Some((x.get("name")?.as_str()?.to_string(), x.get("browser_download_url")?.as_str()?.to_string(), x.get("size").and_then(|s| s.as_u64()).unwrap_or(0))))
                .filter(|(_, url, _)| url.starts_with(RELEASE_PREFIX))
                .collect()
        })
        .unwrap_or_default();
    let found = package_suffix().and_then(|s| assets.iter().find(|(n, ..)| n.ends_with(s)));
    let package = found.map(|(n, u, _)| (n.clone(), u.clone()));
    let size = found.map_or(0, |x| x.2);
    let sums = assets.iter().find(|(n, ..)| n == SUMS).map(|(_, u, _)| u.clone());
    Some(Release { version: tag.trim_start_matches('v').to_string(), page, notes, package, size, sums })
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(20))).build();
    ureq::Agent::new_with_config(config)
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    get_counting(url, limit, None)
}

/// A download that says how far it is.
fn get_counting(url: &str, limit: u64, progress: Option<&Progress>) -> Result<Vec<u8>, String> {
    let mut resp = agent().get(url).header("User-Agent", "Draftwork-updater").header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    if let (Some(p), Some(n)) = (progress, resp.body().content_length()) {
        p.total.store(n, Ordering::Relaxed);
    }
    let mut reader = resp.body_mut().as_reader();
    let mut out = vec![];
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
        if out.len() as u64 > limit {
            return Err("the answer is too big".into());
        }
        if let Some(p) = progress {
            p.done.store(out.len() as u64, Ordering::Relaxed);
        }
    }
    Ok(out)
}

/// The latest release, if it is newer than this program.
fn check() -> Result<Option<Release>, String> {
    let body = get(LATEST_API, MAX_JSON)?;
    let json: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let release = parse_release(&json).ok_or("no release")?;
    Ok(is_newer(&release.version, env!("CARGO_PKG_VERSION")).then_some(release))
}

/// The SHA-256 of `name` in a checksum list (`<hash>  <name>` lines).
pub fn sum_of(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let (hash, file) = l.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())).then(|| hash.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The program in a portable zip: the one `.exe` in it.
pub fn program_in_zip(zip: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        if f.is_file() && f.name().to_ascii_lowercase().ends_with("draftwork.exe") {
            let mut out = vec![];
            (&mut f).take(MAX_PACKAGE).read_to_end(&mut out).map_err(|e| e.to_string())?;
            return Ok(out);
        }
    }
    Err("the package has no Draftwork.exe".into())
}

/// Downloads, checks and puts the new version in place of the running program.
fn install(release: &Release, progress: &Progress) -> Result<PathBuf, String> {
    use sha2::Digest;
    let (name, url) = release.package.clone().ok_or("no package for this system")?;
    let sums = String::from_utf8(get(release.sums.as_deref().ok_or("the release has no checksums")?, 1 << 20)?).map_err(|e| e.to_string())?;
    let want = sum_of(&sums, &name).ok_or("the package is not in the checksums")?;
    let package = get_counting(&url, MAX_PACKAGE, Some(progress))?;
    if hex(&sha2::Sha256::digest(&package)) != want {
        return Err("the package does not match its checksum: nothing was changed".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let program = program_in_zip(&package)?;
    replace(&exe, &program)?;
    Ok(exe)
}

/// The running program renamed to `.old`, the new one in its place.
fn replace(exe: &Path, program: &[u8]) -> Result<(), String> {
    let dir = exe.parent().ok_or("no folder")?;
    let new = dir.join("Draftwork.exe.new");
    std::fs::write(&new, program).map_err(|e| format!("{}: {e}", new.display()))?;
    let old = old_path(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&new, exe) {
        // Back as it was.
        let _ = std::fs::rename(&old, exe);
        return Err(e.to_string());
    }
    Ok(())
}

fn old_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

/// At startup: what the last update left behind.
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
    }
}

/// Checks are made by the builds of the releases only, not by those made from the sources.
pub fn enabled() -> bool {
    option_env!("DRAFTWORK_RELEASE").is_some() && std::env::var_os("DRAFTWORK_NO_UPDATE").is_none() && std::env::var_os("DRAFTWORK_SCREENSHOT").is_none()
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Updater {
    /// Starts a check.
    pub fn check_now(&mut self, manual: bool) {
        if matches!(self.state, State::Checking(_) | State::Downloading(..)) {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(check());
        });
        self.manual = manual;
        self.message = None;
        self.state = State::Checking(rx);
    }

    /// Starts the download and the replacement.
    pub fn update_now(&mut self, release: Release) {
        if release.package.is_none() || release.sums.is_none() {
            open_page(&release.page);
            return;
        }
        let (tx, rx) = channel();
        let r = release.clone();
        let progress = Arc::new(Progress { done: AtomicU64::new(0), total: AtomicU64::new(release.size) });
        let p = progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(install(&r, &p));
        });
        self.state = State::Downloading(rx, release, progress);
    }

    /// The release to tell the user about, if it is not one they skipped or put off.
    pub fn offered<'a>(&'a self, s: &crate::settings::DraftSettings) -> Option<&'a Release> {
        let State::Available(r) = &self.state else { return None };
        (s.skip_version != r.version && now_s() >= s.remind_after).then_some(r)
    }
}

/// Once a frame: the automatic checks and the answers of the threads.
pub fn tick(app: &mut crate::app::DraftworkApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let u = &mut app.updater;
    if enabled() && app.settings.check_updates && matches!(u.state, State::Idle | State::Failed(_)) && now >= u.next_check {
        u.check_now(false);
    }
    match &u.state {
        State::Checking(rx) => match rx.try_recv() {
            Ok(Ok(Some(r))) => {
                if u.manual {
                    u.window = true;
                }
                u.state = State::Available(r);
                u.next_check = now + CHECK_INTERVAL_S;
            }
            Ok(Ok(None)) => {
                if u.manual {
                    u.message = Some(draftwork_i18n::tf!("Draftwork {} is the latest version.", env!("CARGO_PKG_VERSION")).to_string());
                }
                u.state = State::Idle;
                u.next_check = now + CHECK_INTERVAL_S;
            }
            Ok(Err(e)) => {
                if u.manual {
                    u.message = Some(draftwork_i18n::tf!("The check failed: {}", e).to_string());
                }
                u.state = State::Idle;
                u.next_check = now + RETRY_S;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
            Err(TryRecvError::Disconnected) => u.state = State::Idle,
        },
        State::Downloading(rx, r, _) => match rx.try_recv() {
            Ok(Ok(exe)) => u.state = State::Ready(exe, r.version.clone()),
            Ok(Err(e)) => u.state = State::Failed(e),
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => u.state = State::Failed("interrupted".into()),
        },
        _ => {}
    }
}

const GREEN: egui::Color32 = egui::Color32::from_rgb(38, 150, 64);
const GREEN_HOVER: egui::Color32 = egui::Color32::from_rgb(48, 172, 78);

/// An arrow going down into a tray, centered at `c`.
fn download_glyph(painter: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    use egui::{Stroke, pos2};
    let s = Stroke::new(1.6, color);
    painter.line_segment([pos2(c.x, c.y - 6.0), pos2(c.x, c.y + 2.0)], s);
    painter.line_segment([pos2(c.x - 3.5, c.y - 1.5), pos2(c.x, c.y + 2.0)], s);
    painter.line_segment([pos2(c.x + 3.5, c.y - 1.5), pos2(c.x, c.y + 2.0)], s);
    painter.add(egui::Shape::line(vec![pos2(c.x - 6.0, c.y + 1.0), pos2(c.x - 6.0, c.y + 5.5), pos2(c.x + 6.0, c.y + 5.5), pos2(c.x + 6.0, c.y + 1.0)], s));
}

/// The button of the title bar, when there is something to say.
pub fn title_button(app: &mut crate::app::DraftworkApp, ui: &mut egui::Ui) {
    let label = match &app.updater.state {
        State::Ready(..) => draftwork_i18n::t!("Restart to update").to_string(),
        State::Downloading(..) => draftwork_i18n::t!("Updating…").to_string(),
        _ => match app.updater.offered(&app.settings) {
            Some(r) => draftwork_i18n::tf!("Update {}", r.version).to_string(),
            None => return,
        },
    };
    let font = egui::FontId::proportional(12.0);
    let text = ui.painter().layout_no_wrap(label, font, egui::Color32::WHITE);
    let size = egui::vec2(text.size().x + 34.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let fill = if resp.hovered() { GREEN_HOVER } else { GREEN };
    let painter = ui.painter();
    painter.rect_filled(rect, 11.0, fill);
    download_glyph(painter, egui::pos2(rect.left() + 15.0, rect.center().y), egui::Color32::WHITE);
    painter.galley(egui::pos2(rect.left() + 26.0, rect.center().y - text.size().y / 2.0), text, egui::Color32::WHITE);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(draftwork_i18n::t!("A new version of Draftwork is available"));
    if resp.clicked() {
        app.updater.window = true;
    }
}

/// The window of the update.
pub fn window(app: &mut crate::app::DraftworkApp, ctx: &egui::Context) {
    use draftwork_i18n::{t, tf};
    if !app.updater.window {
        return;
    }
    let mut open = true;
    let mut action = None;
    let window = egui::Window::new(t!("Update Draftwork")).open(&mut open).collapsible(false).resizable(true).default_width(460.0);
    crate::dialogs::centered(window, ctx, "update").show(ctx, |ui| {
        match &app.updater.state {
            State::Available(r) => {
                ui.heading(tf!("Draftwork {} is available", r.version));
                ui.label(tf!("You have version {}.", env!("CARGO_PKG_VERSION")));
                ui.separator();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    ui.label(if r.notes.trim().is_empty() { t!("No release notes.").to_string() } else { r.notes.clone() });
                });
                ui.hyperlink_to(t!("The release on GitHub"), &r.page);
                ui.separator();
                ui.horizontal(|ui| {
                    let now = if r.package.is_some() { t!("Update now") } else { t!("Download") };
                    let green = egui::Button::new(egui::RichText::new(now).color(egui::Color32::WHITE).strong()).fill(GREEN);
                    if ui.add(green).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        action = Some(0);
                    }
                    if ui.button(t!("Skip this version")).clicked() {
                        action = Some(1);
                    }
                    if ui.button(t!("Remind me later")).clicked() {
                        action = Some(2);
                    }
                });
            }
            State::Checking(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("Checking for updates…"));
                });
            }
            State::Downloading(_, r, p) => {
                let (done, total) = (p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed));
                ui.label(tf!("Downloading Draftwork {}…", r.version));
                let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
                let bar = if total > 0 {
                    let f = (done as f32 / total as f32).clamp(0.0, 1.0);
                    let text = if done >= total { t!("Checking and installing…").to_string() } else { format!("{:.0}%  —  {:.1} / {:.1} MB", f * 100.0, mb(done), mb(total)) };
                    egui::ProgressBar::new(f).text(text)
                } else {
                    egui::ProgressBar::new(0.0).animate(true).text(format!("{:.1} MB", mb(done)))
                };
                ui.add(bar.desired_width(420.0).fill(GREEN));
            }
            State::Ready(_, v) => {
                ui.vertical_centered(|ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(tf!("Draftwork {} is installed. Restart to use it.", v)).size(14.0));
                    ui.add_space(10.0);
                    let restart = egui::Button::new(egui::RichText::new(t!("Restart now")).color(egui::Color32::WHITE).size(16.0).strong()).fill(GREEN).min_size(egui::vec2(200.0, 38.0)).corner_radius(6.0);
                    if ui.add(restart).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        action = Some(3);
                    }
                    ui.add_space(6.0);
                });
            }
            State::Failed(e) => {
                ui.colored_label(egui::Color32::from_rgb(230, 120, 80), tf!("The update failed: {}", e));
                if ui.button(t!("Try again")).clicked() {
                    action = Some(4);
                }
            }
            State::Idle => {
                ui.label(app.updater.message.clone().unwrap_or_else(|| t!("No update to install.").to_string()));
            }
        }
    });
    match action {
        Some(0) => {
            if let State::Available(r) = std::mem::take(&mut app.updater.state) {
                app.updater.update_now(r.clone());
                if matches!(app.updater.state, State::Idle) {
                    app.updater.state = State::Available(r);
                }
            }
        }
        Some(1) => {
            if let State::Available(r) = &app.updater.state {
                app.settings.skip_version = r.version.clone();
            }
            open = false;
        }
        Some(2) => {
            app.settings.remind_after = now_s() + REMIND_DELAY_S;
            open = false;
        }
        Some(3) => {
            if let State::Ready(exe, _) = &app.updater.state {
                // The new program starts once this one has closed (and asked to save).
                app.restart_into = Some(exe.clone());
                app.request_pending(crate::app::Pending::Exit);
            }
        }
        Some(4) => {
            app.updater.state = State::Idle;
            app.updater.check_now(true);
        }
        _ => {}
    }
    app.updater.window &= open;
}

fn open_page(url: &str) {
    if !url.starts_with(RELEASE_PREFIX) {
        return;
    }
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0-rc.1", "0.1.0"));
        assert!(!is_newer("nonsense", "0.1.0"));
    }

    #[test]
    fn releases_and_checksums() {
        let suffix = package_suffix().unwrap_or("-windows-x64-portable.zip");
        let json = serde_json::json!({
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/manufino/Draftwork/releases/tag/v0.3.0",
            "body": "Notes",
            "assets": [
                {"name": format!("Draftwork-v0.3.0{suffix}"), "browser_download_url": format!("https://github.com/manufino/Draftwork/releases/download/v0.3.0/Draftwork-v0.3.0{suffix}")},
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/manufino/Draftwork/releases/download/v0.3.0/SHA256SUMS.txt"},
                {"name": "evil.zip", "browser_download_url": "https://example.com/evil.zip"},
            ]
        });
        let r = parse_release(&json).unwrap();
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.package.is_some(), package_suffix().is_some());
        assert!(r.sums.is_some());
        // Somewhere else: not a release of Draftwork.
        let mut other = json.clone();
        other["html_url"] = "https://github.com/someone/Draftwork/releases/tag/v9.0.0".into();
        assert!(parse_release(&other).is_none());
        let list = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF  Draftwork-v0.3.0-windows-x64-portable.zip\n";
        assert_eq!(sum_of(list, "Draftwork-v0.3.0-windows-x64-portable.zip").as_deref(), Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"));
        assert!(sum_of(list, "other.zip").is_none());
    }

    #[test]
    fn the_program_in_the_package_and_its_replacement() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("Draftwork-v0.3.0-windows-x64-portable/README.md", opts).unwrap();
        zip.write_all(b"readme").unwrap();
        zip.start_file("Draftwork-v0.3.0-windows-x64-portable/Draftwork.exe", opts).unwrap();
        zip.write_all(b"new program").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert_eq!(program_in_zip(&bytes).unwrap(), b"new program");
        let dir = std::env::temp_dir().join(format!("draftwork-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Draftwork.exe");
        std::fs::write(&exe, b"old program").unwrap();
        replace(&exe, b"new program").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new program");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"old program");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
