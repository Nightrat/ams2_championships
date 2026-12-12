# The dedicated server (the Server tab)

Read this before you change `game/dedicated_server.rs`, `game/server_api.rs`, `game/server_setups.rs`, `service/dedicated_server.rs` or `web/assets/server.js`.

## It belongs to no career

- **Nothing about the server is stored in a career save.** Its settings are machine-level. They live in `server_settings/` beside `config.json` (`setups::folder(config_path)`), so a test's temporary config gets its own folder. Switching, renaming or deleting a career leaves the server alone.
- **The career decides only whether the tab is shown.** `ServerStatus::show_tab` is `mode.races_online() || a server is running`. A running server keeps the tab visible in a singleplayer career, because the tab is the only place to stop it. Start, stop and the setup routes never check the career mode. The browser asks `/api/server/status` once at load and every 15 s while the tab is hidden, so a server that ends by itself hides the tab again.
- `CareerMode::races_online()` exists for the tab and nothing else. Do not use it to refuse anything.

## Files (`game/server_setups.rs`)

| File | What | Rules |
|---|---|---|
| `server.json` | `MachineSettings`: install folder, bind IP, the four ports, and `selected` (the setup Start runs) | the user's file: never written over when unreadable |
| `setups/<name>.json` | one `ServerSetup` per name | the user's file: never written over when unreadable; listed with its error |
| `server.cfg` | built from both on every start | the app's file: replaced every start |
| `lists.json` | `ServerLists` cache | a cache: replaced on every fetch, even when unreadable |
| `lua_config/`, `lua_output/` | the server's addon data | kept here so the app never writes into the Steam install |
| `logs/<stamp>.log` | one per run | the newest 20 are kept (`prune_logs`) |

- These follow the same rules as `config.json`. Reading never writes, and the tab's GET creates no folder. A leading BOM is stripped. Every write goes through `write_atomic`, a temp file renamed into place.
- **Setup names are file names.** They use the career-save rule (`saves::sanitize_name`) and are matched case-insensitively (`existing_name`), because Windows will not hold `GT3` and `gt3` side by side. A rename that changes only the case is allowed.
- **`selected` changes only through select, create, rename or delete,** never through the "This computer" form. Deleting the loaded setup loads the first readable one left. A server running the deleted setup keeps running.

## `server.cfg`

- It uses the plain `key : value` form of the server's own samples, and every value is written as JSON. `DedicatedServerCmd.exe` takes `--config <path>`; this was confirmed from the strings in the binary. It runs with its working folder set to the install, because `lua` and `web_files` are found relative to it.
- **The HTTP API is always on and always bound to `127.0.0.1`.** The app reads status and lists from it. Players need only the Steam, host and query ports. The HTTP API port must differ from the app's own `port`.
- **The API's access rules are written out in full, and every level is `accept`** (`http_api_access_filters`). Two real runs set this:
  1. **No `httpApiAccessFilters` at all:** the server has no rules, so every `private` request is refused, even from `127.0.0.1`. It logged `Rejecting request … access level 'private' which has no rules defined in the config` for every status poll and for its own web page, while the tab said "Running". The sample config's "defaults" are only its own lines.
  2. **The sample's `ip-accept` for `127.0.0.1/32`, then `reject`:** the address rule never matched. Every `private` request fell through to `reject`, which **drops the connection without an answer** (curl: "empty reply"). `public` requests under a plain `accept` worked.

  So nothing is filtered by address. **What keeps the API on this computer is `httpApiInterface : "127.0.0.1"`.** The socket listens on loopback only (checked with `Get-NetTCPConnection`). Never make that interface configurable without bringing address rules back. `httpApiExtraHeaders`, `httpApiAccessLevels`, `httpApiUsers` and `httpApiGroups` are written as `{}`, so the config has every key the sample has.
