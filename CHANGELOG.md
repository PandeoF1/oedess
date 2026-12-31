# Changelog

What changed for the people who use oedess, version by version. [En français](docs/CHANGELOG.fr.md).

The dates are those of the work. What can be downloaded is on the [releases page](https://github.com/PandeoF1/oedess/releases).

## 0.8.0 - 2026-12-31

### Added

- **Timer**: from the control centre or the launcher (`timer 10`, `timer 1h30`). What is left shows in the drop of the music, next to the title, and in its panel, which pauses it, adds a minute or stops it. Without that drop, it is beside the dock. It outlives a restart of oedess.
- **Bluetooth**: a panel with the devices already paired and their battery. A click connects or disconnects headphones and speakers. It opens from the control centre.
- **Launcher**: it finds files too, through the index of Windows, and offers to search the web. All, Apps, Files, Actions and Web narrow the answers down, and Tab writes the rest of the name. The search engine is a choice; nothing goes to it before you ask.
- **Control centre**: its round buttons are yours to choose and to put in order, with the pencil. New ones: Do not disturb, record the screen, timer, lock, settings, task manager, snow.
- **Calls**: while a program such as Discord uses the microphone and plays sound, a card beside the dock says for how long. It mutes the microphone, sets the volume of the call and goes back to it. Windows does the muting: the program itself does not show it. Can be turned off in Settings, Notifications.
- **Pebbles**, a look for the icons of the dock: each one in a drop of glass.
- A phone that charges shows it: a green bolt in the bar and in its panel.
- The round buttons of the control centre can be hollowed out, in Settings, Glass.

### Fixed

- The cover of what plays is asked for again when it did not come, instead of staying empty until the next track.
- Other players: their own play and pause button works. It exchanged the players instead.
- A full-screen game gets back the memory of the widgets it hides: 30 MB on a 2560 × 1440 monitor.
- **Icons in clear or tinted glass** are drawn better: photographs and drawings stay what they are, in shades of gray, instead of turning into a photocopy, and the others have more contrast.
- The bars that follow the sound move again with our own music while another program is heard, and at a low volume.
- The title in the drop of the music is no longer cut off when the bar is tall.

## 0.7.0 - 2026-12-30

### Added

- A page for the widgets in the settings: each one is previewed there, and has its own background (glass, color or none), color and accent. A right click on a widget leads to it.
- **Pterodactyl**, in Settings, Extensions: your servers in a window of glass, found in the launcher and pinned to the dock like any program. Live console, start, restart, stop and kill, processor, memory, network and disk, and the files, with an editor. The list is put in order by hand, and in groups that fold. It takes the address of the panel and a client key, which Windows encrypts on the PC.
- The launcher finds the pages of the settings and our own windows by other names too, in English and in French ("parametres", "settings", "reglages dock", "serveurs"), and forgives a slip of the finger.
- The pages of the settings scroll when they are longer than the window.
- **Glass for Discord**, in Settings, Extensions. It needs Vencord, a separate project. Discord forbids modified apps: oedess says so before anything changes.
- **Glass for Steam**, in Settings, Extensions: the windows behind Steam show through it, in your colors. It needs SteamInRust, a separate Steam client that is not made by Valve: oedess says so before anything changes.
- Music: the edge of the library can be dragged, down to its covers or to nothing. A button and Ctrl+B hide it.

### Changed

- The weather and the sun are on the same glass as the other widgets. The color of the sky is now a choice.

### Fixed

- A window of ours that came to the front showed what had been behind it for a moment, up to a second. It is now drawn before it goes there.
- In French, the launcher showed the names of our own windows in English.
- An application carried past the separator of the dock leaves it when it is not open, instead of coming back.

## 0.6.1 - 2026-12-30

### Fixed

- In the list of Alt+Tab, the glass of our windows showed what lay behind them. It shows the wallpaper there.
- Animated wallpapers, as those of Wallpaper Engine, could stand still: the window of our widgets covered the whole screen, as a game does.
- The glass follows an animated wallpaper instead of showing the one of Windows.
- Temperatures stood too far from their level in the bar.
- The phone in the bar looks like one.

## 0.6.0 - 2026-12-29

Your Spotify, in glass.

### New

- **Files on every monitor.** Those that Windows had on another monitor stay there, and icons can be carried from one to the other.
- A program can be carried from the launcher to the dock.
- **Music**: your Spotify account in a window of glass, for Spotify Premium. Home page, search, liked songs, playlists, albums and artists, queue, devices, a full view, likes, playlists to fill and to create, a sleep timer. Type `music` in the launcher.
- **The light of the window comes from the cover** that plays. Nine styles, or your own: light, accent, glass, layout, size of the covers, order of the home page.
- **The style Œdess follows the settings**: accent color, glass, light or dark, as the terminal and the folders do, and at once.
- **It goes on when its window is closed**, and gives back the memory that the window needed. The keys of the keyboard, the lock screen and the bar drive it.
- **Sign in, and it plays**: the sound comes from the web player of Spotify, that nobody sees and that is only there while there is something to play. Soloist, a much lighter player, is there for those who are willing to get a key for it.
- Playlists, albums and artists are put in order by hand, in the list on the side. The library, the lists and the covers are there at once the next time.
- The volume is as fine at the bottom as at the top, for music in the background.
- One song gives way to the next, at each frame of the screen: cover, name, light and controls change together.
- Shuffle has its color on the page of a list too, and is remembered until the player is there.
- Emojis have their colors, everywhere in oedess.

### Better

- A window of ours that is dragged moves at every frame, and the light in its glass no longer trembles.
- Music: whether it goes on once the window is closed is the first line of Appearance. The hidden player weighs a little less.
- The glass of the music, the terminal and the folders no longer flashes when a window comes or goes behind it, nor when it is carried over others.
- Our programs go by their own name: Files, Music and Settings, without Œdess in front.

### Fixed

- An icon moved in the dock could jump back to where it was, until some window changed. Pinning could be as late.
- The files of the desktop were all brought to the main monitor.
- A mouse whose battery is not known yet had the icon of its program in the bar, instead of ours.
- The process of the terminal and of the files could crash when its last window was closed. Nothing showed, but Windows kept a report each time.

## 0.5.1 - 2026-12-28

A crash less.

### Fixed

- oedess could crash when the sound output changed: as Windows starts, or when headphones are plugged in.
- The hat of a snowman that falls apart was a black square.
- The icon of the program was still the former one.

## 0.5.0 - 2026-12-28

It asks before it goes, keeps itself up to date, and does the same for less.

### New

- **Shutting down is asked over the whole screen**, as are restarting and signing out, with the applications that are still open. `Enter` confirms, `Esc` or a click elsewhere goes back to work. In the settings, General: a countdown, the second click in the menu as before, or no question at all.
- **The launcher does things**: type `shut down`, `dark`, `lock` or `screenshot`. It works out sums, `12.5 * 8 + 20%`, and `Enter` copies the result.
- The launcher has the settings, sleep, restart and shut down at its foot.
- **Updates**: once a day, oedess asks GitHub whether there is a new version, downloads it, checks it, and puts it in place while nobody is using the PC. Terminals and folders stay open. In the settings, it can only say so instead, or never ask.
- There is winter somewhere in the settings.
- **The bar in islands, with any style**: right below the styles in the settings, or with a right click on the bar. The look of the icons can be chosen there too.

### Better

- **The dock is only drawn when something of it changes.** It was drawn again each time that any window changed its title, and all the time while something moved elsewhere and the pointer rested on it. On the same machine, without a graphics card, moving a window for two seconds took 1.3 to 3.6 seconds of processor, and takes 0.02.
- Live glass only blurs again what has changed behind it.
- When something keeps the screen from being copied, the dock, the bar and the panels look at the windows behind them one by one, as our windows do. They were left with the blur of Windows, that no setting changes.

### Fixed

- A change made by hand to the settings file could go unnoticed while something moved on the screen, or put everything back to default until the next one.
- Live glass could stop for good after a few locked sessions or changes of display.
- In the light theme, icons in the look Glass were drawn as negatives.
- A film that fills another monitor without being in front sends the bar and the dock away there too.

## 0.4.0 - 2026-12-28

Notifications in glass.

### New

- **Notifications**: bubbles of glass below the bar instead of those of Windows. A click opens the program, the cross clears it. They are quiet in games, and when Windows is set to Do not disturb.
- A bell in the bar lists those that wait. It is only there when there are some.
- Calls, alarms and reminders that wait for an answer still show the bubble of Windows, with its buttons, after a few seconds.
- Settings, Notifications: those of Windows again, or ours during games as well.

## 0.3.4 - 2026-12-27

Glass that comes back at once after a screenshot.

### Better

- The control centre reflects the mouse, bent and coloured by the edge of its glass. In the settings, Glass: everywhere, or not at all.

### Fixed

- The launcher and the panels were grey when opened within four seconds of a screenshot.
- With the glass theme on, Firefox stays clear behind other windows. Windows used to turn it into a plain grey.
- In Firefox with vertical tabs, the top of the window no longer cuts the corners of the address bar.

## 0.3.3 - 2026-12-27

Firefox in glass.

### New

- **A glass theme for Firefox**: tabs, address bar, menus and new tab page, in the look of Îlots. One button in Settings, Extensions puts it on, and takes it off. What it cannot do is in [its notes](https://github.com/PandeoF1/oedess/blob/main/extras/firefox/README.md).

## 0.3.2 - 2026-12-27

Alt+Tab where one looks for it, and a new face for the terminal.

### Better

- Alt+Tab always shows on the main display. In the settings, General: on the one with the mouse instead.
- The terminal is simply called Terminal, and has a new icon in the colours of the logo.

### Fixed

- The curve of the network widget was made of steps. It is smooth now.
- Play and pause on a player leave it where it is. They used to exchange it with the other one.

## 0.3.1 - 2026-12-27

Buttons that work beside a game too.

### Better

- Screenshot, Displays, Windows Quick Settings, Notifications and Show Desktop no longer depend on the Windows key, which some games block.
- The music pill is as tall as the others in the bar of Îlots and Aurore.

## 0.3.0 - 2026-12-27

Lighter panels, music in its own colours, and your work calendar by itself.

### New

- **Control centre** in separate pieces of glass, with what is playing in the corner.
- **Memory** on the desktop, as a liquid that rises when it fills up. Choose it in Settings, Desktop.
- **Selecting on the desktop** pulls out a sheet of liquid glass, even when there are no icons, on every monitor.
- **Music opens out of its drop** at the top of the screen, as soon as the pointer stays on it. Black, glass, or its cover, in the bar and once open: choose in Settings, Music.
- **Glass, place by place**: dock, bar, panels, windows, music and desktop each follow the rest or have their own. New: edge, shine, colors, tint color, ready-made kinds, and round corners.
- **Outlook and Teams in the calendar**: sign in to Microsoft from the settings, in your browser. Meetings are read every 15 minutes, and a click joins the one in Teams.

### Better

- What is playing is written on its cover, out of focus: in the control centre, in its panel and on the desktop.
- The glass is clearer and bends more by default: less grey over dark windows, and light gathers in the corners.
- A window of ours that is moved quickly no longer flashes in the colours of the wallpaper.
- Widgets show through the glass above them.
- The Windows key opens the launcher even when a game is running that blocks it.
- The launcher no longer has a title for favorites when there are none.
- The music pill no longer shows the wallpaper when a maximized window makes the bar plain, and the glass of Îlots is clearer.
- The charge of a mouse is always shown the same way, whatever picture its program uses.

## 0.2.0 - 2026-12-27

A desktop of its own, windows made of glass, and glass that bends what is really behind it.

### New

- **Terminal and files made of glass**, with tabs. PowerShell, the command prompt, Git Bash and WSL on one side; list or grid, thumbnails, search and drag and drop on the other.
- **Alt+Tab** with live pictures, in the order windows were last used. A cross on each card, or `Delete`, closes a window.
- **A desktop one can work on**: files and widgets anywhere, selection by rectangle, names written in place. Weather, music, world clocks, network, disks and more.
- **Task manager** made of glass.
- **Two styles**: `cristal`, clear glass with thick edges, and `aurore`, iridescent, with a light that follows the pointer.
- **Music** in the menu bar. When several players run, a click exchanges them and the space bar plays or pauses.
- **Graphics card, controllers and temperatures** in the menu bar. With an Intel processor and the PawnIO driver, oedess reads the temperature of the processor itself.
- **Favorites and recent apps** on the first page of the launcher. A star on each app keeps it there, and typing leaves only the results.
- **Phone** in the menu bar while one is plugged in: its battery, its free space, its files and its photos.
- **Calendar**: days open in Google Calendar, and a private iCal address brings events into the panel.
- **Keep on top** from a right click on any title bar.
- **Screens one can turn off**, in black or out of the desktop.
- **Merged title bars**, off by default: a maximized window lends its title bar to the menu bar. Pull the bar down to restore the window.
- **Minecraft instances** of Prism Launcher in the launcher and the dock.

### Better

- Live glass follows windows, videos and games, and rests as soon as nothing moves behind it.
- Refraction, blur, tint and dispersion go from nothing to twice what a style asks for, and apply everywhere.
- The Windows key opens the launcher, over full-screen games too.
- The dock leaves when a window needs its place, and comes back at the edge of the screen.
- Everything in the menu bar can be moved or hidden, and the icons of applications live there too.

### Fixed

- A terminal or a folder shows the task manager and the settings behind it, and these show up in shared screens.
- Panels no longer open black, and live glass survives the lock screen.
- The taskbar of Windows no longer flashes when the style changes.
- Explorer can start over while oedess runs without crashing again and again.
- Applications that keep each version in its own folder, such as Discord, have a single icon.

## 0.1.0 - 2026-12-26

The first version that holds together.

### New

- **Dock** with continuous magnification, pinning, open windows and the recycle bin, on any of three edges.
- **Menu bar** with the real menus of the active application, when it has any.
- **Launcher** for everything installed, filtered as one types.
- **Panels**: control centre, calendar, network, battery, processor, memory, volume.
- **Three styles**: `onde`, `cupertino` and `ilots`.
- **Several monitors** and ultra-wide screens, each with its own bar, dock and scale.
- **Settings** in a window or in a file, in English and in French.
- **Accessibility**: a name and a role for everything, the keyboard everywhere, reduced motion and high contrast followed from Windows.
- **Installer** without administrator rights, and a portable archive.
