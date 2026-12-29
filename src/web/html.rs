// ── HTML generation ──────────────────────────────────────────────────────────

fn generate_html() -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>AMS2 Career Championships</title>
<style>{css}</style>
</head>
<body>
<header>
  <div class="header-title">
    <h1>AMS2 Career Championships</h1>
    <!-- Shown by main.js while the game's roster file is not the one the active season was
         signed on, so it can be put right from any tab, before AMS2 is started. -->
    <button id="header-roster-btn" class="manage-btn header-roster-btn" hidden>&#9888; Restore season roster</button>
    <span id="header-roster-note" class="header-roster-note" title="Click to dismiss" hidden></span>
  </div>
  <div class="tab-bar">
    <button class="tab-btn tab-active" data-tab="live">&#9679; Live Session<span id="tab-live-warn" class="tab-warn tab-warn-bad" title="This career could not be saved — see the Live Session tab" hidden>!</span></button>
    <button class="tab-btn" data-tab="career">&#127942; Career</button>
    <button class="tab-btn" data-tab="manage">&#9881; Manage</button>
    <!-- Shown by server.js when the server says so: a multiplayer career is loaded, or a
         dedicated server is running (so it can always be stopped). -->
    <button class="tab-btn" data-tab="server" style="display:none">&#128421; Server</button>
    <button class="tab-btn" data-tab="carperf">&#128202; Car Performance</button>
    <button class="tab-btn" data-tab="driverperf">&#128100; Driver Performance</button>
  </div>
  <div class="save-switcher">
    <label class="save-switcher-label" for="save-select">Career</label>
    <select id="save-select" class="save-select"></select>
  </div>
  <!-- Config sits apart, at the right edge of the header. -->
  <div class="tab-bar">
    <button class="tab-btn" data-tab="config">&#9965; Config<span id="tab-config-warn" class="tab-warn" title="No Custom AI Drivers folder is set" hidden>!</span></button>
  </div>
