use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

/// The program itself, then its applications. See `Kind::icon`.
const ICONS: [&str; 5] = [
    "../../assets/oedess.ico",
    "../../assets/terminal.ico",
    "../../assets/files.ico",
    "../../assets/music.ico",
    "../../assets/servers.ico",
];

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_manifest(
            new_manifest("oedess")
                .supported_os(SupportedOS::Windows10..=SupportedOS::Windows10)
                .active_code_page(ActiveCodePage::Utf8)
                .dpi_awareness(DpiAwareness::PerMonitorV2),
        )
        .expect("embedding the manifest");
        resources();
    }
    // Which state of the sources this is, for the diagnostics.
    let commit = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output();
    let commit = commit.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    println!("cargo:rustc-env=OEDESS_COMMIT={}", commit.unwrap_or("?".into()));
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    println!("cargo:rerun-if-changed=build.rs");
    ICONS.iter().for_each(|i| println!("cargo:rerun-if-changed={i}"));
}

/// The logo, and what the properties of the file say.
fn resources() {
    let var = |n: &str| std::env::var(n).unwrap();
    let version = var("CARGO_PKG_VERSION");
    let numbers = format!("{},{},{},0", var("CARGO_PKG_VERSION_MAJOR"), var("CARGO_PKG_VERSION_MINOR"), var("CARGO_PKG_VERSION_PATCH"));
    let [icon, terminal, files, music, servers] =
        ICONS.map(|i| std::path::Path::new(&var("CARGO_MANIFEST_DIR")).join(i).display().to_string().replace('\\', "/"));
    let rc = format!(
        r#"1 ICON "{icon}"
2 ICON "{terminal}"
3 ICON "{files}"
4 ICON "{music}"
5 ICON "{servers}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "oedess"
      VALUE "ProductName", "oedess"
      VALUE "OriginalFilename", "oedess.exe"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = std::path::Path::new(&var("OUT_DIR")).join("oedess.rc");
    std::fs::write(&path, rc).expect("writing the resources");
    let made = embed_resource::compile(&path, embed_resource::NONE);
    // Elsewhere the code is only read, and there may be nothing to compile them with.
    if cfg!(windows) { made.manifest_required() } else { made.manifest_optional() }.expect("compiling the resources");
}
