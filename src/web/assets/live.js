// ── Live session ──────────────────────────────────────────────────────────────
var liveSort = { col: -1, asc: true };

function liveSortVal(cell, type) {
  var text = cell.textContent.trim();
  if (text === '\u2014' || text === '') return type === 'str' ? '\uffff' : Infinity;
  if (type === 'num')  return parseFloat(text) || 0;
  if (type === 'time') {
    var c = text.indexOf(':');
    if (c >= 0) return parseInt(text, 10) * 60 + parseFloat(text.slice(c + 1));
    return parseFloat(text) || Infinity;
  }
  if (type === 'gap') {
    if (text === 'Fastest') return 0;
    return parseFloat(text.replace('+', '')) || Infinity;
  }
  return text.toLowerCase();
}

function applyLiveSort() {
  if (liveSort.col < 0) return;
  var table = document.getElementById('live-table');
  if (!table) return;
  var headers = table.tHead.rows[0].cells;
  var type = headers[liveSort.col].dataset.type;
  var tbody = table.tBodies[0];
  var rows = Array.from(tbody.rows);
  var asc = liveSort.asc;
  rows.sort(function (a, b) {
    var av = liveSortVal(a.cells[liveSort.col], type);
    var bv = liveSortVal(b.cells[liveSort.col], type);
    if (av < bv) return asc ? -1 : 1;
    if (av > bv) return asc ? 1 : -1;
    return 0;
  });
  rows.forEach(function (r) { tbody.appendChild(r); });
}

// ── Live sub-tabs (Timing / Telemetry) ────────────────────────────────────────
(function initLiveSubTabs() {
  document.querySelectorAll('.live-subtab').forEach(function (btn) {
    btn.addEventListener('click', function () {
      document.querySelectorAll('.live-subtab').forEach(function (b) { b.classList.remove('live-subtab-active'); });
      document.querySelectorAll('.live-subpanel').forEach(function (p) { p.classList.add('live-subpanel-hidden'); });
      btn.classList.add('live-subtab-active');
      var panel = document.getElementById('live-sub-' + btn.dataset.sub);
      if (panel) panel.classList.remove('live-subpanel-hidden');
    });
  });
}());

// ── Live table column sort ────────────────────────────────────────────────────
(function initLiveTableSort() {
  var table = document.getElementById('live-table');
  if (!table) return;
  var headers = table.tHead.rows[0].cells;
  Array.from(headers).forEach(function (th) {
    if (!th.dataset.col) return;
    th.style.cursor = 'pointer';
    th.addEventListener('click', function () {
      var col = +th.dataset.col;
      liveSort.asc = (col === liveSort.col) ? !liveSort.asc : (th.dataset.type === 'num' ? false : true);
      liveSort.col = col;
      Array.from(headers).forEach(function (h) { h.classList.remove('sort-asc', 'sort-desc'); });
      th.classList.add(liveSort.asc ? 'sort-asc' : 'sort-desc');
      applyLiveSort();
    });
  });
}());

var liveTeams   = { teams: {}, player_team: null }; // driver → historic team name, from the Custom AI file
var liveTeamsKey = null; // track and layout at the last lookup, used to refresh the team names
// Cars on track at the last lookup. The warning is about how many of them there are, so it has
// to be re-asked when that changes — a lobby fills up, and an AI grid is only complete once the
// session loads.
var liveGridSize = -1;
var liveViewed = null; // the car AMS2's camera was on at the last lookup

function loadLiveTeams() {
  fetch('/api/live-teams')
    .then(function (r) { return r.json(); })
    .then(function (t) {
      liveTeams = { teams: t.teams || {}, player_team: t.player_team };
      renderGridStatus(t.grid);
      renderSeatStatus(t.seat);
      // The next round's circuit: red when wrong, as a wrong car — the session will be refused.
      renderStatusBox('live-circuit-warning', t.circuit, 'live-seat-wrong');
      renderRosterStatus(t.roster);
      renderHeaderRoster(t.roster);
      renderLiveryStatus(t.liveries);
    })
    .catch(function () {});
}

// Set once the season's roster has been copied back, until dismissed. The copy only reaches the
// track once AMS2 has been restarted, and nothing the server can see says when that has happened —
// so the reminder stays up rather than vanishing the moment the files agree.
var liveRosterRestored = false;

