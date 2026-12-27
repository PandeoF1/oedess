# Building and publishing oedess

## Building

Windows 11 and a recent stable Rust, with the MSVC tools.

```
cargo test --workspace
cargo build --release
```

- `crates/core` is pure logic: geometry, springs, settings, colours, texts, the terminal emulator. It is tested on any system.
- `crates/shell` is Windows: windows, Direct3D 11, composition.

Before a commit:

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Code, comments and commit messages are in English. Texts of the interface go in `crates/core/src/text.rs`, where English and French stand side by side: one cannot be written without the other.

## Trying it on a real desktop

`tools/smoke.ps1` uses oedess like a person would, and measures it. **It is made for a machine one can throw away**: it clicks everywhere, changes the wallpaper and restarts the Explorer. `tools/installer.ps1` installs, upgrades and uninstalls. The CI runs both.

On a branch, the CI only tries what the changes touch since the last run that passed: `tools/changed.sh` says what. Everything is tried on `main`, for a release, by hand, or when the commit message contains `[full]`.

## Pictures and site

```
powershell -File tools/pictures.ps1     draws docs/img again, in both languages
node tools/site.mjs                     puts the site together in target/site
node tools/logo.mjs                     draws the icon again from assets/logo.svg
```

The site is `docs/index.html`, with `CHANGELOG.md` and `docs/CHANGELOG.fr.md` written into it. `.github/workflows/site.yml` publishes it from `main`, once the repository is public and GitHub Pages is set to *GitHub Actions*.

## Publishing a version

1. Raise `version` in `Cargo.toml`.
2. Describe it in `CHANGELOG.md` and `docs/CHANGELOG.fr.md`, under `## x.y.z - yyyy-mm-dd`. The release takes its notes from there.
3. `git tag vx.y.z && git push origin vx.y.z`, or run `release` from the Actions tab.

Everything is tried again, and the version is only published if it passes. A tag that differs from `Cargo.toml`, or a version the changelog does not know, is refused. Do not tag a commit marked `[skip ci]`: GitHub would ignore the tag too.
