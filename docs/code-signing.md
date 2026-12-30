# Code signing policy

**The releases of oedess are not signed yet.** This page says how they will be, by whom, and what the program does on a computer. Until then Windows warns at the first start, and `SHA256SUMS`, next to each release, is the way to check a file.

## Who provides the certificate

An application to SignPath Foundation, which signs open source programs, is planned. If it is accepted, this will hold from the first signed version on:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

Windows will then name SignPath Foundation as the publisher.

## Who does what

- Committers and reviewers: [PandeoF1](https://github.com/PandeoF1)
- Approvers: [PandeoF1](https://github.com/PandeoF1)

Whatever comes from anybody else, tools that write code included, is a pull request that one of them reviews before it is merged. Each release is approved by hand before it is signed: nothing signs itself. Two-factor authentication is required on GitHub and on SignPath.

## What is signed

`oedess.exe` and the installer that carries it, `oedess-x.y.z-setup.exe`, with the name and the version of the product. Nothing else, and nothing that was built elsewhere.

One part is not ours: the module that reads the temperature of Intel processors, inside `oedess.exe`, is the unmodified build of [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules), with the signature of its author. See [where it comes from](../crates/shell/pawnio/README.md).

## How a release is made

1. The version and what it changes are merged into `main`.
2. GitHub Actions checks, builds and tests it on machines that are thrown away afterwards: [`ci.yml`](../.github/workflows/ci.yml).
3. [`release.yml`](../.github/workflows/release.yml) publishes these very files, with their SHA-256. No file comes from anybody's own computer.

Signing will take place between the last two.

## Privacy policy

oedess has no account, no telemetry, and no server of its own. These are all the servers it talks to:

| Who | When | What they learn | How to stop it |
| --- | --- | --- | --- |
| GitHub ([policy](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)) | Once a day, **without being asked**, for the list of versions; then to download a new one | The address of your connection, and that oedess is asking. Not your version, nor anything about you | `updates.mode = "off"`, or Settings → Updates |
| Open-Meteo ([terms](https://open-meteo.com/en/terms)) | If you name a city for the weather | The address of your connection, and that city | Leave the city empty, as it is at first |
| The server of your calendar | If you give the private address of one | The address of your connection, and the one you gave | Take it out |
| Microsoft ([policy](https://www.microsoft.com/en-us/privacy/privacystatement)) | If you sign in to see your meetings | That oedess reads your calendar, and nothing more: it has no right to write | Sign out |

A link that you click opens in your browser, under its rules.

**Keyboard and mouse.** oedess asks Windows to be told what the keyboard and the mouse do, in any window, to answer to the Windows key, `Win+E`, Alt+Tab, screenshots, a change of keyboard layout, and a right click on a title bar. All of it is looked at as it passes, and neither written down nor sent.

**Screen.** The glass is drawn from a picture of what is behind it. That picture stays in memory, and is neither written down nor sent.

What stays on the computer: the settings, the arrangement of the desktop and the programs used last in `%APPDATA%\oedess`; the key to a Microsoft calendar, encrypted by Windows, the size of our windows, the log and the compiled shaders in `%LOCALAPPDATA%\oedess`.

## What it changes in Windows

- While it runs, the taskbar is hidden. It comes back when oedess stops, even after a crash.
- It takes the place of the Start menu, of Alt+Tab and of the bubbles of notifications. Each can be given back in the settings.
- It starts with Windows if the box is ticked in the installer or in the settings.
- A theme goes into the profiles of Firefox if you switch it on, and comes out of them when you switch it off.
- The same for Discord, by way of Vencord if you have installed it: one theme and two settings of Vencord. Discord itself is not touched.
- The temperature of Intel processors needs a small reader that runs with the rights of an administrator. It is only set up when you ask for it, after the question of Windows, and does nothing else.

To uninstall: Settings of Windows → Apps → oedess. This gives the taskbar back and takes away the program, the key to the calendar and, after the same question of Windows, the reader. The settings and the compiled shaders stay in the two folders above, and can be deleted. For the portable version, switch off what you switched on (starting with Windows, the reader), quit oedess, and delete its file.

## Something is wrong with a file

[Open an issue](https://github.com/PandeoF1/oedess/issues), with its SHA-256. Once releases are signed, misuse of the certificate can also be reported to [support@signpath.io](mailto:support@signpath.io).