// The banner saying the game will not load the roster the active season was signed on, with the
// button that copies it back. The sentence is the server's.
function renderRosterStatus(roster) {
  renderRosterBox(roster);
  updateLiveChecks();
}

function renderRosterBox(roster) {
  var box = document.getElementById('live-roster-warning');
  if (!box) return;
  if (roster && roster.text) {
    liveRosterRestored = false;
    box.hidden = false;
    box.className = 'live-grid-warning live-roster-warning';
    box.innerHTML = '<span class="live-grid-warning-icon">&#9888;</span>' +
      '<span class="live-grid-warning-text">' + esc(roster.text) + '</span>' +
      '<button class="manage-btn live-roster-btn" data-champ="' + esc(roster.champ_id) + '">' +
        'Copy season roster to AMS2</button>';
    return;
  }
  if (liveRosterRestored) {
    box.hidden = false;
    box.className = 'live-grid-warning live-grid-ok live-roster-warning';
    box.innerHTML = '<span class="live-grid-warning-icon">&#10003;</span>' +
      '<span class="live-grid-warning-text">The season’s roster is now the file AMS2 loads. ' +
        '<strong>Restart AMS2</strong> — quit the game and start it again — because it only ' +
        'reads its Custom AI files when it starts.</span>' +
      '<button class="manage-btn live-roster-dismiss">OK</button>';
    return;
  }
  box.hidden = true;
  box.textContent = '';
}

// Set once the season's livery files have been written back, until dismissed: AMS2 reads them
// when it starts, which the server cannot see.
var liveLiveriesRestored = false;

// The banner saying the game's livery files are not the ones the active season's prepared F1
// season ships, with the button that writes them back when the app can. The sentence is the
// server's.
function renderLiveryStatus(liveries) {
  renderLiveryBox(liveries);
  updateLiveChecks();
}

function renderLiveryBox(liveries) {
  var box = document.getElementById('live-livery-warning');
  if (!box) return;
  if (liveries && liveries.text) {
    liveLiveriesRestored = false;
    box.hidden = false;
    box.className = 'live-grid-warning live-roster-warning';
    box.innerHTML = '<span class="live-grid-warning-icon">&#9888;</span>' +
      '<span class="live-grid-warning-text">' + esc(liveries.text) + '</span>' +
      (liveries.restorable
        ? '<button class="manage-btn live-livery-btn" data-champ="' + esc(liveries.champ_id) + '">' +
            'Restore season liveries</button>'
        : '');
    return;
  }
  if (liveLiveriesRestored) {
    box.hidden = false;
    box.className = 'live-grid-warning live-grid-ok live-roster-warning';
    box.innerHTML = '<span class="live-grid-warning-icon">&#10003;</span>' +
      '<span class="live-grid-warning-text">The season’s livery files are back in the game. ' +
        '<strong>Restart AMS2</strong> — it only reads liveries when it starts.</span>' +
      '<button class="manage-btn live-livery-dismiss">OK</button>';
    return;
  }
  box.hidden = true;
  box.textContent = '';
}

// Delegated: the banner is rebuilt on every lookup.
document.addEventListener('click', function (e) {
  var restore = e.target.closest && e.target.closest('.live-livery-btn');
  if (restore) {
    restore.disabled = true;
    fetch('/api/championships/' + encodeURIComponent(restore.dataset.champ) + '/liveries/restore',
          { method: 'POST' })
      .then(function (r) {
        return r.json().then(function (body) { return { ok: r.ok, body: body }; });
      })
      .then(function (r) {
        if (!r.ok) { alert(r.body.error || 'Could not restore the liveries.'); restore.disabled = false; return; }
        liveLiveriesRestored = true;
        loadLiveTeams();
      })
      .catch(function () { alert('Could not restore the liveries.'); restore.disabled = false; });
    return;
  }
  if (e.target.closest && e.target.closest('.live-livery-dismiss')) {
    liveLiveriesRestored = false;
    renderLiveryStatus(null);
  }
});

