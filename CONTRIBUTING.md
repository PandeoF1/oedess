# Building and publishing oedess

## Building

Windows 11 and a recent stable Rust, with the MSVC tools.

```
cargo test --workspace
cargo build --release
cargo build --profile quick              the same in seconds, once the libraries are there: for trying things out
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

On a branch, the CI only tries what the changes touch since the last run that passed: `tools/changed.sh` says what. Everything is tried on `main`, for a release, by hand, or when the commit message contains `[full]`. What has passed once is not built a second time: `tools/plan.sh` finds the run that had the same files. `[only snow live]` tries these parts and nothing else, and does not count as having passed. `[pictures]` in the message draws the pictures of the site again, and leaves them with the run. `[against 123]` measures the program of run 123 and this one in turns: figures from two runs do not compare, their machines differ too much. With `OEDESS_TRACE=1` the program notes what it does and for how long (`crates/shell/src/trace.rs`), and `tools/smoke.ps1` writes that below each gesture it measures.

## Pictures and site

```
powershell -File tools/pictures.ps1     draws docs/img again, in both languages
node tools/site.mjs                     puts the site together in target/site
node tools/logo.mjs                     draws the icon again from assets/logo.svg
```

The site is `docs/index.html`, with `CHANGELOG.md` and `docs/CHANGELOG.fr.md` written into it. `docs/Dockerfile` serves it with nginx, on port 80.

With Coolify: this repository, branch `main`, build pack *Dockerfile*, base directory `/`, Dockerfile location `/docs/Dockerfile`, exposed port `80`. The site is at https://oedess.pandeo.fr; the build variable `SITE_URL` gives it another address. Watch paths `docs/**`, `CHANGELOG.md`, `assets/**` and `tools/site.mjs` keep the rest from building it again.

## Publishing a version

1. Raise `version` in `Cargo.toml`.
2. Describe it in `CHANGELOG.md` and `docs/CHANGELOG.fr.md`, under `## x.y.z - yyyy-mm-dd`. The release takes its notes from there.
3. `git tag vx.y.z && git push origin vx.y.z`, or run `release` from the Actions tab.

The version is only published if everything passes on that very commit: the release takes the files that the CI has tried on `main`, or tries them itself. A tag that differs from `Cargo.toml`, or a version the changelog does not know, is refused. Do not tag a commit marked `[skip ci]`: GitHub would ignore the tag too.
