# Œdess glass for Firefox

The Islands style of Œdess on Firefox: tabs, address bar, menus, panels and new tab page. Light or dark, as Windows is.

Style sheets and settings only, nothing to install. A first try, made with Firefox 162 on Windows 11: an update of Firefox can undo parts of it.

## From Œdess

Settings, Extensions, *Glass theme for Firefox*: *Apply*, then restart Firefox. *Take off* puts back what was there. It is done in the profile that each copy of Firefox opens by itself, Nightly included, and your own style sheets and settings stay.

## Try it apart

Your own Firefox and its profile stay as they are. In PowerShell, from this folder:

```powershell
$p = "$HOME\oedess-firefox"
New-Item -ItemType Directory $p
Copy-Item user.js, chrome $p -Recurse
& "C:\Program Files\Mozilla Firefox\firefox.exe" -no-remote -profile $p
```

To remove it, close that window and delete the `oedess-firefox` folder.

## Put it in your profile by hand

1. Open `about:support`, then *Profile Folder*, *Open Folder*. Close Firefox.
2. If there is already a `user.js` or a `chrome` folder, they are yours: add to them instead of replacing them.
3. Copy `user.js` and `chrome` there, and start Firefox. Keep the theme *System theme — auto*.

## Take it off by hand

1. In the profile folder, delete `userChrome.css`, `userContent.css` and `glass.css` from `chrome`, and the lines of this `user.js`.
2. Start Firefox. In `about:config`, search `widget.windows.mica` and `legacyUserProfile`, and reset what is in bold: Firefox remembers settings after `user.js` is gone.
3. Restart Firefox.

## What it cannot do

- **Bend light.** Firefox blurs what is behind an element, but ignores the filters that would move it. The rim is drawn, not refracted.
- **Stay clear without the focus**, unless Œdess is running: Windows replaces the blur with a plain colour as soon as another window is in front, and Œdess talks it out of that.
- **Set the blur.** Its strength is that of Windows. The tint is stronger than in Œdess, so that text stays readable on a white desktop.
- **Round the window and the menus further.** Their corners are drawn by Windows.
- **Show the desktop in the new tab page**, unless you turn on the last line of `user.js`. Dark sites without a background of their own can then no longer be read.
- **Touch private windows**, which stay purple, themes from the store, or high contrast.