// Delegated: the banner is rebuilt on every lookup.
document.addEventListener('click', function (e) {
  var copy = e.target.closest && e.target.closest('.live-roster-btn');
  if (copy) {
    copy.disabled = true;
    fetch('/api/championships/' + encodeURIComponent(copy.dataset.champ) + '/roster/restore',
          { method: 'POST' })
      .then(function (r) {
        return r.json().then(function (body) { return { ok: r.ok, body: body }; });
      })
      .then(function (r) {
        if (!r.ok) { alert(r.body.error || 'Could not copy the roster.'); copy.disabled = false; return; }
        liveRosterRestored = true;
        loadLiveTeams();
      })
      .catch(function () { alert('Could not copy the roster.'); copy.disabled = false; });
    return;
  }
  if (e.target.closest && e.target.closest('.live-roster-dismiss')) {
    liveRosterRestored = false;
    renderRosterStatus(null);
  }
});

// The banner saying whether the player is in the season's car. Same shape as the grid one, but
// a wrong car is red: the session will be refused, not merely judged on the wrong scale.
function renderSeatStatus(status) {
  renderStatusBox('live-seat-warning', status, 'live-seat-wrong');
}

// The banner above the timing table. The sentence is the server's — the same one the Manage and
// Career tabs show — so this only decides how it looks.
//
// It says so when the grid is *right* as well as when it is wrong. An empty space cannot tell
// the driver whether the grid was checked and passed or never checked at all, and this is the
// one screen where knowing that still lets them do something about it.
function renderGridStatus(status) {
  renderStatusBox('live-grid-warning', status, '');
}

function renderStatusBox(id, status, badClass) {
  var box = document.getElementById(id);
  if (!box) return;
  if (!status || !status.text) { box.hidden = true; box.textContent = ''; updateLiveChecks(); return; }
  box.hidden = false;
  box.className = 'live-grid-warning ' + (status.ok ? 'live-grid-ok' : badClass);
  box.innerHTML = '<span class="live-grid-warning-icon">' +
      (status.ok ? '&#10003;' : '&#9888;') +
    '</span>' +
    '<span class="live-grid-warning-text">' + esc(status.text) + '</span>';
  updateLiveChecks();
}

// The checks' fold. Folded when every banner shown is green with nothing to press — the
// restart reminders after a copy-back are green but carry an OK button, so they stay open;
// opened, with no summary to fold it by, the moment one is not. It folds only on the change
// to all-green, so a driver who opens it to read the checks is not shut on every lookup.
var liveChecksState = null; // 'none' | 'ok' | 'bad' at the last update

function updateLiveChecks() {
  var details = document.getElementById('live-checks');
  var summary = document.getElementById('live-checks-summary');
  if (!details || !summary) return;
  var shown = Array.from(details.querySelectorAll('.live-grid-warning'))
    .filter(function (b) { return !b.hidden; });
  var allOk = shown.every(function (b) {
    return b.classList.contains('live-grid-ok') && !b.querySelector('button');
  });
  var state = shown.length === 0 ? 'none' : (allOk ? 'ok' : 'bad');
  details.hidden = state === 'none';
  if (state === 'ok') {
    summary.hidden = false;
    summary.innerHTML = '<span class="live-grid-warning-icon">&#10003;</span> All checks OK' +
      ' <span class="live-checks-count">(' + shown.length + ')</span>';
    if (liveChecksState !== 'ok') details.open = false;
  } else {
    summary.hidden = true;
    details.open = true;
  }
  liveChecksState = state;
}

// ── A career that could not be saved ──────────────────────────────────────────
// The recorder saves with nobody waiting on an answer, so a session it could not write would
// otherwise be known only to the server's console, and lost when the server closes. Every frame
// says whether the career in memory is ahead of its file; this shows it on the Live tab, with
// the one thing to do about it, and as a red "!" on the tab's button so it is seen from any tab.
// The reason is the server's sentence.
//
// Rebuilt only when the reason changes: a frame arrives several times a second, and a button
// replaced between press and release never receives the click.
var liveSaveErrorShown = null;

