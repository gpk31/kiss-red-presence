# Privacy policy: kiss.red Discord presence

Last updated: 30 December 2026

kiss.red Discord presence is a small open-source program that shows your kiss.red card, or the music you are playing, in your Discord profile. This page says exactly what it does with data.

**What stays on your computer**
- Your settings (username, mode, options) are saved in one file on your own computer. They are never uploaded.
- The song that is playing is read on your computer (Windows media controls, Spotify or Music on Mac, or a media player on Linux). It is only used to build the Discord status.

**What the app sends, and where**
- **Discord:** the status text, your card text and picture links are handed to the Discord app running on your computer. Discord then shows them under its own privacy policy.
- **kiss.red:** about once a minute the app asks kiss.red for the public card of the username you typed (`api.kiss.red`). That request contains only the username. kiss.red may keep ordinary server logs of requests.
- **kiss.red, finding your account:** the app can look up your kiss.red username from your linked Discord account. For this it sends your Discord user id (which the Discord app tells it) to kiss.red. kiss.red answers only for members who switched their Discord card on, returns only the username, and does not store the id from this request. These lookups are limited to 30 per hour per network.
- **kiss.red, updates:** every few hours the app asks kiss.red whether a new version exists (`kiss.red/get/presence`). The answer is signed, and the app only installs a file whose signature and checksum match. Nothing about you is sent. You can turn this off in the panel (Update by itself).
- **kiss.red, connecting the app:** you can connect the app to your kiss.red account. The app opens kiss.red Studio, you approve the connection there, and the app receives a private connection code. kiss.red keeps only a one-way hash of that code and the time it was made, at most 5 per member. You can disconnect in the app or with "Disconnect all apps" in Studio, which deletes them.
- **kiss.red, editing your card in the app:** when you edit or save a card, picture, counter or couple request in the app's panel, the app sends it to kiss.red with the connection code, exactly as Studio does. Pictures are checked on kiss.red like any upload. Nothing is sent until you press save, choose a picture or send a request.
- **kiss.red, card days:** once a day, after the app has really shown your card in Discord, it sends the connection code to kiss.red so the day can be counted for the presence badge (30 days). kiss.red stores your account number and the day, and deletes days older than 60 days. Nothing else is sent. Without a connection the days are not counted.
- **Apple search (optional):** if "Find cover art" is on and you show music, the song title and artist are sent to Apple's public iTunes Search to find a cover picture. Turn the option off to stop this.

**What the app does not do**
- No accounts, no analytics, no advertising, no tracking, no selling or sharing of data.
- It never reads your Discord messages, friends or servers.
- Game mode only checks, on your computer, whether the window in front is full screen, so the card can be hidden while you play. Nothing about it is stored or sent.

**Deleting data:** uninstall the app and delete its settings folder (`kiss-red-presence` in your user settings folder). The card you made on kiss.red is managed in kiss.red Studio; deleting your kiss.red account also deletes your cards, pictures, shown days, couple pairing and app connections, and Studio's data download includes them. The kiss.red privacy notice at https://kiss.red/privacy has the full details.

**Contact:** write to us through https://kiss.red
