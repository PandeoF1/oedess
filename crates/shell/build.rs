use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_manifest(
            new_manifest("oedess")
                .supported_os(SupportedOS::Windows10..=SupportedOS::Windows10)
                .active_code_page(ActiveCodePage::Utf8)
                .dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("embedding the manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
