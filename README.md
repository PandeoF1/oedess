<p align="center"><img src="assets/logo.png" width="112" alt=""></p>
<h1 align="center">Œdess</h1>
<p align="center">A liquid glass desktop for Windows 11: dock, menu bar, launcher, terminal, files and music.<br>One 4.3 MB program written in Rust, without WinUI or a background service. Only the music borrows a web view, while it plays.</p>
<p align="center">
  <a href="https://oedess.pandeo.fr">Website</a> ·
  <a href="https://github.com/PandeoF1/oedess/releases">Download</a> ·
  <a href="CHANGELOG.md">Release history</a> ·
  <a href="config.example.toml">All the settings</a> ·
  <a href="CONTRIBUTING.md">Building it</a>
</p>

![The desktop in the Cristal style, with its widgets](docs/img/en/cristal.jpg)

| Terminal | Files |
| --- | --- |
| ![A glass terminal with two tabs](docs/img/en/terminal.jpg) | ![A folder in a glass window](docs/img/en/files.jpg) |
| **Launcher** | **Control centre** |
| ![The launcher and its grid of applications](docs/img/en/launcher.jpg) | ![The control centre, open from the menu bar](docs/img/en/control.jpg) |
| **Music** | **Its styles** |
| ![Spotify in a glass window, lit by the cover that plays](docs/img/en/songs.jpg) | ![The page where its look is chosen](docs/img/en/songs-look.jpg) |

<sub>Pictures drawn by `oedess --preview`, with the renderer of the application itself. [Five styles](docs/img/en): `cristal`, `aurore`, `onde`, `cupertino`, `ilots`.</sub>

## What is inside