</header>
<main>
  <div id="tab-career" class="tab-panel tab-panel-hidden">
    <div class="sub-tab-bar">
      <button class="sub-tab-btn sub-tab-active" data-career-sub="champs">Championships</button>
      <button class="sub-tab-btn" data-career-sub="paddock">Paddock</button>
      <button class="sub-tab-btn" data-career-sub="finances">Finances</button>
      <button class="sub-tab-btn" data-career-sub="stats">Driver Stats</button>
      <button class="sub-tab-btn" data-career-sub="tracks">Track Stats</button>
      <button id="career-export-btn" class="career-export-btn">&#128229; Download HTML</button>
    </div>
    <div id="career-sub-champs" class="sub-tab-panel">
      <div class="champ-master-detail">
        <div id="career-champ-list" class="champ-list"></div>
        <div id="career-champ-list-resize" class="champ-list-resize"></div>
        <div id="career-champ-detail" class="champ-detail"></div>
      </div>
    </div>
    <div id="career-sub-paddock" class="sub-tab-panel sub-tab-panel-hidden">
      <div id="career-paddock-container"></div>
    </div>
    <div id="career-sub-stats" class="sub-tab-panel sub-tab-panel-hidden">
      <div id="career-stats-container"></div>
    </div>
    <div id="career-sub-tracks" class="sub-tab-panel sub-tab-panel-hidden">
      <div id="career-tracks-container"></div>
    </div>
    <div id="career-sub-finances" class="sub-tab-panel sub-tab-panel-hidden">
      <div id="career-finances-container"></div>
    </div>
  </div>
  <div id="tab-live" class="tab-panel">
    <section class="live-section">
      <div id="live-status" class="live-status live-disconnected">
        <span class="live-dot"></span>
        <span id="live-status-text">Not connected — start AMS2 and open this page via the server</span>
      </div>
      <!-- The career in memory is ahead of its file: the last save failed. Filled from every
           live frame, connected or not — the recorder fails just as a race ends and AMS2
           disconnects — and first among the banners, because closing the server loses what
           it holds. -->
      <div id="live-save-warning" class="live-grid-warning live-seat-wrong live-save-warning" hidden></div>
      <!-- The checks below, folded into one line while every one shown is green and has
           nothing to press; opened by live.js (`updateLiveChecks`) the moment one is not. -->
      <details id="live-checks" class="live-checks" open hidden>
      <summary id="live-checks-summary" class="live-checks-summary" hidden></summary>
      <!-- Filled by live.js from /api/live-teams. This is the one moment a grid problem can
           still be fixed — quit to the menu, set the opponent count, start again — so it sits
           above the timing table rather than in a tab the user would have to go looking in. -->
      <div id="live-grid-warning" class="live-grid-warning" hidden></div>
      <!-- Whether the player is in the season's car. Separate from the grid banner: a wrong car
           gets the session refused, and it can only be fixed from the menu. -->
      <div id="live-seat-warning" class="live-grid-warning" hidden></div>
      <!-- Whether AMS2 has the circuit of the next round loaded, for a season raced to a
           calendar. A session at another circuit is refused for the round, so, like the car, it
           is said while the driver can still go back to the menu. -->
      <div id="live-circuit-warning" class="live-grid-warning" hidden></div>
      <!-- The game is not loading the roster the active season was signed on. Carries the one
           fix there is — copying the season's roster back — and, once that is done, the reminder
           that AMS2 only reads it when the game starts. -->
      <div id="live-roster-warning" class="live-grid-warning live-roster-warning" hidden></div>
      <!-- The active season was created on a prepared F1 season, and the livery files the game
           reads (the mod's manifest edit, the textures it names) are no longer the ones it ships.
           Same shape as the roster banner: the server's sentence, the fix, then the reminder
           that AMS2 reads liveries when it starts. -->
      <div id="live-livery-warning" class="live-grid-warning live-roster-warning" hidden></div>
      </details>
      <!-- Where the player stands in the title fight of the season being raced — the stakes of
           the session about to start. Filled by story.js when the tab opens. -->
      <div id="live-title-line" class="live-title-line" hidden></div>
      <!-- What the team wants from the coming race. Same source, same moment. -->
      <div id="live-target-line" class="live-title-line" hidden></div>
      <div id="live-info" class="live-info">
        <span id="live-session-type"></span>
        <span id="live-race-state"></span>
        <span id="live-track" class="live-track"></span>
        <span id="live-raw-states" class="live-raw-states"></span>
        <button id="live-record-btn" class="live-record-btn" disabled title="Save the current session now">&#9210; Save Session</button>
        <span id="live-record-msg" class="live-record-msg"></span>
      </div>
      <nav class="live-subnav">
        <button class="live-subtab live-subtab-active" data-sub="timing">Timing</button>
        <button class="live-subtab" data-sub="setup">Telemetry</button>
        <button id="spotter-btn" class="spotter-btn" title="Enable voice spotter">&#128362; Spotter</button>
        <select id="spotter-voice" class="spotter-voice" title="TTS voice"></select>
        <select id="spotter-focus" class="spotter-focus" title="Spotter focus: which driver to track">
          <option value="">Auto (viewed player)</option>
        </select>
      </nav>
      <div id="live-sub-timing" class="live-subpanel">
        <div class="live-body">
          <!-- Starts hidden: config.js reveals it only when show_track_map is on, so no frames
               are accumulated or drawn in the window before /api/config resolves. -->
          <canvas id="track-map" width="280" height="280" class="track-map" style="display:none"></canvas>
          <div class="grid-scroll">
            <table id="live-table" class="live-table">
              <thead>
                <tr>
                  <th data-col="0" data-type="num">Pos</th>
                  <th data-col="1" data-type="str">Driver</th>
                  <th data-col="2" data-type="num">Laps</th>
                  <th data-col="3" data-type="gap">Interval</th>
                  <th data-col="4" data-type="gap">Gap</th>
                  <th data-col="5" data-type="time">S1</th>
                  <th data-col="6" data-type="time">S2</th>
                  <th data-col="7" data-type="time">S3</th>
                  <th data-col="8" data-type="time">Best Lap</th>
                  <th data-col="9" data-type="time">Last Lap</th>
                  <th data-col="10" data-type="str">Car / Team</th>
                </tr>
              </thead>
              <tbody id="live-tbody">
                <tr><td colspan="12" class="live-empty">Waiting for session data&hellip;</td></tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>
      <div id="live-sub-setup" class="live-subpanel live-subpanel-hidden">
        <div id="setup-advice" class="setup-advice" hidden>
          <div class="setup-advice-title">Race engineer &middot; <span id="setup-advice-about"></span></div>
          <div id="setup-advice-said" class="setup-advice-said"></div>
        </div>
        <div id="setup-panel" class="setup-panel">
          <div class="setup-no-data">Connect to AMS2 to see telemetry.</div>
        </div>
      </div>
    </section>
  </div>
  <div id="tab-manage" class="tab-panel tab-panel-hidden">
    <div class="manage-layout">
      <div id="manage-new-form" class="manage-new-form" style="display:none">
        <h3>New Championship</h3>
        <div class="manage-form-row">
          <input id="new-champ-name" type="text" placeholder="Championship name" class="manage-input" style="flex:1">
          <select id="new-champ-points" class="manage-select">
            <option value="25,18,15,12,10,8,6,4,2,1">F1 Modern (25-18-15&hellip;)</option>
            <option value="10,6,4,3,2,1">F1 1991-2002 (10-6-4-3-2-1)</option>
            <option value="9,6,4,3,2,1">F1 Classic (9-6-4-3-2-1)</option>
            <option value="custom">Custom&hellip;</option>
          </select>
          <input id="new-champ-custom" type="text" placeholder="e.g. 25,18,15,12,10" class="manage-input" style="display:none;flex:1">
          <!-- Singleplayer only: manage.js fills and reveals it. A season is defined by the grid
               it is raced on, so the roster is chosen here rather than after the fact. -->
          <select id="new-champ-ai" class="manage-select" style="display:none" title="The grid this season is raced on"></select>
          <!-- The calendar. Rounds are added as they are raced, so this is the only place the
               length of a season can come from — and without it a salary has no denominator to
               be paid out across. Required wherever contracts exist; manage.js reveals it. -->
          <label id="new-champ-races-label" class="manage-inline-label" style="display:none">Races&nbsp;<input id="new-champ-races" type="number" min="1" max="99" value="15" class="manage-input manage-input-num" title="How many races the season runs. A singleplayer salary is paid out across them, and the Paddock works out the title fight from them."></label>
          <label class="manage-checkbox-label"><input type="checkbox" id="new-champ-manufacturer"> Constructor Scoring</label>
          <button id="new-champ-save" class="manage-btn manage-btn-primary">Create</button>
          <button id="new-champ-cancel" class="manage-btn">Cancel</button>
        </div>
        <!-- What picking a prepared F1 season does to the game's files, from the server. -->
        <div id="new-champ-prefab-note" class="manage-form-note" hidden></div>
      </div>
      <div class="manage-columns">
        <div class="manage-left">
          <div class="manage-left-header">
            <span>Championships</span>
            <button id="add-champ-btn" class="manage-btn manage-btn-primary">+ New</button>
          </div>
          <div id="champ-list"></div>
        </div>
        <div class="manage-right" id="manage-right">
          <div class="manage-placeholder">Select a championship or create a new one.</div>
        </div>
      </div>
      <div class="manage-danger-zone">
        <button id="purge-sessions-btn" class="manage-btn manage-btn-danger">&#x1f5d1; Delete unassigned sessions</button>
      </div>
      <div id="manage-sessions-panel" class="manage-sessions-panel" style="display:none">
        <div class="manage-sessions-header">
          <span>Available Sessions</span>
          <button id="close-sessions-btn" class="manage-btn">&#x2715; Close</button>
        </div>
        <div id="available-sessions"></div>
      </div>
    </div>
  </div>
  <div id="tab-config" class="tab-panel tab-panel-hidden">
    <div class="sub-tab-bar">
      <button class="sub-tab-btn sub-tab-active" type="button" data-cfg-sub="saves">Careers</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="general">General<span id="cfg-sub-general-warn" class="tab-warn" title="No Custom AI Drivers folder is set" hidden>!</span></button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="live">Live &amp; recording</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="ai">AI</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="contracts">Teams &amp; contracts</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="rating">Driver rating</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="classes">Class years</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="calendars">Calendars</button>
      <button class="sub-tab-btn" type="button" data-cfg-sub="liveries">Livery packs</button>
    </div>
    <!-- Careers sits outside the settings form: its inputs act at once and must not submit it. -->
    <div id="config-sub-saves" class="config-panel config-panel-wide cfg-sub-panel">
      <h2 class="config-heading">Career Save Files</h2>
      <p class="config-note">A career is <strong>singleplayer</strong> (race the AI: pick a roster, sign for a team, one season at a time)
         or <strong>multiplayer</strong> (race people: no roster, no team, no contracts, as many seasons at once as you like).
         The kind is chosen when the career is created and kept — make a new career to race the other way.</p>
      <p class="config-note">Each save is a separate career — its own championships, sessions and stats.
         A save is a folder in <code id="saves-dir-label">…</code> holding a <code>career.json</code>; recorded sessions
         always go into the active one. Track radar maps are shared by all saves.
         Change the folder under <em>General</em>.</p>
      <ul id="saves-list" class="saves-list"></ul>
      <div class="config-actions">
        <input class="config-input" id="save-new-name" type="text" placeholder="New career name" maxlength="64" />
        <select class="config-input" id="save-new-mode" title="A career keeps the kind it is created with">
          <option value="singleplayer">Singleplayer</option>
          <option value="multiplayer">Multiplayer</option>
        </select>
        <button id="save-new-btn" class="manage-btn manage-btn-primary" type="button">&#10010; New career</button>
        <span id="saves-msg" class="config-save-msg"></span>
      </div>
    </div>
    <!-- Calendars, like Careers, sits outside the settings form: it saves on its own, into
         calendars/ beside config.json, not into config.json. Filled by config.js. -->
    <div id="config-sub-calendars" class="config-panel config-panel-wide cfg-sub-panel sub-tab-panel-hidden">
      <h2 class="config-heading">Season Calendars</h2>
      <p class="config-note">A season created on a prepared F1 season is raced to its calendar: a session joins a
         round only when it was recorded at that round's circuit, where the round's stand-in drivers are set.
         Correct a round here, or give a season that ships none a calendar. <strong>Location</strong> and
         <strong>layouts</strong> must be what AMS2 reports: load the track in AMS2, then press
         <em>Use loaded track</em> on the round. No layouts accepts any layout of the circuit.
         Your calendars are kept in <code>calendars/</code> beside <code>config.json</code> and apply to every career.</p>
      <div class="config-actions">
        <select class="config-input" id="cal-season"></select>
        <span id="cal-loaded" class="config-hint"></span>
      </div>
      <p id="cal-note" class="config-note"></p>
      <!-- Stand-ins this calendar might keep off the track; the sentences are the server's. -->
      <div id="cal-warnings" class="cal-warnings" hidden></div>
      <table class="cal-table">
        <thead><tr><th>#</th><th>Round</th><th>Circuit</th><th>Location</th><th>Layouts (comma-separated)</th><th></th></tr></thead>
        <tbody id="cal-rows"></tbody>
      </table>
      <datalist id="cal-locations"></datalist>
      <datalist id="cal-layouts"></datalist>
      <div class="config-actions">
        <button id="cal-add" class="manage-btn" type="button">&#10010; Add round</button>
        <button id="cal-save" class="manage-btn manage-btn-primary" type="button">Save calendar</button>
        <button id="cal-reset" class="manage-btn manage-btn-danger" type="button" hidden>Reset to shipped</button>
        <span id="cal-msg" class="config-save-msg"></span>
      </div>
    </div>
    <!-- Livery packs, like Calendars, sits outside the settings form: it copies files and saves
         nothing. Filled by config.js; every sentence is the server's. -->
    <div id="config-sub-liveries" class="config-panel config-panel-wide cfg-sub-panel sub-tab-panel-hidden">
      <h2 class="config-heading">Livery Packs</h2>
      <p class="config-note">The prepared F1 seasons race on livery mods that are not part of AMS2: without them
         their cars do not race. Export packs every livery-mod folder they use out of this game into one zip
         file, so a new AMS2 installation can get them all with one Import. To import into another
         installation, set its Custom AI Drivers folder under <em>General</em> first.</p>
      <p id="lp-note" class="config-note"></p>
      <div id="lp-missing" class="cal-warnings" hidden></div>
      <table class="lp-table">
        <thead><tr><th>Folder</th><th>Seasons</th><th>Files</th><th>Size</th></tr></thead>
        <tbody id="lp-rows"></tbody>
      </table>
      <p id="lp-total" class="config-hint"></p>
      <h3 class="config-subheading">Export</h3>
      <div class="config-actions">
        <input class="config-input config-input-wide" id="lp-export-file" type="text" placeholder="Zip file to write, e.g. E:\ams2_liveries.zip" />
        <button id="lp-export" class="manage-btn manage-btn-primary" type="button">Export</button>
      </div>
      <h3 class="config-subheading">Import</h3>
      <div class="config-actions">
        <input class="config-input config-input-wide" id="lp-import-file" type="text" placeholder="Zip file an export wrote, e.g. E:\ams2_liveries.zip" />
        <button id="lp-import" class="manage-btn" type="button">Import</button>
      </div>
      <div class="config-actions">
        <progress id="lp-progress" max="100" value="0" hidden></progress>
        <span id="lp-msg" class="config-save-msg"></span>
      </div>
    </div>
    <!-- AI, like Careers, sits outside the settings form: it saves on its own, so the API key
         never travels with the rest of the config. The key box is never filled in by the page. -->
    <div id="config-sub-ai" class="config-panel config-panel-wide cfg-sub-panel sub-tab-panel-hidden">
      <h2 class="config-heading">AI</h2>
      <p class="config-note">Optional language models, through OpenRouter or a model running on this computer
         (Ollama, LM Studio). Both uses are off unless switched on here; without them the spotter and the story
         work as they always have. Saved to <code>config.json</code> with its own Save button.</p>
      <h3 class="config-subheading">Connection</h3>
      <div class="config-group">
        <label class="config-label" for="ai-endpoint">Endpoint</label>
        <input class="config-input config-input-wide" id="ai-endpoint" type="text" list="ai-endpoints" />
        <datalist id="ai-endpoints">
          <option value="https://openrouter.ai/api/v1">OpenRouter</option>
          <option value="http://localhost:11434/v1">Ollama on this computer</option>
          <option value="http://localhost:1234/v1">LM Studio on this computer</option>
        </datalist>
        <span class="config-hint">An OpenAI-compatible API, up to and including <code>/v1</code>.</span>
      </div>
      <div class="config-group">
        <label class="config-label" for="ai-api-key">API key</label>
        <input class="config-input config-input-wide" id="ai-api-key" type="password" autocomplete="off" spellcheck="false" />
        <span class="config-hint"><span id="ai-key-status"></span> Needed for OpenRouter; a local server usually takes none.
          The key stays on this computer and is never shown again.</span>
        <div class="config-actions">
          <button id="ai-clear-key" class="manage-btn manage-btn-danger" type="button">Remove key</button>
        </div>
      </div>
      <div class="config-group">
        <span class="config-hint" id="ai-models-note">The models the endpoint above offers.</span>
        <div class="config-actions">
          <button id="ai-models-refresh" class="manage-btn" type="button" title="Ask the endpoint for its models again">&#x21bb; Refresh models</button>
        </div>
      </div>
      <h3 class="config-subheading">Race engineer</h3>
      <div class="config-group config-group-check">
        <label class="config-label config-label-check">
          <input id="ai-engineer-enabled" type="checkbox" />
          Engineer on the radio
        </label>
        <span class="config-hint">Debriefs your qualifying and briefs you on the race in the menu before you start it, then debriefs you after the flag, in its own voice. The spotter keeps the quick calls either way, and need not be on.</span>
      </div>
      <div class="config-group">
        <label class="config-label" for="ai-engineer-model">Model</label>
        <select class="config-input config-input-wide" id="ai-engineer-model"></select>
        <span class="config-hint">A fast one: a line that arrives late is no use. The cost per race is an estimate.</span>
      </div>
      <div class="config-group">
        <label class="config-label" for="ai-engineer-voice">Voice</label>
        <select class="config-input" id="ai-engineer-voice"></select>
        <span class="config-hint">Pick a different voice from the spotter's, so you can tell who is talking.</span>
      </div>
      <h3 class="config-subheading">Story</h3>
      <div class="config-group config-group-check">
        <label class="config-label config-label-check">
          <input id="ai-story-enabled" type="checkbox" />
          A model writes the story
        </label>
        <span class="config-hint">The Paddock's story in a model's words. Off, it is written as it always has been.</span>
      </div>
      <div class="config-group">
        <label class="config-label" for="ai-story-model">Model</label>
        <select class="config-input config-input-wide" id="ai-story-model"></select>
        <span class="config-hint">Speed matters less here than the writing.</span>
      </div>
      <div class="config-group">
        <button id="ai-story-rewrite" class="manage-btn" type="button">Rewrite the story</button>
        <span class="config-hint">Forgets what the model has written for this career, so it is written again &mdash; by the model chosen above &mdash; as the Paddock is opened.</span>
      </div>
      <div class="config-actions">
        <button id="ai-save" class="manage-btn manage-btn-primary" type="button">Save</button>
        <span id="ai-msg" class="config-save-msg"></span>
      </div>
    </div>
    <!-- Every settings sub-tab is a part of one form, so one Save keeps them all. -->
    <div id="config-settings" class="config-panel sub-tab-panel-hidden">
      <p class="config-note">Changes are saved to <code>config.json</code> next to the executable, all sub-tabs at once.
         Settings marked <span class="config-restart-badge">restart</span> take effect after restarting the server.</p>
      <form id="config-form" autocomplete="off">
        <div id="config-sub-general" class="cfg-sub-panel sub-tab-panel-hidden">
        <h2 class="config-heading">General</h2>
        <div class="config-group">
          <label class="config-label" for="cfg-port">Port <span class="config-restart-badge">restart</span></label>
          <input class="config-input" id="cfg-port" name="port" type="number" min="1" max="65535" />
          <span class="config-hint">HTTP and WebSocket port (default 8080)</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-host">Host <span class="config-restart-badge">restart</span></label>
          <input class="config-input" id="cfg-host" name="host" type="text" />
          <span class="config-hint">Bind address. Use <code>0.0.0.0</code> to allow LAN access (default 127.0.0.1)</span>
        </div>
        <div class="config-group config-group-check">
          <label class="config-label config-label-check">
            <input id="cfg-open-browser" name="open_browser" type="checkbox" />
            Open in browser on start
          </label>
          <span class="config-hint">Opens this page in the default browser when the server starts</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-saves-dir">Save files folder <span class="config-restart-badge">restart</span></label>
          <input class="config-input config-input-wide" id="cfg-saves-dir" name="saves_dir" type="text" placeholder="(default: championships folder next to the executable)" />
          <span class="config-hint">Folder holding your career save files and their track layouts. Leave empty for the default. The folder is created if it does not exist; after restarting, the server opens a career from it.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-custom-ai-dir">Custom AI Drivers folder</label>
          <div id="cfg-custom-ai-dir-missing" class="config-warn" hidden><strong>!</strong> No folder is set, so this install has no rosters. Without one a singleplayer career cannot be rated, no team will make an offer, no money is earned, and the live grid shows AMS2 car models instead of team names. Point this at your AMS2 <code>UserData\CustomAIDrivers</code> folder and save.</div>
          <input class="config-input config-input-wide" id="cfg-custom-ai-dir" name="custom_ai_dir" type="text" placeholder="e.g. D:\SteamLibrary\steamapps\common\Automobilista 2\UserData\CustomAIDrivers" />
          <span class="config-hint">Folder with AMS2 Custom AI Driver XML files. Assign one to a championship (Manage tab) to show team/livery names instead of the AMS2 car class. A roster only works where the class&rsquo;s custom liveries are installed &mdash; AMS2 silently ignores an entry naming a livery it does not own. In a singleplayer career the rating, every team&rsquo;s requirement and every contract are derived from the season&rsquo;s roster, so a season raced on stock AI scores its points but cannot be judged. Race it at full grid size too: set as many opponents as the roster has cars, since your finish is judged against where your car ranks across the whole roster.</span>
        </div>
        </div>
        <div id="config-sub-classes" class="cfg-sub-panel sub-tab-panel-hidden">
        <h2 class="config-heading">Class years</h2>
        <div class="config-group">
          <label class="config-label">Class season years</label>
          <div id="cfg-class-years" class="config-class-years"></div>
          <span class="config-hint">The real-world season each class is raced in. It labels and orders the Car Performance and Driver Performance tables &mdash; nothing else reads it, so no rating, contract or result moves with it. Each box shows the built-in year greyed out; type over it to correct it, and clear it to go back. Classes AMS2 gives no year of its own &mdash; every mod, and Formula Edge (<code>FE-G1</code>), which is a fictional car and so is whatever season its liveries paint on it &mdash; are blank until you fill them in, and sort last until you do.</span>
        </div>
        </div>
        <div id="config-sub-live" class="cfg-sub-panel sub-tab-panel-hidden">
        <h2 class="config-heading">Live &amp; recording</h2>
        <div class="config-group">
          <label class="config-label" for="cfg-poll-ms">Poll interval (ms)</label>
          <input class="config-input" id="cfg-poll-ms" name="poll_ms" type="number" min="50" max="5000" />
          <span class="config-hint">Shared memory read interval for the live view (default 500 ms)</span>
        </div>
        <div class="config-group">
          <label class="config-label">Auto-record <span class="config-restart-badge">restart</span></label>
          <div class="config-check-group">
            <label class="config-label-check"><input id="cfg-record-practice" type="checkbox" /> Practice</label>
            <label class="config-label-check"><input id="cfg-record-qualify"  type="checkbox" /> Qualifying</label>
            <label class="config-label-check"><input id="cfg-record-race"     type="checkbox" /> Race</label>
          </div>
          <span class="config-hint">Which session types to save automatically when AMS2 is running</span>
        </div>
        <div class="config-group config-group-check">
          <label class="config-label config-label-check">
            <input id="cfg-show-track-map" name="show_track_map" type="checkbox" />
            Show track radar in live view
          </label>
          <span class="config-hint">Displays the track map canvas next to the timing table</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-track-map-max-points">Track radar max points</label>
          <input class="config-input" id="cfg-track-map-max-points" name="track_map_max_points" type="number" min="100" max="50000" />
          <span class="config-hint">Maximum number of unique grid cells accumulated before collection stops (default 5000)</span>
        </div>
        </div>
        <div id="config-sub-contracts" class="cfg-sub-panel sub-tab-panel-hidden">
        <h2 class="config-heading">Teams &amp; contracts</h2>
        <div class="config-group config-group-check">
          <label class="config-label config-label-check">
            <input id="cfg-enforce-team-eligibility" name="enforce_team_eligibility" type="checkbox" />
            Enforce team eligibility
          </label>
          <span class="config-hint">Only let a championship's My Team be set to a team your driver rating has earned. Turn off to keep the ratings visible without blocking anything.</span>
        </div>
        <div class="config-group config-group-check">
          <label class="config-label config-label-check">
            <input id="cfg-hide-locked-teams" name="hide_locked_teams" type="checkbox" />
            Hide locked teams
          </label>
          <span class="config-hint">Leave off to list every team in the My Team picker with what it asks for, locked ones greyed out. On, teams you cannot claim are not shown at all.</span>
        </div>
        <div class="config-group">
          <label class="config-label">Contracts</label>
          <span class="config-hint">Contracts are on for every singleplayer career and off for every multiplayer one — the career's kind decides, so there is nothing to switch here. The settings below tune the money they deal in. The ledger is on the Career tab under <em>Finances</em>.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-contract-top-salary">Salary range</label>
          <div class="config-check-group">
            <input class="config-input" id="cfg-contract-top-salary" type="number" min="1" title="Per season, quickest car" />
            <input class="config-input" id="cfg-contract-floor-salary" type="number" min="1" title="Per season, slowest car" />
          </div>
          <span class="config-hint">Per-season pay for the quickest and the slowest car on the grid. Everything between is interpolated by car pace, so the gap at the front is far larger than the gap at the back.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-champion-prize">Prize money</label>
          <div class="config-check-group">
            <input class="config-input" id="cfg-champion-prize" type="number" min="1" title="Winning the championship" />
            <input class="config-input" id="cfg-last-place-prize" type="number" min="1" title="Last of the drivers who scored" />
          </div>
          <span class="config-hint">Paid on final championship position once a season is marked Final, scaled by the size of the field. The payout is settled at the moment a season is marked Final, so changing these never moves a season the career has already finished &mdash; only the ones still to come.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-starting-balance">Starting balance</label>
          <input class="config-input" id="cfg-starting-balance" type="number" min="0" />
          <span class="config-hint">Credits a <em>newly created</em> career begins with, before it has raced anything &mdash; by default enough to buy a seat on every shipped grid, and a choice of two on most of them, so there is a way in rather than one take-it-or-leave-it. Lower it if money should not open a seat at all. It only means anything alongside <em>Sponsorship required</em>, which sets what a rating shortfall costs, so the two have to be retuned together. Recorded on the save when the career is made, so changing this never moves the balance of a career that already exists.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="cfg-contract-buy-in">Sponsorship required</label>
          <input class="config-input" id="cfg-contract-buy-in" type="number" min="0" />
          <span class="config-hint">Credits per rating point short of a team's bar that a pay driver must bring. Only the slowest third of the grid sells a seat this way — a team short of money takes the sponsorship, a front-runner has no budget hole to plug and will not have you at any price. Set to 0 to switch pay-driver seats off entirely.</span>
        </div>
        </div>
        <div id="config-sub-rating" class="cfg-sub-panel sub-tab-panel-hidden">
          <h2 class="config-heading">Driver rating tuning</h2>
          <div class="config-group">
            <span class="config-hint">A career records these when it is created and keeps them, so retuning here changes <em>new</em> careers only. Everything the rating decides &mdash; which seats were ever open, what a team asked, whether a contract could have been signed &mdash; would otherwise be rewritten backwards through seasons already raced. Use the button below to move the career you are playing onto these settings deliberately.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-starting-rating">Starting rating</label>
            <input class="config-input" id="cfg-starting-rating" name="starting_rating" type="number" min="0" max="100" step="1" />
            <span class="config-hint">Where a driver with no results sits, 0&ndash;100 (default 50). Lower it to start unproven at the back of the grid. Fades out as races accumulate &mdash; by about twenty races your results have taken over entirely.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-rating-strictness">Requirement offset</label>
            <input class="config-input" id="cfg-rating-strictness" name="rating_strictness" type="number" min="-50" max="50" step="1" />
            <span class="config-hint">Rating points added to every team&rsquo;s requirement (default 5). Negative opens the whole grid up; positive makes every seat harder. Unlike the starting rating this never fades.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-offer-margin">Offer margin</label>
            <input class="config-input" id="cfg-offer-margin" name="offer_margin" type="number" min="0" max="100" step="1" />
            <span class="config-hint">How far <em>below</em> a team&rsquo;s requirement you may sit and still be offered the seat on merit. <strong>The default is 0</strong>, so every bar is one you must clear outright: fall short at all and the seat locks, and only a back-of-the-grid team will then sell it for sponsorship. Raise it to open a middle tier &mdash; at 10, a team asking 59 takes a 50 at its ordinary rate. This shifts how far short of a bar a team will look; the requirement offset above shifts the bars themselves.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-eligibility-gates">Requirement built from</label>
            <select class="config-input" id="cfg-eligibility-gates" name="eligibility_gates">
              <option value="both">Car pace and incumbent skill (stricter wins)</option>
              <option value="grid">Car pace only</option>
              <option value="incumbent">Incumbent skill only</option>
            </select>
            <span class="config-hint">Car pace ranks teams by their performance scalars; incumbent skill asks you to beat the weaker driver already in the seat. Incumbent only leaves every seat free on a roster that declares no race_skill.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-rating-half-life">Form half-life (results)</label>
            <input class="config-input" id="cfg-rating-half-life" name="rating_half_life" type="number" min="0" max="200" step="1" />
            <span class="config-hint">Results this far back count half (default 10, counted per session type). Raise it to weigh a long career evenly, lower it to track current form &mdash; and to let the rating recover faster after an AI difficulty change. 0 disables the decay.</span>
          </div>
          <div class="config-group config-group-check">
            <label class="config-label config-label-check">
              <input id="cfg-count-retirements" name="count_retirements" type="checkbox" />
              Count retirements
            </label>
            <span class="config-hint">On, a DNF costs a point of finish rate. Off, retirements are skipped entirely &mdash; use it if AI contact is deciding your rating.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-retirement-min-laps-down">Retirement threshold (laps down)</label>
            <input class="config-input" id="cfg-retirement-min-laps-down" name="retirement_min_laps_down" type="number" min="0" max="50" step="1" />
            <span class="config-hint">Laps behind the leader before a car counts as retired rather than just lapped (default 3). Raise it for long races where being a few laps down is a bad afternoon, not a DNF; 0 leaves the distance test below to decide alone.</span>
          </div>
          <div class="config-group">
            <label class="config-label" for="cfg-retirement-distance-pct">Retirement threshold (% of distance)</label>
            <input class="config-input" id="cfg-retirement-distance-pct" name="retirement_distance_pct" type="number" min="0" max="100" step="1" />
            <span class="config-hint">A car must finish short of this share of the leader&rsquo;s distance to count as retired (default 80%). Both thresholds have to agree, so loosening either one alone only makes retirements rarer. 100% calls anything off the lead lap a retirement; 0% means nothing ever is.</span>
          </div>
          <div class="config-group">
            <div id="cfg-rating-diverged" class="config-diverged" hidden>The career you are playing is not using the settings above &mdash; it is still on the ones it was created with.</div>
            <button id="cfg-rating-adopt" class="manage-btn" type="button">Apply these settings to the current career</button>
            <span class="config-hint">Save first, then apply. This moves every rating and every team bar in the career, including the ones past seasons were judged against, so a seat you earned may read differently afterwards.</span>
            <span id="cfg-rating-adopt-msg" class="config-hint"></span>
          </div>
        </div>
        <div class="config-actions">
          <button class="manage-btn manage-btn-primary" type="submit">Save</button>
          <span id="config-save-msg" class="config-save-msg"></span>
        </div>
      </form>
    </div>
  </div>
  <div id="tab-server" class="tab-panel tab-panel-hidden">
    <div class="sub-tab-bar">
      <button class="sub-tab-btn sub-tab-active" type="button" data-srv-sub="setup">Setup</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="session">Session</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="weather">Time &amp; weather</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="rules">Rules</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="drivers">Drivers</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="computer">This computer</button>
      <button class="sub-tab-btn" type="button" data-srv-sub="log">Log</button>
    </div>
    <div class="config-panel config-panel-wide">
      <h2 class="config-heading">Dedicated Server</h2>
      <p class="config-note">Runs the AMS2 Dedicated Server on this computer, for racing people online.
         Its settings belong to no career &mdash; they are kept in <code id="srv-folder">&hellip;</code>, beside
         <code>config.json</code> &mdash; and the server closes when this app does.</p>
      <div id="srv-status" class="live-status srv-status srv-stopped">
        <span class="live-dot"></span>
        <span id="srv-status-text">Loading&hellip;</span>
      </div>
      <div id="srv-restart-note" class="config-diverged" hidden></div>
      <div class="config-actions">
        <button id="srv-start" class="manage-btn manage-btn-primary" type="button" disabled>&#9654; Start</button>
        <button id="srv-restart" class="manage-btn" type="button" disabled>&#10227; Restart</button>
        <button id="srv-stop" class="manage-btn" type="button" disabled>&#9632; Stop</button>
        <a id="srv-web" class="srv-web-link" href="#" target="_blank" rel="noopener" title="Reachable from this computer only" hidden>Server&rsquo;s own web page</a>
        <span id="srv-msg" class="config-save-msg"></span>
      </div>
    </div>
    <div id="srv-setup-area" class="config-panel config-panel-wide">
      <h2 class="config-heading">Server setup</h2>
      <p class="config-note">A setup is what players see and race: the server&rsquo;s name and password and, if the
         server decides the session, the track, the cars and the rules. Keep as many as you like &mdash; one per
         event or car class &mdash; and load the one to run. <strong>Start</strong> runs the loaded setup, saving
         the form first.</p>
      <div class="config-actions srv-setup-bar">
        <label class="config-label" for="srv-setup-select">Setup</label>
        <select id="srv-setup-select" class="config-input"></select>
        <button id="srv-setup-new" class="manage-btn" type="button">New</button>
        <button id="srv-setup-saveas" class="manage-btn" type="button">Save as&hellip;</button>
        <button id="srv-setup-rename" class="manage-btn" type="button">Rename</button>
        <button id="srv-setup-delete" class="manage-btn" type="button">Delete</button>
      </div>
      <div id="srv-setup-error" class="config-warn" hidden></div>
      <form id="srv-setup-form" autocomplete="off">
        <div id="srv-sub-setup" class="srv-sub-panel">
        <div class="config-group">
          <label class="config-label" for="srv-name">Server name</label>
          <input class="config-input config-input-wide" id="srv-name" type="text" maxlength="63" />
          <span class="config-hint">Shown in the game&rsquo;s server browser.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="srv-password">Password</label>
          <input class="config-input" id="srv-password" type="text" maxlength="63" />
          <span class="config-hint">Leave empty to let anyone join. Kept as plain text, as the server&rsquo;s own config keeps it.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="srv-max-players">Max players</label>
          <input class="config-input" id="srv-max-players" type="number" min="1" max="32" />
          <span class="config-hint">1&ndash;32, the most AMS2 races online.</span>
        </div>
        <div class="config-group config-group-check">
          <label class="config-label config-label-check">
            <input id="srv-secure" type="checkbox" />
            Check players with Steam
          </label>
          <span class="config-hint">Keeps VAC-banned accounts out. Leave it on for a server on the internet.</span>
        </div>
        <div class="config-group">
          <label class="config-label" for="srv-control">Who sets up the session</label>
          <select class="config-input config-input-wide" id="srv-control">
            <option value="host">The first player to join sets up the lobby in the game</option>
            <option value="server">This setup decides it: track, cars and rules</option>
          </select>
        </div>
        </div>
        <div id="srv-sub-session" class="srv-sub-panel" hidden>
          <p class="config-note srv-host-note" hidden>The first player to join sets this up in the game. To have the setup decide it,
             change <em>Who sets up the session</em> under <strong>Setup</strong>.</p>
          <div class="config-warn srv-lists-missing" hidden></div>
          <div class="srv-session-part">
            <h3 class="srv-subhead">Track and cars</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-track">Track</label>
                <select class="config-input" id="srv-track"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-cars-kind">Cars</label>
                <select class="config-input" id="srv-cars-kind">
                  <option value="any">Any car the players pick</option>
                  <option value="class">One class</option>
                  <option value="classes">Several classes racing together</option>
                  <option value="car">Everyone in the same car</option>
                </select>
                <select class="config-input" id="srv-class" aria-label="Class" hidden></select>
                <select class="config-input" id="srv-class-2" aria-label="Second class" hidden></select>
                <select class="config-input" id="srv-class-3" aria-label="Third class" hidden></select>
                <select class="config-input" id="srv-class-4" aria-label="Fourth class" hidden></select>
                <select class="config-input" id="srv-car" aria-label="Car" hidden></select>
                <span id="srv-classes-hint" class="config-hint" hidden>The main class and up to three more; players pick a car of any of them.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-grid">Grid size</label>
                <input class="config-input" id="srv-grid" type="number" min="1" max="32" data-s="grid_size" data-type="num" />
                <span class="config-hint">Players and AI together. Slots no player takes are filled with AI when that rule is on.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-ai">AI difficulty</label>
                <input class="config-input" id="srv-ai" type="number" min="0" max="100" data-s="ai_difficulty" data-type="num" />
                <span class="config-hint">0&ndash;100. The dedicated server has no AI aggression setting, so a setup cannot choose it.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-grid-order">Starting grid</label>
                <select class="config-input" id="srv-grid-order" data-s="grid_order" data-choices="grid_order"></select>
              </div>
            </div>
            <h3 class="srv-subhead">Weekend</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-practice">Practice (minutes)</label>
                <input class="config-input" id="srv-practice" type="number" min="0" max="600" data-s="practice_minutes" data-type="num" />
                <span class="config-hint">0 for none.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-qualify">Qualifying (minutes)</label>
                <input class="config-input" id="srv-qualify" type="number" min="0" max="600" data-s="qualify_minutes" data-type="num" />
                <span class="config-hint">0 for none.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-race">Race length</label>
                <input class="config-input" id="srv-race" type="number" min="1" max="500" data-s="race_length" data-type="num" />
                <select class="config-input" id="srv-race-unit" aria-label="Race length in">
                  <option value="laps">laps</option>
                  <option value="minutes">minutes</option>
                </select>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-extra-lap" type="checkbox" data-s="extra_lap" data-type="bool" data-needs="srv-race-unit" data-needs-value="minutes" />
                  One more lap after the clock
                </label>
                <span class="config-hint">Timed races only: the race ends a full lap after time runs out.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-race-date">Race date</label>
                <input class="config-input" id="srv-race-date" type="date" min="1900-01-01" max="2100-12-31" data-s="race_date" data-type="date" />
                <span class="config-hint">Leave empty for the track&rsquo;s own date. Sets where the sun is.</span>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-auto-advance" type="checkbox" data-s="auto_advance" data-type="bool" />
                  Move on to the next session by itself
                </label>
                <span class="config-hint">When a session ends and the host does nothing on the results screen.</span>
              </div>
            </div>
          </div>
          <span id="srv-lists-note" class="config-hint"></span>
        </div>
        <div id="srv-sub-weather" class="srv-sub-panel" hidden>
          <p class="config-note srv-host-note" hidden>The first player to join sets this up in the game. To have the setup decide it,
             change <em>Who sets up the session</em> under <strong>Setup</strong>.</p>
          <div class="config-warn srv-lists-missing" hidden></div>
          <div class="srv-session-part">
            <h3 class="srv-subhead">Time and weather</h3>
            <p class="config-hint srv-subnote">Each session has its own. With the progression off the clock and the sky stand still;
               otherwise they run that many times faster than real time. Several weather slots change from one to the next
               over the session.</p>
            <div class="srv-stages">{srv_stages}
            </div>
          </div>
        </div>
        <div id="srv-sub-rules" class="srv-sub-panel" hidden>
          <p class="config-note srv-host-note" hidden>The first player to join sets this up in the game. To have the setup decide it,
             change <em>Who sets up the session</em> under <strong>Setup</strong>.</p>
          <div class="config-warn srv-lists-missing" hidden></div>
          <div class="srv-session-part">
            <h3 class="srv-subhead">Qualifying</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-private-qualifying">On track</label>
                <select class="config-input" id="srv-private-qualifying" data-s="private_qualifying" data-choices="private_session"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-stint-limit">Runs from the pits</label>
                <input class="config-input" id="srv-stint-limit" type="number" min="0" max="15" data-s="qualify_stint_limit" data-type="num" />
                <span class="config-hint">0 for no limit, else 1&ndash;15.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-lap-limit">Laps per run</label>
                <input class="config-input" id="srv-lap-limit" type="number" min="0" max="15" data-s="qualify_lap_limit" data-type="num" />
                <span class="config-hint">0 for no limit, else 3&ndash;15, in- and out-laps included.</span>
              </div>
            </div>
            <h3 class="srv-subhead">Race start and pit stops</h3>
            <div class="srv-session-grid">
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-rolling" type="checkbox" data-s="rolling_start" data-type="bool" />
                  Rolling start
                </label>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-formation" type="checkbox" data-s="formation_lap" data-type="bool" data-needs="srv-rolling" />
                  Formation lap
                </label>
                <span class="config-hint">With a rolling start only.</span>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-mandatory-stop" type="checkbox" data-s="mandatory_pit_stop" data-type="bool" />
                  Mandatory pit stop
                </label>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-stop-tyres">Tyres the stop must change</label>
                <input class="config-input" id="srv-stop-tyres" type="number" min="0" max="4" data-s="mandatory_pit_stop_tyres" data-type="num" data-needs="srv-mandatory-stop" />
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-refuel">Refuelling</label>
                <select class="config-input" id="srv-refuel" data-s="refuelling" data-type="bool">
                  <option value="true">Allowed at pit stops</option>
                  <option value="false">Not allowed &mdash; start with the fuel to finish</option>
                </select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-scheduled-fcy">Full-course yellow</label>
                <select class="config-input" id="srv-scheduled-fcy" data-s="scheduled_fcy" data-choices="scheduled_fcy"></select>
                <span class="config-hint">One guaranteed in the race, at this point.</span>
              </div>
            </div>
            <h3 class="srv-subhead">Damage, wear and fuel</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-damage">Damage</label>
                <select class="config-input" id="srv-damage" data-s="damage" data-choices="damage"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-damage-scale">Damage scale</label>
                <select class="config-input" id="srv-damage-scale" data-s="damage_scale" data-choices="damage_scale"></select>
                <span class="config-hint">How hard a hit must be to damage or break off parts.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-failures">Random failures</label>
                <select class="config-input" id="srv-failures" data-s="random_failures" data-choices="random_failures"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-tire-wear">Tyre wear</label>
                <select class="config-input" id="srv-tire-wear" data-s="tire_wear" data-choices="tire_wear"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-fuel">Fuel use</label>
                <select class="config-input" id="srv-fuel" data-s="fuel_usage" data-choices="fuel_usage"></select>
              </div>
            </div>
            <h3 class="srv-subhead">Penalties and pit lane</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-penalties">Penalties</label>
                <select class="config-input" id="srv-penalties" data-s="penalties" data-choices="penalties"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-cuts">Track-limit warnings</label>
                <input class="config-input" id="srv-cuts" type="number" min="0" max="50" data-s="allowed_cuts" data-type="num" />
                <span class="config-hint">Cuts warned before a penalty; 0 gives no cut penalties.</span>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-drive-through" type="checkbox" data-s="drive_through_penalty" data-type="bool" />
                  Drive-through penalties
                </label>
                <span class="config-hint">Off gives time penalties instead.</span>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-pit-exit" type="checkbox" data-s="pit_exit_penalty" data-type="bool" />
                  Penalty for crossing the pit-exit line
                </label>
              </div>
              <div class="config-group config-group-check">
                <label class="config-label config-label-check">
                  <input id="srv-fcy" type="checkbox" data-s="full_course_yellows" data-type="bool" />
                  Full-course yellows
                </label>
                <span class="config-hint">After an incident, as race control sees fit.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-pit-control">Pit lane</label>
                <select class="config-input" id="srv-pit-control" data-s="pit_control" data-choices="pit_control"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-pit-speed">Pit speed limit (km/h)</label>
                <input class="config-input" id="srv-pit-speed" type="number" min="0" max="200" step="5" data-s="pit_speed_limit" data-type="num" />
                <span class="config-hint">0 keeps the track&rsquo;s own; else 40&ndash;200.</span>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-views">Camera views</label>
                <select class="config-input" id="srv-views" data-s="allowed_views" data-choices="allowed_views"></select>
              </div>
            </div>
            <h3 class="srv-subhead">Who may join</h3>
            <div class="srv-session-grid">
              <div class="config-group">
                <label class="config-label" for="srv-min-rank">Safety rank</label>
                <select class="config-input" id="srv-min-rank" data-s="min_safety_rank" data-choices="online_rank"></select>
              </div>
              <div class="config-group">
                <label class="config-label" for="srv-min-strength">Minimum strength</label>
                <input class="config-input" id="srv-min-strength" type="number" min="100" max="5000" data-s="min_strength" data-type="num" />
                <span class="config-hint">The online strength rating, 100 (anyone) to 5000.</span>
              </div>
            </div>
            <h3 class="srv-subhead">Rules</h3>
            <div id="srv-flags" class="srv-flags"></div>
          </div>
        </div>
        <div id="srv-sub-drivers" class="srv-sub-panel" hidden>
          <h3 class="srv-subhead">Ballast and performance per driver</h3>
          <p class="config-hint srv-subnote">Success ballast in kg, and power and drag as multipliers from 0.9 to 1.1 (1 leaves the car
             as it is; more drag slows it on the straights). The server matches each driver by Steam ID; everyone not
             listed gets the first row. Applies whoever sets up the session, from the next start.</p>
          <table class="srv-handicap-table">
            <thead>
              <tr><th>Driver</th><th>Steam ID</th><th>Ballast (kg)</th><th>Power</th><th>Drag</th><th></th></tr>
            </thead>
            <tbody id="srv-handicap-rows"></tbody>
          </table>
          <div class="config-actions">
            <button id="srv-handicap-add" class="manage-btn" type="button">Add a driver</button>
            <button id="srv-handicap-connected" class="manage-btn" type="button" disabled>Add the players connected now</button>
          </div>
        </div>
        <div class="config-actions">
          <button class="manage-btn manage-btn-primary" type="submit">Save setup</button>
          <span id="srv-setup-msg" class="config-save-msg"></span>
        </div>
      </form>
    </div>
    <div id="srv-sub-computer" class="config-panel config-panel-wide" hidden>
      <h2 class="config-heading">This computer</h2>
      <p class="config-note">The same whichever setup runs. Players on the internet reach the server only if your router
         forwards the Steam, host and query ports to this computer; Windows Firewall asks to let the server through the
         first time it starts.</p>
      <div id="srv-machine-error" class="config-warn" hidden></div>
      <form id="srv-machine-form" autocomplete="off">
        <div class="config-group">
          <label class="config-label" for="srv-install">Server install folder</label>
          <div id="srv-install-problem" class="config-warn" hidden></div>
          <input class="config-input config-input-wide" id="srv-install" type="text" placeholder="e.g. D:\SteamLibrary\steamapps\common\Automobilista 2 - Dedicated Server" />
          <span class="config-hint">The <em>Automobilista 2 - Dedicated Server</em> folder, holding <code>DedicatedServerCmd.exe</code>.
            Install it from Steam under Library &rarr; Tools.</span>
          <span id="srv-detected" class="config-hint" hidden>Steam has it in <code id="srv-detected-path"></code>
            <button id="srv-use-detected" class="manage-btn" type="button">Use this folder</button></span>
        </div>
        <div class="config-group">
          <label class="config-label" for="srv-bind-ip">Bind address</label>
          <input class="config-input" id="srv-bind-ip" type="text" placeholder="(every network card)" />
          <span class="config-hint">Leave empty unless this computer has several network cards and the server must use one.</span>
        </div>
        <div class="config-group srv-ports">
          <label class="config-label">Ports</label>
          <div class="config-check-group">
            <label class="config-hint">Steam <input class="config-input" id="srv-steam-port" type="number" min="1" max="65535" /></label>
            <label class="config-hint">Host <input class="config-input" id="srv-host-port" type="number" min="1" max="65535" /></label>
            <label class="config-hint">Query <input class="config-input" id="srv-query-port" type="number" min="1" max="65535" /></label>
            <label class="config-hint">HTTP API <input class="config-input" id="srv-http-port" type="number" min="1" max="65535" /></label>
          </div>
          <span class="config-hint">Steam 8766, host 27015 and query 27016 by default &mdash; forward those three. The HTTP API (9000) only
            ever answers this computer: the app reads the server&rsquo;s status and its track and car lists from it.</span>
        </div>
        <div class="config-actions">
          <button class="manage-btn manage-btn-primary" type="submit">Save</button>
          <span id="srv-machine-msg" class="config-save-msg"></span>
        </div>
      </form>
    </div>
    <div id="srv-sub-log" class="config-panel config-panel-wide" hidden>
      <h2 class="config-heading">Server log</h2>
      <p class="config-note">What the server prints. Every run is also written to <code>logs</code> in the settings folder.</p>
      <pre id="srv-log" class="srv-log"></pre>
    </div>
  </div>
  <div id="tab-carperf" class="tab-panel tab-panel-hidden">
    <div id="carperf-container"></div>
  </div>
  <div id="tab-driverperf" class="tab-panel tab-panel-hidden">
    <div id="driverperf-container"></div>
  </div>
</main>
<script>{js_utils}</script>
<script>{js_telemetry}</script>
<script>{js_track_map}</script>
<script>{js_live}</script>
<script>{js_career}</script>
<script>{js_manage}</script>
<script>{js_contracts}</script>
<script>{js_story}</script>
<script>{js_config}</script>
<script>{js_saves}</script>
<script>{js_server}</script>
<script>{js_carperf}</script>
<script>{js_driverperf}</script>
<script>{js_main}</script>
</body>
</html>"##,
        css = CSS,
        js_utils = JS_UTILS,
        js_telemetry = JS_TELEMETRY,
        js_track_map = JS_TRACK_MAP,
        js_live = JS_LIVE,
        js_career = JS_CAREER,
        js_manage = JS_MANAGE,
        js_contracts = JS_CONTRACTS,
        js_story = JS_STORY,
        js_config = JS_CONFIG,
        js_saves = JS_SAVES,
        js_server = JS_SERVER,
        srv_stages = server_stage_columns(),
        js_carperf = JS_CARPERF,
        js_driverperf = JS_DRIVERPERF,
        js_main = JS_MAIN,
    )
}

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn build_base_html() -> String {
    generate_html()
}

