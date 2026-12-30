# Privacy policy: kiss.red Discord presence

Last updated: 30 December 2026

kiss.red Discord presence is a small open-source program that shows your kiss.red card, or the music you are playing, in your Discord profile. This page says exactly what it does with data.

**What stays on your computer**
- Your settings (username, mode, options) are saved in one file on your own computer. They are never uploaded.
- The song that is playing is read on your computer (Windows media controls, Spotify or Music on Mac, or a media player on Linux). It is only used to build the Discord status.

**What the app sends, and where**
- **Discord:** the status text, your card text and picture links are handed to the Discord app running on your computer. Discord then shows them under its own privacy policy.
- **kiss.red:** about once a minute the app asks kiss.red for the public card of the username you typed (`api.kiss.red`). That request contains only the username. kiss.red may keep ordinary server logs of requests.
- **kiss.red, finding your account:** when no username is set, the app sends your Discord user id (which the Discord app tells it) to kiss.red once, to find the kiss.red account linked to it. kiss.red answers only for members who switched their Discord card on, and returns only the username.
- **kiss.red, updates:** every few hours the app asks kiss.red whether a new version exists (`kiss.red/get/presence`). The answer is signed, and the app only installs a file whose signature and checksum match. Nothing about you is sent. You can turn this off in the panel (Update by itself).
- **kiss.red, card days:** when you press Connect, the app opens a kiss.red page where you confirm, then keeps a revocable sign-in key on this PC (in the config file). Once a day, after the app has really shown your card in Discord, it sends that key to kiss.red so the day can be counted for the presence badge (30 days). You can disconnect in the app or in Studio at any time. Nothing else is sent.
- **Apple search (optional):** if "Find cover art" is on and you show music, the song title and artist are sent to Apple's public iTunes Search to find a cover picture. Turn the option off to stop this.

**What the app does not do**
- No accounts, no analytics, no advertising, no tracking, no selling or sharing of data.
- It never reads your Discord messages, friends or servers.

**Deleting data:** uninstall the app and delete its settings folder (`kiss-red-presence` in your user settings folder). The card you made on kiss.red is managed in kiss.red Studio.

**Contact:** write to us through https://kiss.red