- **Dock** at the bottom, on the left or on the right: continuous magnification, pinning, reordering, open windows, recycle bin.
- **Menu bar**: the menus of the active application, music, memory, processor, graphics card, temperatures, controllers, phone, volume, network, battery and clock. Everything can be moved with the mouse or hidden. The icons of applications live there too.
- **Phone**: plugged in with a cable, its battery, its free space, its files and its photos. Phone Link is one click away when it is installed.
- **Launcher**: favorites and recent apps first, then all of them, filtered as you type (`vsc` finds Visual Studio Code). It also finds files, actions (`shut down`, `dark`, `screenshot`) and the web, works out sums (`12.5 * 8 + 20%`) and starts timers (`timer 10`). [Picture](docs/img/en/search.jpg). The star of an app makes it a favorite, a right click keeps it in the dock.
- **Alt+Tab** with live pictures, in the order windows were last used. The cross on a card, or `Delete`, closes the window.
- **Terminal**: tabs, PowerShell, command prompt, Git Bash and WSL.
- **Files**: tabs, list or grid, thumbnails, search, drag and drop, recycle bin.
- **Music**: your Spotify account in a window lit by the cover that plays, with nine styles, one of which follows the settings of oedess. It needs Spotify Premium. See [Music](#music).
- **Desktop**: that of Windows, ours, or without icons. On ours, files and widgets go where you put them, and each widget has a look of its own.
- **Notifications**: bubbles of glass below the bar instead of those of Windows, and a bell that lists those that wait. [Picture](docs/img/en/bubbles.jpg).
- **What goes on**: the time a timer has left, in the same drop as the music, and beside the dock the call you are in, with its microphone and its volume. [Picture](docs/img/en/going.jpg).
- **Panels**: control centre with the buttons [you choose](docs/img/en/arrange.jpg), calendar, network, Bluetooth, battery, processor, memory, graphics card, controllers, volume, music.
- **Task manager** made of glass.
- **Shutting down** is asked over the whole screen, with what is still open. Or with a second click, or not at all. [Picture](docs/img/en/leaving.jpg).
- **Keep on top**: right click on any title bar, or `Ctrl+Alt+T`. With `Shift`, the menu of Windows opens instead.
- **Screens off**: in black, or out of the desktop. `Ctrl+Alt+F10` turns off all the others, or everything back on.
- **Merged title bars**, off by default: a maximized window lends its title bar to the menu bar.
- **Prism Launcher**: Minecraft instances in the launcher and the dock.
- **Pterodactyl**, off by default: your game servers, from the launcher or the dock. Console, start and stop, usage, files and an editor for them. It takes a client key, never one of the administration. [Picture](docs/img/en/servers.jpg).
- **Firefox, Discord and Steam** in glass, from Settings → Extensions. The last two go through separate projects, [Vencord](extras/discord) and [SteamInRust](extras/steaminrust).
- **Updates** from GitHub, once a day: put in place while nobody is there, only announced, or never.
- **Snow**, for those who look for it: it settles on windows, and can be rolled, thrown and piled up. [Picture](docs/img/en/snow.jpg).
- **English and French**, in Settings → General.

What replaces a part of Windows can be turned off in the settings.

## Installing

From the [releases page](https://github.com/PandeoF1/oedess/releases):

- `oedess-x.y.z-setup.exe` installs for the current user, without administrator rights. It keeps itself up to date from there: see `[updates]` in the settings. `/VERYSILENT` for a deployment, `/TASKS=autostart` to start with Windows.
- `oedess-x.y.z-portable.zip` holds only the program and an example of settings.
- `SHA256SUMS` checks both.

The program is not signed yet: SmartScreen warns at the first start, and an antivirus may take a new program that listens to the keyboard for something else. See the [code signing policy](docs/code-signing.md). Uninstalling gives the taskbar back and leaves your settings in `%APPDATA%\oedess`.

## Music

Type `music` in the launcher. The window guides you through two steps, once:

1. **Your account.** Spotify only lets a program sign anyone in when a registered company makes it. For the others, an application serves whoever declared it, and [five people they add](https://developer.spotify.com/personal/documentation/web-api/concepts/user-management). So create one on its [dashboard](https://developer.spotify.com/dashboard) for the Web API, with the redirect address the window gives you, and paste its Client ID. It stays in your own `config.toml`. You then sign in in your browser: oedess never sees your password, and Windows encrypts the key it gets.
2. **The sound.** Nothing to do: it comes from the [web player](https://developer.spotify.com/documentation/web-playback-sdk) of Spotify, in a page that nobody sees. It uses the WebView2 of Windows, takes about 90 MB of memory, and is only there while there is something to play. `sound = "soloist"` takes [Soloist](https://developer.spotify.com/personal/documentation/soloist/reference/downloads-and-updates) instead, about 10 MB, which wants a [key of its own](https://developer.spotify.com/dashboard/soloist) and to be chosen once in the Spotify app.

There are no lyrics, equalizer or crossfade: Spotify gives none of them to other programs. oedess is not made, checked or endorsed by Spotify, and this part of it is for personal use only: see the [terms](https://developer.spotify.com/terms).

## Using it

Start oedess. Start it again to open the settings. The taskbar of Windows is hidden while it runs, and comes back when it stops, even after a crash.

| Keys | |
| --- | --- |
| `Win` or `Ctrl+Alt+Space` | Launcher |
| `Ctrl+Alt+D`, `Ctrl+Alt+B` | Dock, menu bar |
| arrows, `Tab`, `Enter`, `Shift+F10`, `Esc` | Move, open, menu, go back |
| `Win+E` | Files |

```
oedess --open terminal      open a terminal
oedess --open files         open the files
oedess --open music         open the music
oedess --update             look for a newer version, and put it in place
oedess --quit               quit
oedess --restore            give the taskbar back, as a last resort
```

Settings are applied at once. They also live in `%APPDATA%\oedess\config.toml`, applied as soon as it is saved: [`config.example.toml`](config.example.toml) describes them all.

## The glass

| `glass.mode` | What it bends | Cost |
| --- | --- | --- |
| `live` (default) | Everything: the wallpaper, windows, videos and games | The GPU works only while something moves behind the glass, 60 times a second at most |
| `hybrid` | The wallpaper. Windows blurs what is in front of it | Nothing at rest |
| `solid` | Nothing | The minimum |

On battery saver, or without a graphics card, `live` behaves like `hybrid`.

## What it costs

Measured on 28 December 2026 by `tools/smoke.ps1`, on GitHub's virtual machines (Windows Server 2025, 1920×1080):

| | Processor (one core) | Private memory |
| --- | --- | --- |
| At rest, after starting | 0.15 to 0.22 % | 20 to 24 MB |
| At rest, after opening everything | 0.15 to 0.27 % | 19 to 24 MB |
| Guard of the taskbar | waiting | 1.7 to 1.8 MB |

These machines have no graphics card. On a real PC, the graphics driver adds memory of its own to the process. The terminal, the files and the music run in a second process, which exists only while one of their windows is open.

## Several monitors, games

Each monitor has its bar, its dock and its scale. A film in full screen on one hides nothing on the other. Beyond 2:1, `bar.ultrawide = "center"` gathers the bar in the middle, and the Window menu offers thirds.

In full screen, bar and dock are gone entirely. The Windows key brings them back with the launcher, and sends them away. In *exclusive* full screen no program can draw over the game: choose borderless in its options.

## Privacy

Once a day, the list of versions is read on GitHub, which learns what any visitor of the page tells: `updates.mode = "off"` stops that. Nothing else is sent anywhere, with three exceptions that you turn on: the weather asks [open-meteo.com](https://open-meteo.com) about the city you wrote, the calendar reads the private iCal address you gave, and it asks Microsoft for your meetings once you have signed in. The password is typed in your browser; Windows keeps the key to the calendar encrypted, outside the settings, and signing out deletes it. A search on the web opens in your browser, once you ask for it. No account of ours, no telemetry.

## Limits

- Applications that draw their own menus (browsers, Electron, Store) do not share them: they get the usual shortcuts.
- While live glass follows a window, Windows requires that the dock and the panels be left out of captures. They come back for a screenshot (`Print Screen`, `Win+Shift+S`), not for videos and shared screens.
- With a window that runs as an administrator in front, Windows hides the keys from other programs.
- The temperature of the processor needs an Intel processor and the [PawnIO](https://pawnio.eu) driver, or an open program that shares it (MSI Afterburner, HWiNFO, Core Temp). The first way asks for administrator rights once, for a small reader that only does that.
- Since Windows 11 24H2, the list of Wi-Fi networks requires access to the location. The panel says so.
- The brightness of an external monitor requires DDC/CI.
- The lock screen remains the one of Windows. So do the buttons of notifications, such as Reply: ours open the program.
- An event written in another time zone shows at the time of that zone.

## Accessibility

Everything has a name, a role and an action for Narrator and NVDA. The keyboard goes everywhere. Reduced motion, transparency off and high contrast are followed from Windows.

## Code signing policy

Who may sign a release, how it is built, which servers the program talks to and what it changes in Windows: [docs/code-signing.md](docs/code-signing.md). Releases are not signed yet.

## License

[MIT](LICENSE). One part comes from somebody else: the module that reads the temperature of Intel processors, from [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules), is under [LGPL-2.1-or-later](crates/shell/pawnio/README.md).
