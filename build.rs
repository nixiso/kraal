//! Embeds the application manifest.

use embed_manifest::manifest::DpiAwareness;
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // `new_manifest` already asks for Common Controls v6 and lists the
        // supported Windows versions. DPI awareness is spelled out because the
        // fence layout depends on it.
        embed_manifest(new_manifest("Kraal").dpi_awareness(DpiAwareness::PerMonitorV2))
            .expect("could not embed the application manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
