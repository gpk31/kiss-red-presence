# kiss.red Discord presence

A tiny open-source app for Windows (about 0.3 MB). It runs quietly in the background and shows **your kiss.red card inside Discord**: photo, small icon, title, bio and a timer, like a game or a song. It can also show the **music playing on your PC** as a "Listening to ..." card.

You design the card on kiss.red in **Studio > Rich presence** (live Discord preview). The card is public only while "Show my card in Discord" is on. `kiss.red/<username>` is always added (hover the photo, and a button under the card).

## Install

1. Download the app from kiss.red (Studio > Discord, top of the page) and double-click it. It updates itself after that.
2. The app's small panel opens. Press **Connect**, confirm on kiss.red (or type the short code shown in the panel into Studio, Discord tab, in any browser where you are signed in). "Start with Windows" is on by default.
3. Keep the Discord desktop app open. Your card appears on your Discord profile within a minute. Close the page whenever you like; the app keeps running. Open the exe again any time to get the page back (settings, status, quit).

Windows may show a "SmartScreen" warning because the file is not code-signed: choose *More info → Run anyway*. The source is small and open (`src/`).

Remove it: open the page and press *Quit*, turn off "Start with Windows", delete the exe (or run `kiss-red-presence.exe --startup-off`).

## Why not a Windows service?

A real service runs without a user, outside your desktop session, and needs admin rights. Discord and the Windows "now playing" information live inside your session, so a service could not reach them. This app is a per-user background program that starts when you sign in (no admin rights needed), which does the same job.

## Editing your card

After you connect, the panel has three tabs. **Card** edits the title, bio, photo, icon, second button and timed display of each card (up to five). **Extras** has the view counter, the together counter and the couple card. **Settings** has what to show, music options and startup. Studio on kiss.red still offers the same editor.

## Settings

The app sits as a small icon next to the clock (system tray). Click it and a small panel rises above the icon (no browser, no web address; it uses the Microsoft Edge WebView2 Runtime that comes with Windows 10/11). Right click the icon for Open / Quit. Settings are saved in `%APPDATA%\kiss-red-presence\config.json`. A short log is in `log.txt` next to it, which you can send along if something does not work.

| setting | meaning |
| --- | --- |
| account | the kiss.red account you connected (the username comes from it and cannot be typed) |
| What to show | your Studio card (default), the music playing on this PC, or music while playing and your card otherwise |
| cover art | looks up the album cover for music |
| progress bar | shows a progress bar instead of the elapsed timer (music) |
| apps | only show music from apps whose name contains this text, e.g. `spotify` |

## Privacy

- Card mode reads only your public card from `api.kiss.red`. Connecting stores a random key on this PC (kiss.red keeps only its hash); once a day the app sends that key so your card's "days shown" counts for the badge. You can disconnect in the panel or in Studio.
- Title, bio and images go to your own Discord app on this PC (local connection) and show on your Discord profile, as with any rich presence.
- Music mode: cover lookup sends the song title and artist to Apple's public iTunes Search API. Turn it off on the page.
- Never asks for your Discord password or token. No analytics. The only secret stored is the kiss.red connection key. Web requests use the `curl.exe` that comes with Windows 10 and 11, so the app has no network libraries inside.
- The page checks that requests come from this PC (Host and Origin checks, JSON only), so a website cannot change your settings.

## Build

`cargo test` runs the tests (Linux). The Windows exe is built by `.github/workflows/build.yml` with `cargo build --release` (size-optimised). Music reading uses a hidden PowerShell and the Windows media APIs.

MIT licence.

## Mac and Linux

The same code builds for Mac (Apple Silicon) and Linux; both are on kiss.red (Studio > Discord).

- **Mac:** unzip `kiss-red-presence-mac.zip`, drag *kiss.red presence* to Applications, open it. It is not signed with an Apple Developer certificate, so the first time macOS says it cannot verify the app: open System Settings > Privacy & Security, scroll down and press "Open Anyway" (on older macOS: right click the app > Open). It lives in the menu bar. Music: Spotify and Apple Music are read through AppleScript; macOS asks once to allow it.
- **Linux:** needs GTK3 and the AppIndicator library (on GNOME the "AppIndicator" shell extension). Music needs `playerctl`. Unpack, run `./kiss-red-presence-linux`.
