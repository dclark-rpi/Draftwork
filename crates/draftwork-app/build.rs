// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Gives the Windows executable its icon (the one of the window), when a resource
//! compiler is there: `windres` with the GNU toolchain, `rc` with the Microsoft one.
//! Without it the program is built all the same, with the default icon.

#[path = "src/appicon.rs"]
mod appicon;

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/appicon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = out.join("draftwork.ico");
    std::fs::write(&ico, appicon::ico()).unwrap();
    let rc = out.join("draftwork.rc");
    let path = ico.display().to_string().replace('\\', "/");
    std::fs::write(&rc, format!("1 ICON \"{path}\"\n")).unwrap();
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let (res, ok) = if msvc {
        let res = out.join("draftwork.res");
        let ok = Command::new("rc").arg("/nologo").arg("/fo").arg(&res).arg(&rc).status().is_ok_and(|s| s.success());
        (res, ok)
    } else {
        let res = out.join("draftwork_icon.o");
        let ok = Command::new("windres").arg(&rc).arg("-O").arg("coff").arg("-o").arg(&res).status().is_ok_and(|s| s.success());
        (res, ok)
    };
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=no resource compiler: the executable has no icon of its own");
    }
}
