//! Embeds the application manifest, the icon and the version details.

use embed_manifest::manifest::DpiAwareness;
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // `new_manifest` already asks for Common Controls v6 and lists the
        // supported Windows versions. DPI awareness is spelled out because the
        // fence layout depends on it.
        embed_manifest(new_manifest("Kraal").dpi_awareness(DpiAwareness::PerMonitorV2))
            .expect("could not embed the application manifest");

        // The version number comes from Cargo.toml.
        winresource::WindowsResource::new()
            .set_icon("assets/kraal.ico")
            .set("ProductName", "Kraal")
            // Task Manager shows this as the name of the app.
            .set("FileDescription", "Kraal")
            .set("OriginalFilename", "kraal.exe")
            .set("LegalCopyright", "Copyright © 2026 Nico Prinsloo")
            .compile()
            .expect("could not embed the icon and version details");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/kraal.ico");
}
