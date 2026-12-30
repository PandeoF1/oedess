# Œdess glass for SteamInRust

The Islands style of Œdess on [SteamInRust](https://github.com/madonchik123/SteamInRust), a Steam client written in Rust: panes of glass that show what is behind the window, light or dark as Œdess is, with its accent.

**SteamInRust is not made by Valve, nor by us.** You sign in to it with your Steam account, at your own risk. Œdess neither contains nor downloads it.

The theme alone only leaves the pages clear. It is Œdess, while it runs, that asks Windows to show what is behind them, blurred. Without it, the pages are dark.

## From Œdess

Settings, Extensions, *Glass for Steam*: *Apply*. If SteamInRust is running, or has never been opened, the theme is only put in place: choose *Œdess glass* in its own settings, under *Appearance*. *Take off* puts back the theme that was there.

## By hand

1. Copy `theme.toml` to `%APPDATA%\SteamInRust\SteamInRust\config\themes\oedess-glass`. For the light one, replace its `[tokens]` with those of `light.toml`.
2. In SteamInRust, Settings, Appearance: choose *Œdess glass*.
