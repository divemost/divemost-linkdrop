// SPDX-License-Identifier: GPL-3.0-or-later
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../Linkdrop.ico");
        res.set("FileDescription", "Linkdrop");
        res.set("ProductName", "Linkdrop");
        res.compile().expect("Windows icon resource");
    }
}