/// The Server tab's time-and-weather column for each session of the weekend — alike but for the
/// session, so written once here. `server.js` reads every field by its `data-s` path.
fn server_stage_columns() -> String {
    let mut out = String::new();
    for (key, title) in [
        ("practice", "Practice"),
        ("qualifying", "Qualifying"),
        ("race", "Race"),
    ] {
        let slots: String = (1..=4)
            .map(|n| {
                format!(
                    "\r\n                <select class=\"config-input\" id=\"srv-{key}-weather-{n}\" \
                     data-s=\"{key}.weather.{i}\" data-choices=\"weather\" data-slot=\"{n}\" \
                     aria-label=\"{title} weather, slot {n}\"></select>",
                    i = n - 1
                )
            })
            .collect();
        let select = |id: &str, label: &str, field: &str, choices: &str, num: bool| {
            format!(
                "\r\n              <div class=\"config-group\">\
                 \r\n                <label class=\"config-label\" for=\"srv-{key}-{id}\">{label}</label>\
                 \r\n                <select class=\"config-input\" id=\"srv-{key}-{id}\" \
                 data-s=\"{key}.{field}\"{} data-choices=\"{choices}\"></select>",
                if num { " data-type=\"num\"" } else { "" }
            )
        };
        out.push_str(&format!(
            "\r\n            <div class=\"srv-stage\" data-stage=\"{key}\">\
             \r\n              <h4 class=\"srv-stage-title\">{title}</h4>\
             {hour}\r\n              </div>\
             {time}\r\n              </div>\
             {weather}{slots}\r\n              </div>\
             {weather_time}\r\n              </div>\
             {rubber}\r\n              </div>\
             \r\n            </div>",
            hour = select("hour", "Start time", "start_hour", "hours", true),
            time = select("time", "Time progression", "time_progression", "progressions", true),
            weather = select("slots", "Weather", "weather_slots", "weather_slots", true),
            weather_time = select(
                "weather-time",
                "Weather progression",
                "weather_progression",
                "progressions",
                true
            ),
            rubber = select("rubber", "Track surface", "live_track", "live_track", false),
        ));
    }
    out
}

// ── Styles ───────────────────────────────────────────────────────────────────

const CSS: &str = include_str!("assets/style.css");

// ── Scripts ──────────────────────────────────────────────────────────────────

const JS_UTILS: &str = include_str!("assets/utils.js");
const JS_TELEMETRY: &str = include_str!("assets/telemetry.js");
const JS_TRACK_MAP: &str = include_str!("assets/track_map.js");
const JS_LIVE: &str = include_str!("assets/live.js");
const JS_CAREER: &str = include_str!("assets/career.js");
const JS_MANAGE: &str = include_str!("assets/manage.js");
const JS_CONTRACTS: &str = include_str!("assets/contracts.js");
const JS_STORY: &str = include_str!("assets/story.js");
const JS_CONFIG: &str = include_str!("assets/config.js");
const JS_SAVES: &str = include_str!("assets/saves.js");
const JS_SERVER: &str = include_str!("assets/server.js");
const JS_CARPERF: &str = include_str!("assets/car_performance.js");
const JS_DRIVERPERF: &str = include_str!("assets/driver_performance.js");
const JS_MAIN: &str = include_str!("assets/main.js");

#[cfg(test)]
#[path = "../tests/web/assets.rs"]
mod tests;
