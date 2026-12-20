// SPDX-License-Identifier: GPL-3.0-or-later
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        use winresource::VersionInfo;
        // Explorer and installers compare four numeric fields. Keep the full
        // Cargo version in the human-readable ProductVersion and FileVersion.
        let mut res = winresource::WindowsResource::new();
        let fields = [
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH"),
            include_str!("../BUILD_NUMBER").trim(),
        ];
        let version = fields.into_iter().fold(0u64, |v, field| {
            (v << 16) | u64::from(field.parse::<u16>().expect("numeric version field"))
        });
        res.set_version_info(VersionInfo::FILEVERSION, version);
        res.set_version_info(VersionInfo::PRODUCTVERSION, version);
        if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
            res.set_version_info(VersionInfo::FILEFLAGS, VersionInfo::VS_FF_PRERELEASE);
        }
        res.set_icon("../../Linkdrop.ico");
        res.set("FileDescription", "Linkdrop");
        res.set("ProductName", "Linkdrop");
        res.compile().expect("Windows icon resource");
    }
}
