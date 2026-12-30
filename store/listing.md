# Microsoft Store listing text (English)

## Product name
kiss.red Discord presence

## Short description (max 100 characters)
Show your kiss.red card or your music in Discord. Tiny, quiet, starts with Windows.

## Description
kiss.red Discord presence puts your kiss.red card inside Discord. Press Connect in the app, confirm on kiss.red, then design your card right in the app (photo, icon, title, bio, even several cards). It appears on your Discord profile as a rich presence.

- Your card: the photo, title and bio you set in kiss.red Studio, with your kiss.red link. Up to five cards, timed cards, themes, a couple card and a together counter.
- Your music: show the song, artist and cover art that is playing on your PC, with an optional progress bar, or the song together with your card.
- Tiny and quiet: a small icon next to the clock. Click it for a compact panel. It hides itself while a game is fullscreen if you ask it to.
- Starts with Windows if you turn it on in Settings > Apps > Startup.
- Open source (MIT), no ads. It never asks for your Discord password or token.

You need the Discord desktop app open on the same PC and a free kiss.red account. Music-only mode works without an account.

## Features (bullets, up to 20)
- Your kiss.red card inside Discord, several cards and timed cards
- Music status with cover art and progress bar
- System tray icon and compact panel
- Very small and light on your PC
- Open source

## Search terms
discord, rich presence, status, music, kiss.red

## Category
Social (or Utilities & tools)

## Privacy policy URL
https://github.com/gpk31/kiss-red-presence/blob/main/PRIVACY.md

## Support / website
https://github.com/gpk31/kiss-red-presence

## Age rating notes
No user-generated content inside the app, no purchases, no ads. The card text shown comes from the user's own kiss.red account.

## Screenshots (1366x768, in store/screenshots)
card.png, extras.png, music.png. These are renders of the app's panel with sample data.

## Notes for certification ("Notes for certification" box)
Open-source tray app (https://github.com/gpk31/kiss-red-presence). To test: open the app, choose Music in the panel, play a song in any media player, and Discord desktop (running) shows it. The kiss.red card needs a free kiss.red account: press Connect, confirm on kiss.red. A test account can be provided on request. The app itself has no login form and never handles a Discord login.

## Justification for the restricted capability `runFullTrust`
The app is a classic Win32 desktop program (written in Rust), not a UWP app, so it must run as full trust. It needs it to:
1. talk to the Discord desktop app through Discord's local named pipe (`\\.\pipe\discord-ipc-0`), which sandboxed apps cannot open;
2. show a system tray (notification area) icon and a compact window;
3. read the Windows media session (the song that is playing) through the built-in tools of Windows (PowerShell, curl);
4. show its own small window (an embedded Edge WebView2 view) from the tray icon. The app opens no network port.
It requests no other capability (no broad file access, no microphone, camera or location).

## Startup task
The package declares a startup task, disabled by default. The user can turn it on in Settings > Apps > Startup. The app never turns it on by itself.
