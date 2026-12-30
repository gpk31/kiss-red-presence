# Microsoft Store listing text (English)

## Product name
kiss.red Discord presence

## Short description (max 100 characters)
Show your kiss.red card or your music in Discord. Tiny, quiet, starts with Windows.

## Description
kiss.red Discord presence puts your kiss.red card inside Discord. Design it once on kiss.red (photo, icon, title and bio), type your username in the app, and it appears on your Discord profile as a rich presence.

- Your card: the photo, title and bio you set in kiss.red Studio, with your kiss.red link.
- Your music: show the song, artist and cover art that is playing on your PC, with an optional progress bar.
- Tiny and quiet: a small icon next to the clock. Click it for a compact panel. The window closes when you are done.
- Starts with Windows if you turn it on in Settings > Apps > Startup.
- Open source (MIT), no accounts, no ads, no tracking.

You need the Discord desktop app open on the same PC. The kiss.red card is optional: you can also use it for music only.

## Features (bullets, up to 20)
- Your kiss.red card inside Discord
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
setup.png, card.png, music.png. These are renders of the app's panel with sample data.

## Notes for certification ("Notes for certification" box)
Open-source tray app (https://github.com/gpk31/kiss-red-presence). To test: open the app, type any kiss.red username that has a public card, press Save. Discord desktop must be running to see the status. The app contains no login.

## Justification for the restricted capability `runFullTrust`
The app is a classic Win32 desktop program (written in Rust), not a UWP app, so it must run as full trust. It needs it to:
1. talk to the Discord desktop app through Discord's local named pipe (`\\.\pipe\discord-ipc-0`), which sandboxed apps cannot open;
2. show a system tray (notification area) icon and a compact window;
3. read the Windows media session (the song that is playing) through the built-in tools of Windows (PowerShell, curl);
4. show its own small window (an embedded Edge WebView2 view) from the tray icon. The app opens no network port.
It requests no other capability (no broad file access, no microphone, camera or location).

## Startup task
The package declares a startup task, disabled by default. The user can turn it on in Settings > Apps > Startup. The app never turns it on by itself.
