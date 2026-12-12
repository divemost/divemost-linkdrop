// SPDX-License-Identifier: GPL-3.0-or-later
//! Used only by the isolated GUI smoke test to approve its known local fixtures.
//! Not compiled into or distributed with the Linkdrop desktop executable.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for p in std::env::args_os().skip(1) {
        let id = linkdrop_core::trust::snapshot(std::path::Path::new(&p))?;
        linkdrop_core::trust::approve(&[id])?;
    }
    Ok(())
}
