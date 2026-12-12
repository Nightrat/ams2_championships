# Dedicated Server

The **Server** tab runs the **AMS2 Dedicated Server** on your computer, so people can join your online races. It is visible when a **multiplayer** career is loaded. If a server is running, the tab stays visible in any career so that you can always stop it.

The server does not belong to a career. Its settings are kept in a `server_settings` folder next to `config.json`. Switching careers leaves a running server alone. The server closes when this app closes.

The status line and the **Start**, **Restart** and **Stop** buttons are always at the top. Below them the tab has sub-tabs:

- **Setup**, **Session**, **Time & weather**, **Rules** and **Drivers:** the parts of the loaded setup. The setup picker and **Save setup** show on all five, and saving saves all of them.
- **This computer:** the install folder and ports.
- **Log:** what the server prints.

## Before you start

1. Install the **Automobilista 2 - Dedicated Server** from Steam (**Library → Tools**).
2. Open the **Server** tab. Under **This computer**, set the **Server install folder**: the folder that holds `DedicatedServerCmd.exe`. If Steam has the server in one of its libraries, the tab shows that folder; click **Use this folder** to use it.
3. Players on the internet can reach the server only if your router forwards the **Steam**, **host** and **query** ports to this computer. The defaults are 8766, 27015 and 27016. The first time the server starts, Windows Firewall asks whether to let it through.

The **HTTP API** port (9000 by default) is only for this computer. The app reads the server's status and its track and car lists through it, and nothing outside your computer can reach it. You do not need to forward it.

## Setups

A **setup** is what players see and race: the server's name and password, the most players allowed and, if you want, the track, the cars and the rules. You can keep as many setups as you like, for example one per event or per car class. Pick a setup in the **Setup** list to load it. **Start** always runs the setup that is loaded.

| Button | What it does |
|---|---|
| **New** | Creates a setup from the defaults and loads it |
| **Save as…** | Saves the form as a new setup under another name |
| **Rename** | Renames the loaded setup |
| **Delete** | Deletes the loaded setup and loads the next one |
| **Save setup** | Saves the form over the loaded setup |

A setup name may use letters, digits, spaces, `_` and `-`. The server name and password cannot contain `"` or `\`.

### Who sets up the session

- **The first player to join sets up the lobby in the game.** The server is an empty room, and the first player in chooses the track, cars and rules from inside AMS2.
- **This setup decides it.** The setup chooses everything the game's own lobby offers, in sections:
  - **Track and cars:** the track (or leave it to the host), the cars (any car, one class, several classes racing together, or everyone in the same car), the grid size, AI difficulty and where the host starts on the grid.
  - **Weekend:** the session lengths, the race in laps or minutes (with an optional extra lap after the clock), the race date, and whether the results screen moves on by itself.
  - **Time and weather, for practice, qualifying and the race separately:** the start time, how fast the clock runs (off, real time, or up to 60 times faster), the weather (the real weather at the track, or up to four slots that change from one to the next), how fast the weather moves, and how rubbered-in or wet the track starts.
  - **Qualifying:** whether drivers qualify alone, and limits on runs and laps.
  - **Race start and pit stops:** rolling start and formation lap, a mandatory stop and the tyres it must change, refuelling, and a full-course yellow at a set point.
  - **Damage, wear and fuel**, **penalties and the pit lane** (track-limit warnings, drive-throughs, the pit-exit line, full-course yellows, who drives the pit lane, the speed limit, camera views), and **who may join** (minimum safety rank and strength).
  - **Rules:** the aids and other switches the server lists.

  **Ballast and performance per driver** works in both modes. Give drivers success ballast in kg, and power and drag multipliers from 0.9 to 1.1; the first row is everyone not listed. The server knows drivers by their Steam ID. While players are connected, **Add the players connected now** fills in their IDs for you. Changes take effect at the next start or restart. The server has no AI traction or brake skill settings, only the AI difficulty.

  Every setting starts at the value the server uses when nothing is set, so a setting you leave alone races as it did before. Setups saved by an earlier version keep their race start time and weather.

The tracks, cars and settings come from the server itself. **Before a setup can decide the session, start the server once with "The first player to join sets up the lobby"**. While that server runs, the app reads its lists and keeps them. After that you can edit a setup that decides the session even while the server is stopped. Every start refreshes the lists, so they stay current after a server update. A setting whose list the app has not read yet is greyed out, and the server keeps its own value for it. It becomes available once the server has run. The note above the buttons then asks for a restart, so the setting takes effect.

## Start, Restart, Stop

- **Start** saves any unsaved changes to the loaded setup, writes the server's config and starts the server. The status line moves from *Starting* to *Running* once the server has signed in with Steam, then shows how many players are connected.
- **Restart** stops the server and starts the loaded setup again. A note above the buttons tells you when a restart is needed: when another setup is loaded, or when the settings have changed since the server started. Restart checks the new setup first, so a setup that cannot start never stops one that is running.
- **Stop** asks the server to shut down properly. If it has not gone after 10 seconds, it is ended.
- While the server runs, **Server's own web page** opens the server's built-in web page. It works on this computer only.

The app refuses to start a server if another AMS2 Dedicated Server is already running, for example one started outside the app. Two servers cannot share the ports.

If the server cannot read the config it was given, it would run on its defaults, which means **without your password**. The app stops it at once and says so.

## Server log

The **Log** sub-tab shows what the server prints. Each run is also written to `server_settings/logs`, and the newest 20 logs are kept.

## Files

Everything is in `server_settings/`, next to `config.json`:

| File | Content |
|---|---|
| `server.json` | This computer: install folder, ports, and which setup is loaded |
| `setups/<name>.json` | One file per setup |
| `server.cfg` | The config the server runs on. It is rewritten on every start, so do not edit it by hand |
| `lists.json` | The tracks, cars and settings the server listed, kept for editing while it is stopped |
| `logs/` | One log per run |

If `server.json` or a setup file cannot be read, the tab says so and the app never writes over it. Fix the file or delete it.