function renderSaveError(reason) {
  reason = reason || null;
  if (reason === liveSaveErrorShown) return;
  liveSaveErrorShown = reason;
  var badge = document.getElementById('tab-live-warn');
  if (badge) badge.hidden = !reason;
  var box = document.getElementById('live-save-warning');
  if (!box) return;
  if (!reason) { box.hidden = true; box.textContent = ''; return; }
  box.hidden = false;
  box.innerHTML = '<span class="live-grid-warning-icon">&#9888;</span>' +
    '<span class="live-grid-warning-text">NOT SAVED — the latest changes to this career, ' +
      'including any session just recorded, are only in memory, and closing the server now ' +
      'loses them. Fix the problem below, then save.' +
      '<span class="live-save-reason">' + esc(reason) + '</span></span>' +
    '<button class="manage-btn live-save-btn">Save now</button>';
}

// Delegated, like the roster banner's buttons. On success the banner goes at once rather than
// on the next frame; on failure the next frame carries the new reason, and the alert says it now.
document.addEventListener('click', function (e) {
  var btn = e.target.closest && e.target.closest('.live-save-btn');
  if (!btn) return;
  btn.disabled = true;
  fetch('/api/career/save', { method: 'POST' })
    .then(function (r) {
      return r.json().then(function (body) { return { ok: r.ok, body: body }; });
    })
    .then(function (r) {
      if (r.ok) { renderSaveError(null); return; }
      btn.disabled = false;
      alert(r.body.error || 'Could not save the career.');
    })
    .catch(function () { btn.disabled = false; alert('Could not save the career.'); });
});

var SESSION_NAMES = ['', 'Practice', 'Test', 'Qualify', 'Formation Lap', 'Race', 'Time Attack'];
var RACE_NAMES    = ['', 'Not Started', 'Racing', 'Finished', 'DSQ', 'Retired', 'DNF'];

