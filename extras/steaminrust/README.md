# Œdess glass for SteamInRust

The Islands style of Œdess on [SteamInRust](https://github.com/madonchik123/SteamInRust), a Steam client written in Rust: panes of glass over your wallpaper, blurred, light or dark as Œdess is, with its accent.

**SteamInRust is not made by Valve, nor by us.** You sign in to it with your Steam account, at your own risk. Œdess neither contains nor downloads it.

Its window cannot be seen through on Windows. What shows behind the panes is the wallpaper, not the windows underneath.

## From Œdess

Settings, Extensions, *Glass for Steam*: *Apply*. If SteamInRust is running, or has never been opened, the theme is only put in place: choose *Œdess glass* in its own settings, under *Appearance*. *Take off* puts back the theme that was there.

## By hand

1. Copy `theme.toml` to `%APPDATA%\SteamInRust\SteamInRust\config\themes\oedess-glass`. For the light one, replace its `[tokens]` with those of `light.toml`.
2. Next to it, in a folder called `images`, put three slices of a blurred picture: `top.png` (the first 6 % of its height), `tabs.png` (the next 6 %) and `page.png` (the rest).
3. In SteamInRust, Settings, Appearance: choose *Œdess glass*.