- A connection closed without any answer reads as a refusal by the access rules (`parse_response`), which points at the config rather than the parser.
- **A running server that refuses the status request says so** in the status line (`describe(…, api_error)`), so that problem cannot hide behind "Running" again.
- **Text with `"` or `\` (or a control character) is refused** (`check_text`). The server's string escaping is undocumented. If it fails to read the config it runs on its defaults, which means **no password**.
- **`sms_rotate` is left out on purpose.** It overwrites the session with its own sample rotation. The addons are `sms_base`, `sms_motd` and `sms_stats`.
- **How the session is set, a change from the first plan.** The plan was `sms_rotate`. A setup the server controls writes `controlGameSetup : true` and a `sessionAttributes` object instead. Those attributes need the server's *numeric* ids (track, class, car, enum values, flag bits). Names work only inside `sms_rotate` and Lua. So names are stored in the setup (`FULL`, `Clear`, `ABS_ALLOWED`) and turned into numbers only when the config is written (`session_attributes`).
- **The app sets some flags itself, never from the setup's flag list** (`APP_FLAGS`): `TIMED_RACE` comes from the race unit, `FORCE_SAME_VEHICLE_CLASS` and `FORCE_IDENTICAL_VEHICLES` come from the car rule, and `PASSWORD_PROTECTED` is the server's own. A car rule always sets both halves (`ServerControlsVehicle…` plus the `FORCE_…` flag). One half alone gives a lobby that looks locked and is not.
- `maxPlayerCount` is the grid when the server sets the session, and `max_players` otherwise. When the server sets the session, the grid must hold every player (`grid_size >= max_players`) and fit the track's `gridsize`.
- **Every writable session attribute the lobby shows is in the setup.** The server's own list (`/api/list/attributes/session`, with a sentence for each) is the reference. **Each session (practice, qualifying, race) has its own clock and weather** (`StageSetup`): `<Stage>DateHour`, `DateProgression`, `WeatherSlots`, `WeatherSlot1-4`, `WeatherProgression` and `LiveTrackPreset`. The prefixes are `Practice`, `Qualify` and `Race` (`SessionSetup::stages`). The rest: race date (`RaceDateYear/Month/Day`, left out when empty, so the track's own date holds), extra lap, rolling start and formation lap, mandatory stop and its tyres, scheduled FCY, refuelling (`DisablePitstopRefuelling`, inverted), damage scale, random failures, cut warnings, drive-through, pit-exit line, FCYs, pit control (`ManualPitStops`), pit speed limit, auto-advance, minimum safety rank and strength, grid layout, and qualifying's private session, stint and lap limits.
- **Every default is what a running server reported with nothing set** (all 0 or off, the hour 14, strength 100), except one clear weather slot instead of the real weather. A setting the user never touches therefore races as before.
- **Progressions are multipliers.** 0 is off (the clock or the sky stands still), and 1–60 is how many times real time. The game rounds to its own steps; the form offers only those (`PROGRESSIONS`).
- **A setting that counts only with another is sent off without it, not refused:** the formation lap without a rolling start, and the stop's tyres without a mandatory stop. The setup keeps the value, so switching the other back on brings it back. The form greys it out (`data-needs`).
- **Multi-class** (`Cars::Classes`): `VehicleClassId` is the main class, `MultiClassSlots` the count of the others (up to 3, `MAX_EXTRA_CLASSES`) and `MultiClassSlot1…` their ids, plus `FORCE_MULTI_VEHICLE_CLASS`. Every other car rule writes `MultiClassSlots : 0`.
- Every weather slot of a session is written. A slot beyond the count, or an empty one, repeats the first. The form hides those slots, so their names are never checked.
- **An enum list the cached lists lack leaves its attribute out** (`enum_value` answers `None`), so the server keeps its own value. A cache fetched before the app asked for that list would otherwise refuse every start. The next run fetches the list. The restart note then shows, because the config Start would write has changed. A name missing from a list that *is* there is still refused.
- **Handicaps per driver** (`Handicaps`, in the setup, used whoever sets up the session): success ballast in kg and power and drag scalars, by Steam ID, plus a default for everyone else. Start writes the three files of the server's samples beside `server.cfg` (`driver_ballast.json`, `driver_power_scalar.json`, `driver_drag_scalar.json`: `enabled`, the default, `drivers` by ID). The config names them by absolute path in `ballastFile`, `powerScalarFile` and `dragScalarFile`. With no handicap set, neither the files nor the keys are written. The server clamps scalars to 0.9–1.1, so the app refuses anything outside that range; it also refuses ballast over 500 kg (`MAX_BALLAST_KG`), a limit of the app's own. **The restart note also compares the files on disk** with what Start would write. The server reads them only at start, and a changed value does not change `server.cfg`.
- The status's `members` carry `steamid` (taken as a string or a number), which `ServerStatus::connected` passes on for "Add the players connected now".
- **The server has no AI skill scalars and no AI aggression.** Its only AI attribute is `OpponentDifficulty` (0–100). The program, its Lua and its web files contain no aggression or traction/brake skill name, and no session flag covers them. The form says so under AI difficulty. Those live in the game's Custom AI files, which the career's roster handles.
- **The first setups kept one hour and one weather, the race's, at the top of the session.** `read_setup` moves them into `race` (`upgrade_setup`). The file changes only when the setup is next saved.

## The lists (`game/server_api.rs`)

- **The chicken and the egg:** the numeric ids come only from a *running* server (`/api/list/tracks`, `vehicle_classes`, `vehicles`, `flags/session`, `enums/<name>`). A setup the server controls therefore cannot be started until the server has run once with the host choosing the session. `NO_LISTS` says this to the user. After that, `lists.json` lets a setup be edited while the server is stopped.
- The lists are fetched once per run (`ServerHost::lists_run`), on the first status poll that the API answers. The ids are compiled into the server, so the cache stays right until a server update, and every start refreshes it.
- **The response shapes are read defensively.** Every field is optional. A list is found bare or under `list`, an id under `id` or `value`, and the `{"result","response"}` envelope is unwrapped when present. The API is undocumented beyond its endpoint names and is labelled beta. Key names came from the binary's strings.
- `http_get` uses HTTP/1.0 with short timeouts (400 ms to connect, 3 s to read), because it runs inside the browser's status poll.

## Running it (`game/dedicated_server.rs`)

- **Start** creates the process with `CREATE_NEW_PROCESS_GROUP` and pipes stdin, stdout and stderr. The app holds stdin open and never writes to it, so the server's console sees neither keys nor an end of file. Output goes into a 1000-line ring (with sequence numbers, for `?since=`) and into the run's log file.
- **Stop** sends a Ctrl-Break to the server's process group, waits up to `STOP_GRACE` (10 s), then kills it. Group 0 is never targeted (`ask_to_stop(0)` refuses): it would hit every process on the console, the app included. The Ctrl-Break travels through the console, so the app must be a console program (it is), and the server must not get a console of its own.
- **The app owns the server.** Each server is put in a job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. However the app ends, the system closes the handle and the server goes with it.
- **A config the server cannot read gets it stopped at once.** `Failed to read server config, using the defaults` means it is running without the password. The output reader kills it, and the exit reads `ConfigRejected`.
- **Another `DedicatedServerCmd.exe` already running** (found with `tasklist`) refuses Start. Two servers cannot share the ports.
- **Restart prepares the new config before stopping the old server**, so a setup that cannot start never takes down one that is running. `restart_needed` compares the config the running server was given with the one Start would write now.
- Lock order inside `Supervisor` is `inner` then `output`. The output reader takes `output`, drops it, and only then takes `inner`.
- `find_install` reads `SteamPath` from the registry, then each library in `libraryfolders.vdf`. The tab offers the result when the setting does not point at a server.

## The browser (`server.js`)

- It holds no rules. It fills the form from `ServerView`, sends `ServerSetup` back, and prints the server's sentences. `setup_options` sorts and labels everything; `label()` turns `VISUAL_ONLY` into "Visual only".
- **Unsaved edits survive the steps that leave the setup alone:** a rename, the lists arriving, saving "This computer" (`renderServer(v, keepEdits)`). Steps that replace the form (load, new, delete) ask before throwing edits away. Start and Restart save unsaved edits first.
- `srvEl('id')` returns null for a renamed id, and the next `.value` throws. `test_every_server_tab_element_the_script_uses_is_in_the_page` checks every literal id against the page.
- **The session fields are read and filled by path, not by id.** `data-s="race.weather.0"` is `session.race.weather[0]`. `data-type` is `num`, `bool` (a checkbox, or a select of `true`/`false`) or `date` (empty is `null`). `data-choices="live_track"` fills a select from that list of `SetupOptions`. A new setting is then one element in the page, with no script change. `test_every_session_field_the_form_names_is_in_the_setup_and_its_list_in_the_options` checks every path against a default `SessionSetup` and every list against `SetupOptions`. Only the track, the cars, the race unit and the flags are handled by hand.
- **The three time-and-weather columns are written by `server_stage_columns`** in `html.rs` and passed into the page template, so the three sessions cannot drift apart.
- A select whose list the cache lacks is disabled and shows the stored value, labelled as listed once the server runs.
- **Sub-tabs:** Setup, Session, Time & weather, Rules, Drivers, This computer and Log (`srvShowSub`), with the status line and Start/Stop above them all. The first five are panels (`.srv-sub-panel`) inside the one setup form, between the setup picker and the Save button, so a save always takes every sub-tab. This computer and Log hide that whole area. The tab has its own switch rather than `initSubTabs`, which hides only panels and would leave the picker showing on This computer. Panels hide with the `hidden` attribute and carry no `display`, so they need no opt-out.
- Session, Time & weather and Rules each hold a `.srv-host-note` (the first player decides), a `.srv-lists-missing` (no lists yet) and a `.srv-session-part` (the fields); `srvShowSession` shows one of the three. `test_every_server_tab_element_the_script_uses_is_in_the_page` also checks each sub-tab button against its panel.

## Tests

- `tests/game/server_setups.rs`: config entries parsed back as JSON, attribute numbers against lists in which every flag is a power of two, every default against what a server holds unset, the old setup upgrade, and the file rules.
- `tests/game/server_api.rs`: parsing, plus `http_get` against a local listener that holds the connection open, so an answer must be taken whole from its length and not from a close.
- `tests/game/dedicated_server.rs` uses stand-in processes. `cmd /C` prints and exits. `ping` ends on a Ctrl-Break, as the server does. **No Windows tool ignores a Ctrl-Break**, so the kill test starts the test binary itself as `helper_that_ignores_ctrl_break` (ignored, and inert without its marker argument). Without a console every stop is a kill, and the tests allow for that.
- `tests/service.rs` and `tests/server.rs` never start a server. Route tests pass a `config.json` in a unique folder: the default test config sits in the shared temp folder, and so would its `server_settings/`.

## Checked against the real server (first run, 2026-12-12)

- An absolute `--config` path, and absolute `luaConfigRoot` / `luaOutputRoot`, are accepted. The addons copied their default configs into `server_settings/lua_config`.
- Piped output arrives line by line, and `Server startup finished` sets the started mark.
- Closing the app ends the server (the job object).
- **Ctrl-Break ends the server at once, but not through its own shutdown.** No shutdown lines are printed. The output ends with `Assertion Failed: Illegal termination of worker thread 'CFileWriterThread'`, which is what ExitProcess under a running worker thread looks like. Ctrl-C cannot be sent to one process group alone (Windows delivers it to the whole console, and `CREATE_NEW_PROCESS_GROUP` disables it in the child), and the API has `api/restart` but no shutdown. So a stop loses whatever the Lua addons had not saved yet, and the server stays in the Steam list until it times out. Leave this unless it turns out to matter.
- The app's own lines (start, how the run ended) are written to the run's log file as well as the tab. Before that change the log files did not say how a run ended.

- **The list endpoints match the parsers:**
  - every answer is the `{"result","response"}` envelope with the items under `response.list`;
  - tracks have `id`, `name`, `gridsize` and `default_day/month/year`;
  - classes have `value`, `name` and `translated_name`;
  - vehicles have `id`, `name` and `class`, where `class` is the class's `name`;
  - flags and enums have `value` and `name`.

  The default setup's values all exist: damage `FULL`, tyre wear and fuel `STANDARD`, penalties `FULL`, views `Any`, weather `Clear`. Tyre wear and fuel also list `X2`…`X5` (multiples of the normal rate) and `OFF`. Camera views list only `Any` (0) and `CockpitHelmet` (2).

  The other enums the setup uses exist under these names: `damage_scale`, `random_failures`, `pit_control`, `livetrack_preset`, `privatesession`, `scheduledfcy`, `online_rep` and `grid_positions`. Track names use underscores (`Adelaide_Historic`); the form and the status line show spaces, and the setup keeps the server's name.

- **`/api/session/status?attributes&members` is flat**, not split into `server` and `session` as first guessed: `{"state":"Running", "name", "joinable", "max_member_count", "attributes":{…, "SessionState":"Race", "SessionStage":"Practice1", "SessionPhase":"Green"}, "members":[{"name", "state":"Connected", "host", …}], "participants":[…]}`. `members` are the people connected and `participants` the cars on track, AI included. There is no Steam-connection field, so that warning comes only from the log. `parse_status` reads the flat shape and still accepts a split one.

## Not yet checked against the real server

- `sessionAttributes` with `controlGameSetup : true` locks the lobby to the track and cars it names, and the in-game lobby shows the per-session clock and weather as set.
- What a weather progression of 0 does with several slots.
- That the server takes absolute paths for the handicap files (the sample names them relative; the absolute Lua roots were accepted).