function processLiveData(d) {
      // Before anything that returns early: a failed save matters most just after a race, when
      // AMS2 has disconnected and the rest of this function has nothing to draw.
      renderSaveError(d.save_error);
      var statusEl   = document.getElementById('live-status');
      var statusTxt  = document.getElementById('live-status-text');
      var infoEl     = document.getElementById('live-info');
      var liveBody   = document.getElementById('live-tbody');
      var sessType   = document.getElementById('live-session-type');
      var raceState  = document.getElementById('live-race-state');
      var trackEl    = document.getElementById('live-track');
      var rawStates  = document.getElementById('live-raw-states');
      var recordBtn  = document.getElementById('live-record-btn');
      if (!statusEl || !liveBody) return;

      if (!d.connected || d.game_state < 2) {
        renderGridStatus(null);
        renderSeatStatus(null);
        liveGridSize = -1;
        statusEl.className = 'live-status live-disconnected';
        statusTxt.textContent = 'Not connected \u2014 start AMS2 to see live data';
        infoEl.style.visibility = 'hidden';
        if (recordBtn) recordBtn.disabled = true;
        liveBody.innerHTML = '<tr><td colspan="11" class="live-empty">Waiting for session data\u2026</td></tr>';
        return;
      }

      statusEl.className = 'live-status live-connected';
      // The server's own test, the one the record route refuses with — see `recordable`.
      if (recordBtn) recordBtn.disabled = !d.can_record;
      statusTxt.textContent = 'Connected';
      sessType.textContent = SESSION_NAMES[d.session_state] || ('Session ' + d.session_state);
      // race_state is only meaningful for race sessions
      raceState.textContent = d.session_state === 5 ? (RACE_NAMES[d.race_state] || '') : '';
      if (trackEl) trackEl.textContent = d.track_location || '';
      if (rawStates) rawStates.textContent =
        'game:' + d.game_state + '  session:' + d.session_state + '  race:' + d.race_state;
      infoEl.style.visibility = '';

      if (!d.participants || d.participants.length === 0) {
        liveBody.innerHTML = '<tr><td colspan="11" class="live-empty">No active participants</td></tr>';
        return;
      }
      updateSpotterFocus(d.participants);

      // ── Team names ────────────────────────────────────────────────────────
      // Resolved server-side from the active championship's Custom AI Driver file; refreshed when
      // the session moves to another track, since that is when the active championship is likely
      // to have been switched too.
      // The viewed car too: AMS2 can point it at an AI while the session loads, and the
      // server falls back to it for a career that has not yet recorded the player's name.
      var viewed = d.participants.filter(function (p) { return p.is_player; })
        .map(function (p) { return p.name; })[0] || '';
      // The layout too: the circuit banner judges it, and Monza 1971 and 1991 share a location.
      var trackKey = d.track_location + '|' + d.track_variation;
      if (liveTeamsKey !== trackKey || liveGridSize !== d.participants.length ||
          liveViewed !== viewed) {
        liveTeamsKey = trackKey;
        liveGridSize = d.participants.length;
        liveViewed = viewed;
        loadLiveTeams();
      }

      // Same order as recorded results: Custom AI livery, then the player's manual
      // team override, then whatever car name AMS2 reports.
      function fmtTeam(p) {
        var team = liveTeams.teams[p.name] ||
          (p.is_player ? liveTeams.player_team : null) || p.car_name;
        return team ? esc(team) : '—';
      }

      // ── Interval (gap to car ahead) — computed in Rust ───────────────────
      function fmtInterval(p) {
        if (p.interval_gap_secs < 0) return '<span class="live-gap-leader">Leader</span>';
        if (p.interval_gap_secs === 0 && p.interval_gap_laps === 0) return '<span class="no-time">\u2014</span>';
        if (p.interval_gap_laps > 0) return '+' + p.interval_gap_laps + (p.interval_gap_laps === 1 ? ' Lap' : ' Laps');
        return '+' + p.interval_gap_secs.toFixed(3);
      }

      // ── Gap to fastest lap, and the sector cells ──────────────────────────
      // The session's best lap comes with the frame (`session_best`, 0 = nobody has one yet),
      // and so does every sector cell (`sectors`), already chosen and coloured.
      var best = d.session_best || {};
      var bestLap = best.lap || 0;
      var sectors = d.sectors || [];

      function fmtGap(p) {
        if (bestLap <= 0 || p.fastest_lap_time <= 0) return '<span class="no-time">\u2014</span>';
        var delta = p.fastest_lap_time - bestLap;
        if (delta < 0.001) return '<span class="live-gap-leader">Fastest</span>';
        return '+' + delta.toFixed(3);
      }

      var SECTOR_CLASS = { best: 'live-sector-best', personal: 'live-sector-pb', plain: 'live-sector' };
      function fmtSector(cell) {
        if (!cell || cell.time <= 0) return '<span class="no-time">\u2014</span>';
        return '<span class="' + SECTOR_CLASS[cell.mark] + '">' + fmtLapTime(cell.time) + '</span>';
      }

      liveBody.innerHTML = d.participants.map(function (p, i) {
        var s = sectors[i] || [];
        var pos = p.race_position > 0 ? p.race_position : '\u2014';
        var rowCls = p.is_player ? ' class="player-row"' : '';
        var nameSuffix = p.is_player ? ' <span class="player-tag">YOU</span>' : '';
        return '<tr' + rowCls + '>' +
          '<td class="live-pos">'  + pos + '</td>' +
          '<td class="live-name">' + p.name + nameSuffix + '</td>' +
          '<td class="live-num">'  + p.laps_completed + '</td>' +
          '<td class="live-gap">'  + fmtInterval(p) + '</td>' +
          '<td class="live-gap">'  + fmtGap(p) + '</td>' +
          '<td class="live-time">' + fmtSector(s[0]) + '</td>' +
          '<td class="live-time">' + fmtSector(s[1]) + '</td>' +
          '<td class="live-time">' + fmtSector(s[2]) + '</td>' +
          '<td class="live-time">' + fmtLapTime(p.fastest_lap_time) + '</td>' +
          '<td class="live-time">' + fmtLapTime(p.last_lap_time) + '</td>' +
          '<td class="live-team">' + fmtTeam(p) + '</td>' +
          '</tr>';
      }).join('');
      applyLiveSort();
      tmUpdate(d);
      updateSetupPanel(d);
}

// ── Spotter ───────────────────────────────────────────────────────────────────
var spotterActive = false;

(function () {
  // The saved voice can only be selected once the list holds it, and the list (a PowerShell
  // call) usually arrives after the status — so the selection waits for both.
  var voicesReq = fetch('/api/spotter/voices').then(function (r) { return r.json(); }).then(function (voices) {
    var sel = document.getElementById('spotter-voice');
    if (!sel) return;
    sel.innerHTML = '<option value="">Default voice</option>';
    voices.forEach(function (v) {
      var opt = document.createElement('option');
      opt.value = v;
      opt.textContent = v;
      sel.appendChild(opt);
    });
  }).catch(function () {});

  var statusReq = fetch('/api/spotter').then(function (r) { return r.json(); }).then(function (d) {
    spotterActive = !!d.enabled;
    var btn = document.getElementById('spotter-btn');
    if (btn) {
      btn.classList.toggle('spotter-active', spotterActive);
      btn.title = spotterActive ? 'Spotter on — click to disable' : 'Enable voice spotter';
    }
    return d;
  }).catch(function () { return null; });

  Promise.all([voicesReq, statusReq]).then(function (res) {
    var d = res[1];
    var sel = document.getElementById('spotter-voice');
    if (sel && d && d.voice) sel.value = d.voice;
  });

  var btn = document.getElementById('spotter-btn');
  if (!btn) return;
  btn.addEventListener('click', function () {
    spotterActive = !spotterActive;
    btn.classList.toggle('spotter-active', spotterActive);
    btn.title = spotterActive ? 'Spotter on — click to disable' : 'Enable voice spotter';
    fetch('/api/spotter', {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enabled: spotterActive })
    });
  });
}());

// ── Spotter voice selection ───────────────────────────────────────────────────
(function () {
  var sel = document.getElementById('spotter-voice');
  if (!sel) return;
  sel.addEventListener('change', function () {
    fetch('/api/spotter', {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ voice: sel.value || null })
    });
  });
}());

// ── Spotter focus (multiplayer player selection) ──────────────────────────────
var spotterFocusNames = [];
(function () {
  var sel = document.getElementById('spotter-focus');
  if (!sel) return;
  sel.addEventListener('change', function () {
    var name = sel.value || null;
    fetch('/api/spotter', {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ player: name })
    });
  });
}());

function updateSpotterFocus(participants) {
  var sel = document.getElementById('spotter-focus');
  if (!sel || !participants) return;
  var names = participants.map(function (p) { return p.name; }).sort();
  var namesKey = names.join('\x00');
  if (namesKey === spotterFocusNames.join('\x00')) return;
  spotterFocusNames = names;
  var current = sel.value;
  while (sel.options.length > 1) sel.remove(1);
  names.forEach(function (n) {
    var opt = document.createElement('option');
    opt.value = n;
    opt.textContent = n;
    sel.appendChild(opt);
  });
  if (names.indexOf(current) >= 0) sel.value = current;
}

// ── WebSocket connection with auto-reconnect ──────────────────────────────────
var liveWs = null;
var liveWsRetry = null;

function connectLiveWs() {
  if (liveWs || !location.host) return;
  var ws = new WebSocket('ws://' + location.host + '/ws');
  liveWs = ws;

  ws.onmessage = function (e) {
    try {
      var d = JSON.parse(e.data);
      processLiveData(d);
    } catch (_) {}
  };

  ws.onclose = ws.onerror = function () {
    liveWs = null;
    if (!liveWsRetry) {
      liveWsRetry = setTimeout(function () {
        liveWsRetry = null;
        connectLiveWs();
      }, 2000);
    }
  };
}

connectLiveWs();

// ── Manual save session button ────────────────────────────────────────────────
(function () {
  var btn = document.getElementById('live-record-btn');
  var msg = document.getElementById('live-record-msg');
  if (!btn) return;
  var timer = null;
  btn.addEventListener('click', function () {
    btn.disabled = true;
    if (msg) { msg.textContent = ''; msg.className = 'live-record-msg'; }
    fetch('/api/record-session', { method: 'POST' })
      .then(function (r) { return r.json().then(function (j) { return { ok: r.ok, j: j }; }); })
      .then(function (res) {
        if (msg) {
          msg.textContent = res.ok ? 'Saved.' : (res.j.error || 'Error');
          msg.className = 'live-record-msg' + (res.ok ? '' : ' live-record-msg-error');
        }
        if (timer) clearTimeout(timer);
        timer = setTimeout(function () { if (msg) { msg.textContent = ''; } }, 3000);
      })
      .catch(function () {
        if (msg) { msg.textContent = 'Request failed.'; msg.className = 'live-record-msg live-record-msg-error'; }
      });
  });
}());
