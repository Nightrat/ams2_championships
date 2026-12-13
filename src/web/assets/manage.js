// ── Manage tab ────────────────────────────────────────────────────────────────
var manageState = { champs: [], sessions: [], customAiFiles: [], customAiLabels: {}, prefabs: [], selectedId: null, currentRidx: 0 };

// The label the server gave a Custom AI file, or the bare name for one it did not list.
function aiFileLabel(f) {
  return manageState.customAiLabels[f] || f;
}

function loadManage() {
  Promise.all([
    fetch('/api/championships').then(function (r) { return r.json(); }),
    fetch('/api/sessions').then(function (r) { return r.json(); }),
    fetch('/api/custom-ai-files').then(function (r) { return r.json(); }).catch(function () { return []; }),
    fetch('/api/prefab-rosters').then(function (r) { return r.json(); }).catch(function () { return []; })
  ]).then(function (results) {
    manageState.champs = results[0] || []; // already in display order
    manageState.sessions = results[1] || [];
    // Each file comes with the server's label for it (the file and the season its roster says it is).
    manageState.prefabs = results[3] || [];
    var active = manageState.champs.find(function (c) { return c.status === 'Active'; });
    manageState.selectedId = active ? active.id : (manageState.champs[0] ? manageState.champs[0].id : null);
    renderChampList();
    if (manageState.selectedId) renderChampDetail(manageState.selectedId);
    // The live grid's team names come from the active championship's Custom AI file, so every
    // edit made here can change them — switching which championship is Active most of all. This
    // is the one funnel every championship mutation already passes through, so refreshing from
    // here means the Live tab can never be left showing the previous season's teams.
    loadLiveTeams();
  }).catch(function () {
    var right = document.getElementById('manage-right');
    if (right) right.innerHTML = '<div class="manage-placeholder">Management requires the server binary \u2014 open this page via <code>ams2_championship_server</code>.</div>';
  });
}

function renderChampList() {
  var el = document.getElementById('champ-list');
  if (!el) return;
  if (!manageState.champs.length) {
    el.innerHTML = '<div class="manage-empty">No championships yet.</div>';
    return;
  }
  function statusColourClass(status) {
    return status === 'Final' ? 'status-final' : status === 'Progress' ? 'status-progress' : 'status-active';
  }
  // A singleplayer career has one unfinished season at a time, so "Progress" — started, but not
  // the current one — has nothing to distinguish. Its whole state machine is the season being
  // raced and then the season being over, which is one button, not a three-way choice.
  var sp = careerMode === 'singleplayer';
  el.innerHTML = manageState.champs.map(function (c) {
    var sel = c.id === manageState.selectedId ? ' selected' : '';
    var control;
    if (sp) {
      control = c.status === 'Final'
        ? '<span class="champ-list-status status-final">Finished</span>'
        : '<button class="champ-list-finish" data-cid="' + esc(c.id) + '"' +
          ' title="Close the season: it pays out, and the next one can be created">Finish</button>';
    } else {
      var opts = ['Active', 'Progress', 'Final'].map(function (s) {
        return '<option' + (s === c.status ? ' selected' : '') + '>' + s + '</option>';
      }).join('');
      control = '<select class="champ-list-status ' + statusColourClass(c.status) +
        '" data-cid="' + esc(c.id) + '">' + opts + '</select>';
    }
    return '<div class="champ-list-item' + sel + '" data-id="' + esc(c.id) + '">' +
      '<span class="champ-list-name">' + esc(c.name) + '</span>' +
      // A finished season is read-only, its name included.
      (c.status === 'Final' ? '' :
        '<button class="champ-rename-btn" data-cid="' + esc(c.id) + '" title="Rename">&#9998;</button>') +
      control +
      '</div>';
  }).join('');
  el.querySelectorAll('.champ-list-finish').forEach(function (btn) {
    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      // Final is terminal in singleplayer, so this is the one irreversible thing the Manage tab
      // does — and it is what pays the season out.
      if (!confirm('Finish this season? It pays out and cannot be reopened.')) return;
      patchChamp(btn.dataset.cid, { status: 'Final' });
    });
  });
  el.querySelectorAll('.champ-list-item').forEach(function (item) {
    item.addEventListener('click', function () {
      manageState.selectedId = item.dataset.id;
      renderChampList();
      renderChampDetail(item.dataset.id);
    });
  });
  el.querySelectorAll('.champ-list-status').forEach(function (sel) {
    sel.addEventListener('click', function (e) { e.stopPropagation(); });
    sel.addEventListener('change', function (e) {
      e.stopPropagation();
      sel.className = 'champ-list-status ' + statusColourClass(sel.value);
      patchChamp(sel.dataset.cid, { status: sel.value });
    });
  });
  el.querySelectorAll('.champ-rename-btn').forEach(function (btn) {
    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      var item = btn.closest('.champ-list-item');
      var nameSpan = item.querySelector('.champ-list-name');
      var original = nameSpan.textContent;
      var input = document.createElement('input');
      input.className = 'champ-list-rename-input';
      input.value = original;
      nameSpan.replaceWith(input);
      btn.style.display = 'none';
      input.focus();
      input.select();
      var committed = false;
      function commit() {
        if (committed) return;
        committed = true;
        var newName = input.value.trim();
        if (newName && newName !== original) {
          patchChamp(btn.dataset.cid, { name: newName });
        } else {
          input.replaceWith(nameSpan);
          btn.style.display = '';
        }
      }
      function cancel() {
        if (committed) return;
        committed = true;
        input.replaceWith(nameSpan);
        btn.style.display = '';
      }
      input.addEventListener('keydown', function (ev) {
        if (ev.key === 'Enter')  commit();
        if (ev.key === 'Escape') cancel();
      });
      input.addEventListener('blur', commit);
    });
  });
}

function renderChampDetail(id) {
  var champ = manageState.champs.find(function (c) { return c.id === id; });
  var right = document.getElementById('manage-right');
  if (!champ || !right) return;

  var rounds = champ.rounds || [];

  // The roster and the seat are both committed once the championship has a session: either
  // change would rewrite the meaning of results already scored, so the server refuses them too.
  var started = rounds.some(function (r) { return (r.session_ids || []).length > 0; });
  // A finished season is read-only — the server refuses every change but its status — so it is
  // shown as values, with no inputs and no buttons.
  var finished = champ.status === 'Final';

  // The server only lists files whose name AMS2 recognises as a car class, so an assigned file can
  // be absent from it — one assigned before this filter existed, or renamed since. Dropping it
  // would render an assignment that is still scoring results as "None", so it is added back.
  var aiFiles = manageState.customAiFiles.slice();
  var aiUnread = !!champ.custom_ai_file && aiFiles.indexOf(champ.custom_ai_file) === -1;
  if (aiUnread) aiFiles.push(champ.custom_ai_file);
  var aiOptions = '<option value="">None</option>' +
    aiFiles.map(function (f) {
      var label = f === champ.custom_ai_file && aiUnread ? f + ' (not read by AMS2)' : aiFileLabel(f);
      return '<option value="' + esc(f) + '"' + (f === champ.custom_ai_file ? ' selected' : '') + '>' + esc(label) + '</option>';
    }).join('');
  // The roster is chosen when a singleplayer season is created and kept: every result is scored
  // against that grid. Multiplayer has no roster at all.
  var aiLocked = careerMode !== 'unset' || started;
  var aiHint = careerMode === 'multiplayer'
    ? 'A multiplayer career races people — there is no Custom AI roster.'
    : careerMode === 'singleplayer'
    ? 'Chosen when the season was created. A season is defined by the grid it is raced on.'
    : started
    ? 'Locked in: the championship has started. Remove its assigned sessions to change the roster.'
    : manageState.customAiFiles.length
      ? 'Only files named after a car class AMS2 knows are listed — the game ignores any other name. Driver names matching a <name> entry show its livery/team name instead of the AMS2 car class.'
      : 'No .xml files named after a known car class. Set a Custom AI Drivers folder in the Config tab; a file must be named exactly as the class AMS2 registers it.';
  // A player team is only checkable against a Custom AI roster, so without a file assigned the
  // field is disabled and the server keeps player_team null — that is also what switches
  // session enforcement off.
  var hasAi = !!champ.custom_ai_file;
  // Multiplayer has no roster and no team; singleplayer has both, but the seat comes from a
  // signed contract rather than this picker. Only an unset career still picks a team by hand.
  var mpCareer = careerMode === 'multiplayer';
  var spCareer = careerMode === 'singleplayer';
  var teamLocked = mpCareer || spCareer || !hasAi || started;
  var playerTeamHint = mpCareer
    ? 'A multiplayer career races people — there is no roster and no team.'
    : spCareer
      ? 'Your seat comes from the contract you sign, below.'
      : !hasAi
        ? 'Assign a Custom AI Drivers file first — its roster is what your seat is checked against.'
        : started
          ? 'Locked in: the championship has started. Remove its assigned sessions to change teams.'
          : 'AMS2 exposes no livery field. Your seat is inferred from the car you drove plus which roster drivers are on the grid, and sessions that contradict it are rejected.';

  var roundsHtml = rounds.length === 0
    ? '<div class="manage-empty">No rounds yet. Click \u201c+ Add Round\u201d to create one.</div>'
    : rounds.map(function (round, rIdx) {
        // A finished season keeps only the rounds that were run.
        if (finished && !(round.session_ids || []).length) return '';
        var roundSessions = (round.session_ids || [])
          .map(function (sid) { return manageState.sessions.find(function (s) { return s.id === sid; }); })
          .filter(Boolean);

        var sessionCards = roundSessions.map(function (s) {
          var typeLabel = SESSION_TYPE_LABELS[s.session_type] || '?';
          // Filled in by loadGridCheck once the check comes back; the id is what it keys on.
          return '<div class="session-card" data-grid-session="' + esc(s.id) + '">' +
            '<div class="session-card-info">' +
              '<span class="session-type-badge">' + typeLabel + '</span>' +
              '<span class="session-track">' + fmtTrack(s) + '</span>' +
              '<span class="session-date">' + fmtDate(s.recorded_at) + '</span>' +
              (s.car_name ? '<span class="session-car">' + esc(s.car_name) + '</span>' : '') +
              '<span class="session-drivers">' + s.results.length + ' drivers</span>' +
              '<span class="session-winner">\u{1f3c6} ' + esc(s.winner || '—') + '</span>' +
            '</div>' +
            (finished ? '' :
            '<button class="manage-btn manage-btn-danger session-remove-btn"' +
              ' data-cid="' + esc(champ.id) + '" data-ridx="' + rIdx + '" data-sid="' + esc(s.id) + '">Remove</button>') +
            '<div class="session-grid-note" hidden></div>' +
            '</div>';
        }).join('') || '<div class="manage-empty">No sessions in this round.</div>';

        return '<div class="round-block">' +
          '<div class="round-block-header">' +
            // The calendar's event and circuit are added by loadCalendar, for a season with one.
            '<span class="round-block-title" data-ridx="' + rIdx + '">Round ' + (rIdx + 1) + '</span>' +
            (finished ? '' :
            '<button class="manage-btn manage-btn-primary show-sessions-btn" data-ridx="' + rIdx + '">+ Add Session</button>' +
            '<button class="manage-btn manage-btn-danger round-remove-btn" data-cid="' + esc(champ.id) + '" data-ridx="' + rIdx + '">Remove Round</button>') +
          '</div>' +
          '<div class="round-block-sessions">' + sessionCards + '</div>' +
          '</div>';
      }).join('');

  if (finished) {
    renderFinishedChampDetail(right, champ, roundsHtml, mpCareer);
    loadGridCheck(champ.id);
    loadCalendar(champ.id);
    if (spCareer) loadOffers(champ.id);
    return;
  }

  right.innerHTML =
    '<div class="champ-detail">' +
    '<div class="champ-detail-header">' +
      '<input class="manage-input champ-name-input" value="' + esc(champ.name) + '" data-id="' + esc(champ.id) + '">' +
      '<button class="manage-btn manage-btn-danger champ-delete-btn" data-id="' + esc(champ.id) + '">Delete</button>' +
    '</div>' +
    '<div class="champ-detail-meta">' +
      '<label>Points&nbsp;<input class="manage-input champ-points-input" value="' + esc(champ.points_system.join(',')) + '" data-id="' + esc(champ.id) + '" size="32" title="Comma-separated points per finishing position"></label>' +
      // Not locked by the first session the way the roster and the seat are: the wage is capped
      // and never topped up, so resizing the calendar only changes the instalments still to
      // come. It is also how a season created before calendars existed starts paying per race.
      // Every mode gets it: the title fight on the Paddock needs to know how many races are left.
      '<label title="' + (spCareer
        ? 'How many races the season runs. Your salary is paid out across them, one instalment per race, and the Paddock works out the title fight from it.'
        : 'How many races the season runs. The Paddock works out the title fight from it.') + '">Races&nbsp;' +
        '<input type="number" min="1" max="99" class="manage-input manage-input-num champ-races-input" value="' + (champ.planned_rounds || '') + '" placeholder="—">' +
      '</label>' +
      '<label class="manage-checkbox-label"><input type="checkbox" class="champ-manufacturer-check"' + (champ.manufacturer_scoring ? ' checked' : '') + '> Constructor Scoring</label>' +
      // A multiplayer career has no roster and no team, so both pickers are left out rather
      // than shown disabled — a dead control that explains why it is dead is still dead.
      (mpCareer ? '' :
      '<label title="' + esc(aiHint) + '">Custom AI Drivers&nbsp;' +
        '<select class="manage-select champ-custom-ai-select"' + (aiLocked ? ' disabled' : '') + '>' + aiOptions + '</select>' +
      '</label>') +
      // Teams are picked, never typed: a free-text seat could name a team that is not in the
      // roster at all, which the rating cannot judge and so would silently never be enforced.
      // Options arrive from loadPlayerTeamOptions; until then only the current value is listed.
      (mpCareer ? '' :
      '<label title="' + esc(playerTeamHint) + '">My Team&nbsp;' +
        '<select class="manage-select champ-player-team-select"' + (teamLocked ? ' disabled' : '') + '>' +
          '<option value="">' + (hasAi ? '(none)' : 'needs a Custom AI file') + '</option>' +
          (champ.player_team
            ? '<option value="' + esc(champ.player_team) + '" selected>' + esc(champ.player_team) + '</option>'
            : '') +
        '</select>' +
      '</label>' +
      '<span class="config-hint" id="player-team-rating"></span>') +
      // The one car of the team this season is raced in: chosen when signing, or — for a
      // season with no contract — stored once the assigned sessions show it. Every session
      // must be in this car.
      (champ.player_seat
        ? '<span class="champ-player-seat" title="Chosen when you signed (or shown by the first sessions). A session driven in any other car is refused.">' +
            'My Car&nbsp;<strong>' + esc(champ.player_seat.seat) + '</strong>' +
            (champ.player_seat.replaces ? ' in place of ' + esc(champ.player_seat.replaces) : '') +
            ' &#128274;</span>'
        : '') +
    '</div>' +
    // Filled by loadOffers when contracts are switched on; empty otherwise, so the team picker
    // above stays the whole story for anyone not using them.
    // Which team of this grid continues which of last season's, filled by loadLineage. Sits above
    // the offers because they are built on it: it decides whether last season's team renews.
    (spCareer ? '<div id="champ-lineage-panel"></div>' : '') +
    '<div id="champ-contract-panel"></div>' +
    // Whether this season's recorded sessions were actually raced on its roster. Empty when
    // there is nothing to say, so a season raced properly shows no panel at all.
    '<div id="champ-grid-panel"></div>' +
    '<div class="champ-rounds-header">' +
      '<span>Rounds&nbsp;(' + rounds.length + ')</span>' +
      '<span class="config-hint champ-calendar-next" hidden></span>' +
      '<button class="manage-btn manage-btn-primary add-round-btn" data-cid="' + esc(champ.id) + '">+ Add Round</button>' +
    '</div>' +
    '<div class="champ-rounds-list">' + roundsHtml + '</div>' +
    '</div>';

  right.querySelector('.champ-name-input').addEventListener('blur', function () {
    patchChamp(champ.id, { name: this.value });
  });
  right.querySelector('.champ-points-input').addEventListener('blur', function () {
    var pts = this.value.split(',')
      .map(function (v) { return parseInt(v.trim(), 10); })
      .filter(function (n) { return !isNaN(n); });
    patchChamp(champ.id, { points_system: pts });
  });
  right.querySelector('.champ-manufacturer-check').addEventListener('change', function () {
    patchChamp(champ.id, { manufacturer_scoring: this.checked });
  });
  var racesInput = right.querySelector('.champ-races-input');
  if (racesInput) racesInput.addEventListener('blur', function () {
    var n = parseInt(this.value, 10);
    if (n > 0) patchChamp(champ.id, { planned_rounds: n });
  });
  // Both pickers are absent in a multiplayer career, so neither is assumed to be there.
  var aiSelect = right.querySelector('.champ-custom-ai-select');
  if (aiSelect) aiSelect.addEventListener('change', function () {
    var select = this;
    patchChamp(champ.id, { custom_ai_file: this.value || null }, function (err) {
      // 409 = the championship has started and its roster is locked in.
      alert(err);
      select.value = champ.custom_ai_file || '';
    });
  });
  var teamSelect = right.querySelector('.champ-player-team-select');
  if (teamSelect) teamSelect.addEventListener('change', function () {
    var val = this.value;
    if (val === (champ.player_team || '')) return;
    var select = this;
    patchChamp(champ.id, { player_team: val || null }, function (err) {
      // 409 = the driver rating has not earned this seat.
      alert(err);
      select.value = champ.player_team || '';
    });
  });
  loadPlayerTeamOptions(champ.id);
  if (spCareer) loadLineage(champ.id);
  loadOffers(champ.id);
  loadGridCheck(champ.id);
  loadCalendar(champ.id);
  right.querySelector('.champ-delete-btn').addEventListener('click', function () {
    if (!confirm('Delete "' + champ.name + '"?')) return;
    fetch('/api/championships/' + champ.id, { method: 'DELETE' }).then(function () {
      manageState.selectedId = null;
      loadManage();
      var right = document.getElementById('manage-right');
      if (right) right.innerHTML = '<div class="manage-placeholder">Select a championship or create a new one.</div>';
    });
  });
  right.querySelector('.add-round-btn').addEventListener('click', function () {
    fetch('/api/championships/' + champ.id + '/rounds', { method: 'POST' })
      .then(function () { loadManage(); });
  });
  right.querySelectorAll('.round-remove-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      if (!confirm('Remove round ' + (+btn.dataset.ridx + 1) + ' and all its sessions?')) return;
      fetch('/api/championships/' + btn.dataset.cid + '/rounds/' + btn.dataset.ridx,
            { method: 'DELETE' })
        .then(function () { loadManage(); });
    });
  });
  right.querySelectorAll('.session-remove-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      fetch('/api/championships/' + btn.dataset.cid + '/rounds/' + btn.dataset.ridx + '/sessions/' + btn.dataset.sid,
            { method: 'DELETE' })
        .then(function () { loadManage(); });
    });
  });
  right.querySelectorAll('.show-sessions-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      manageState.currentRidx = parseInt(btn.dataset.ridx, 10);
      renderAvailableSessions(champ.id);
      var panel = document.getElementById('manage-sessions-panel');
      if (panel) panel.style.display = '';
    });
  });
}

// A finished season, read-only: what it was raced on and what it ran, nothing to change. The
// contract panel (singleplayer) still shows the deal it was raced under; the grid panel still
// says whether its sessions were raced on its roster.
function renderFinishedChampDetail(right, champ, roundsHtml, mpCareer) {
  function field(label, value) {
    return '<span class="champ-readonly-field">' + label + '&nbsp;<strong>' + esc(value) + '</strong></span>';
  }
  var run = (champ.rounds || []).filter(function (r) { return (r.session_ids || []).length; }).length;
  right.innerHTML =
    '<div class="champ-detail">' +
    '<div class="champ-detail-header">' +
      '<span class="champ-readonly-name">' + esc(champ.name) + '</span>' +
      '<span class="champ-list-status status-final">Finished</span>' +
    '</div>' +
    '<div class="champ-detail-meta">' +
      field('Points', champ.points_system.join(',')) +
      (champ.planned_rounds ? field('Races', champ.planned_rounds) : '') +
      (champ.manufacturer_scoring ? field('Constructor Scoring', 'on') : '') +
      (mpCareer ? '' : field('Custom AI Drivers', champ.custom_ai_file ? aiFileLabel(champ.custom_ai_file) : 'None')) +
      (mpCareer || !champ.player_team ? '' : field('My Team', champ.player_team)) +
      (champ.player_seat
        ? field('My Car', champ.player_seat.seat +
            (champ.player_seat.replaces ? ' in place of ' + champ.player_seat.replaces : ''))
        : '') +
    '</div>' +
    '<div id="champ-contract-panel"></div>' +
    '<div id="champ-grid-panel"></div>' +
    '<div class="champ-rounds-header"><span>Rounds&nbsp;(' + run + ')</span></div>' +
    '<div class="champ-rounds-list">' +
      (run ? roundsHtml : '<div class="manage-empty">No rounds were run.</div>') +
    '</div>' +
    '</div>';
}

function loadPlayerTeamOptions(champId) {
  fetch('/api/championships/' + champId + '/team-eligibility').then(function (r) { return r.json(); })
    .then(function (el) {
      if (manageState.selectedId !== champId) return; // user navigated away before this resolved
      var select = document.querySelector('.champ-player-team-select');
      var note = document.getElementById('player-team-rating');
      if (!select) return;
      var champ = manageState.champs.find(function (c) { return c.id === champId; });
      var current = (champ && champ.player_team) || '';
      if (!el || !el.rated) {
        if (note) note.textContent = '';
        return;
      }
      if (select.disabled) {
        // Committed for this championship — the option list is moot, but the rating still is not.
        if (note) {
          note.textContent = 'Driver rating ' + Math.round(el.reputation.value) + '/100' +
            ' — team locked in, this championship has already started.';
        }
        return;
      }
      // Only what the rating has earned may be picked; the server refuses the rest anyway,
      // unless enforcement is switched off in Config. Locked teams are still listed — disabled,
      // with the rating they ask for — because the ladder is what tells you where to aim. The
      // Config switch hides them for anyone who would rather not see it.
      var teams = el.teams || [];
      var offerable = teams.filter(function (t) { return t.tier !== 'locked'; });
      var listed = (el.enforced && el.hide_locked) ? offerable : teams;
      var opts = '<option value="">(none)</option>';
      // An already-claimed seat stays selectable even if the rating has since dropped below it,
      // so opening the panel can never silently drop the team that is already saved.
      if (current && !listed.some(function (t) { return t.team === current; })) {
        opts += '<option value="' + esc(current) + '">' + esc(current) + ' (current)</option>';
      }
      opts += listed.map(function (t) {
        var locked = el.enforced && t.tier === 'locked';
        var label = t.team + ' — needs ' + Math.round(t.required) +
          (locked ? ', locked' : t.tier === 'offer_possible' ? ', within reach' : '');
        return '<option value="' + esc(t.team) + '"' + (locked ? ' disabled' : '') + '>' +
          esc(label) + '</option>';
      }).join('');
      select.innerHTML = opts;
      select.value = current;
      if (note) {
        var locked = teams.filter(function (t) { return t.tier === 'locked'; }).length;
        var soon = teams.filter(function (t) { return t.tier === 'offer_possible'; })
          .map(function (t) { return t.team; });
        note.textContent = 'Driver rating ' + Math.round(el.reputation.value) + '/100' +
          (el.enforced ? '' : ' (enforcement off)') +
          ' — ' + offerable.length + ' of ' + teams.length + ' teams open' +
          (locked ? ', ' + locked + ' locked' : '') +
          (soon.length ? '. Within reach: ' + soon.join(', ') : '');
      }
    }).catch(function () {});
}

// A season raced to a calendar (a prepared F1 season): each round heading names its event and
// circuit, the header says which round is next, and "+ Add Round" goes once every round of the
// calendar is there. Every sentence is the server's (`App::calendar`).
function loadCalendar(champId) {
  fetch('/api/championships/' + champId + '/calendar')
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (cal) {
      if (!cal || manageState.selectedId !== champId) return;
      var rounds = cal.rounds || [];
      document.querySelectorAll('.round-block-title[data-ridx]').forEach(function (el) {
        var r = rounds[+el.dataset.ridx];
        if (r) el.textContent = 'Round ' + r.number + ' · ' + r.label;
      });
      var next = document.querySelector('.champ-calendar-next');
      if (next) {
        next.hidden = !cal.next_label;
        next.textContent = cal.next_label || '';
      }
      var add = document.querySelector('.add-round-btn');
      if (add) add.hidden = !cal.can_add_round;
    })
    .catch(function () {});
}

function renderAvailableSessions(champId) {
  // The server decides which sessions are offered for this round — unassigned, and not ones
  // adding would refuse, a session at another circuit than the round's included — and says why
  // it left any out (`App::available_sessions_for_round`).
  fetch('/api/championships/' + champId + '/rounds/' + (manageState.currentRidx || 0) +
        '/available-sessions')
    .then(function (r) { return r.json(); })
    .catch(function () { return null; })
    .then(function (data) { renderAvailableSessionsWith(champId, data || {}); });
}

function renderAvailableSessionsWith(champId, data) {
  var ridx = manageState.currentRidx || 0;
  var available = data.sessions || [];
  var hiddenNote = data.note ? '<div class="manage-empty">' + esc(data.note) + '</div>' : '';
  var el = document.getElementById('available-sessions');
  if (!el) return;
  if (!available.length) {
    el.innerHTML = hiddenNote || '<div class="manage-empty">No unassigned sessions.</div>';
    return;
  }
  el.innerHTML = hiddenNote + available.map(function (s) {
    var typeLabel = SESSION_TYPE_LABELS[s.session_type] || '?';
    return '<div class="session-card">' +
      '<div class="session-card-info">' +
        '<span class="session-type-badge">' + typeLabel + '</span>' +
        '<span class="session-track">' + fmtTrack(s) + '</span>' +
        '<span class="session-date">' + fmtDate(s.recorded_at) + '</span>' +
        (s.car_name ? '<span class="session-car">' + esc(s.car_name) + '</span>' : '') +
        '<span class="session-drivers">' + s.results.length + ' drivers</span>' +
        '<span class="session-winner">\u{1f3c6} ' + esc(s.winner || '—') + '</span>' +
      '</div>' +
      '<button class="manage-btn manage-btn-primary session-add-btn"' +
        ' data-cid="' + esc(champId) + '" data-ridx="' + ridx + '" data-sid="' + esc(s.id) + '">+ Add to Round ' + (ridx + 1) + '</button>' +
      '</div>';
  }).join('');
  el.querySelectorAll('.session-add-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      fetch('/api/championships/' + btn.dataset.cid + '/rounds/' + btn.dataset.ridx + '/sessions/' + btn.dataset.sid,
            { method: 'POST' })
        .then(function (r) {
          // 409 = the session contradicts the championship's declared player team.
          if (!r.ok) {
            return r.json().then(function (e) {
              alert('Session not added: ' + (e && e.error ? e.error : 'rejected by the server.'));
            });
          }
          loadManage();
          renderChampDetail(champId);
          renderAvailableSessions(champId);
        });
    });
  });
}

function patchChamp(id, patch, onError) {
  fetch('/api/championships/' + id, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(patch)
  }).then(function (r) {
    if (!r.ok && onError) {
      return r.json().then(function (e) { onError(e && e.error ? e.error : 'Rejected.'); });
    }
    loadManage();
  });
}

// The prepared season a grid-select value names, or null for a file already in the game.
function selectedPrefab(value) {
  if (!value || value.indexOf('prefab:') !== 0) return null;
  var id = value.slice('prefab:'.length);
  return manageState.prefabs.find(function (p) { return p.id === id; }) || null;
}

function showPrefabNote(prefab) {
  var note = document.getElementById('new-champ-prefab-note');
  if (!note) return;
  note.textContent = prefab ? prefab.note : '';
  note.hidden = !prefab;
}

// New championship form wiring
var addChampBtn = document.getElementById('add-champ-btn');
var newForm = document.getElementById('manage-new-form');
if (addChampBtn && newForm) {
  addChampBtn.addEventListener('click', function () {
    newForm.style.display = '';
    var ai = document.getElementById('new-champ-ai');
    // Asked for in every mode — the title fight needs it — but required only where a salary is
    // paid out across it.
    var racesLabel = document.getElementById('new-champ-races-label');
    if (racesLabel) racesLabel.style.display = '';
    if (ai) {
      var sp = careerMode === 'singleplayer';
      ai.style.display = sp ? '' : 'none';
      // A prepared F1 season (installed into the game on Create) or a file already there.
      ai.innerHTML = sp
        ? '<option value="">Grid&hellip;</option>' +
          (manageState.prefabs.length
            ? '<optgroup label="Prepared F1 seasons">' +
              manageState.prefabs.map(function (p) {
                return '<option value="prefab:' + esc(p.id) + '">' + esc(p.label) + '</option>';
              }).join('') + '</optgroup>'
            : '') +
          '<optgroup label="Custom AI files in the game">' +
          manageState.customAiFiles.map(function (f) {
            return '<option value="' + esc(f) + '">' + esc(aiFileLabel(f)) + '</option>';
          }).join('') + '</optgroup>'
        : '';
    }
    showPrefabNote(null);
    document.getElementById('new-champ-name').focus();
  });
  // Picking a prepared season says what it will do, and offers its name and calendar.
  document.getElementById('new-champ-ai').addEventListener('change', function () {
    var p = selectedPrefab(this.value);
    showPrefabNote(p);
    if (!p) return;
    var nameEl = document.getElementById('new-champ-name');
    if (!nameEl.value.trim()) nameEl.value = p.title;
    document.getElementById('new-champ-races').value = p.rounds;
  });
  document.getElementById('new-champ-cancel').addEventListener('click', function () {
    newForm.style.display = 'none';
  });
  document.getElementById('new-champ-points').addEventListener('change', function () {
    var custom = document.getElementById('new-champ-custom');
    custom.style.display = this.value === 'custom' ? '' : 'none';
  });
  document.getElementById('new-champ-save').addEventListener('click', function () {
    var name = document.getElementById('new-champ-name').value.trim();
    if (!name) { alert('Enter a championship name.'); return; }
    var ptsEl = document.getElementById('new-champ-points');
    var ptsVal = ptsEl.value === 'custom'
      ? document.getElementById('new-champ-custom').value
      : ptsEl.value;
    var pts = ptsVal.split(',')
      .map(function (v) { return parseInt(v.trim(), 10); })
      .filter(function (n) { return !isNaN(n); });
    var manufacturerScoring = document.getElementById('new-champ-manufacturer').checked;
    // A singleplayer season is defined by the grid it is raced on, so the roster is chosen here
    // rather than afterwards. A multiplayer one has no roster at all.
    var aiEl = document.getElementById('new-champ-ai');
    var body = { name: name, points_system: pts, manufacturer_scoring: manufacturerScoring };
    if (careerMode === 'singleplayer') {
      if (!aiEl || !aiEl.value) { alert('Choose the grid the season is raced on.'); return; }
      var prefab = selectedPrefab(aiEl.value);
      if (prefab) body.prefab = prefab.id; else body.custom_ai_file = aiEl.value;
    }
    // Declared up front because nothing later can supply it: rounds appear as they are raced,
    // so a season in progress cannot say how far through it is. It is what a salary is split
    // across — so singleplayer must give it — and what the title fight counts the races left by.
    var racesEl = document.getElementById('new-champ-races');
    var races = racesEl ? parseInt(racesEl.value, 10) : NaN;
    if (races > 0) {
      body.planned_rounds = races;
    } else if (careerMode === 'singleplayer') {
      alert('Enter how many races the season runs.');
      return;
    }
    fetch('/api/championships', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    }).then(function (r) {
      if (!r.ok) { return r.json().then(function (b) { alert(b.error || 'Could not create the season.'); }); }
      newForm.style.display = 'none';
      document.getElementById('new-champ-name').value = '';
      showPrefabNote(null);
      loadManage();
    });
  });
}

var closeSessionsBtn = document.getElementById('close-sessions-btn');
if (closeSessionsBtn) {
  closeSessionsBtn.addEventListener('click', function () {
    var panel = document.getElementById('manage-sessions-panel');
    if (panel) panel.style.display = 'none';
  });
}

var purgeBtn = document.getElementById('purge-sessions-btn');
if (purgeBtn) {
  purgeBtn.addEventListener('click', function () {
    var unassigned = manageState.sessions.filter(function (s) {
      return !manageState.champs.some(function (c) {
        return (c.rounds || []).some(function (r) {
          return (r.session_ids || []).includes(s.id);
        });
      });
    });
    if (!unassigned.length) { alert('No unassigned sessions.'); return; }
    if (!confirm('Delete ' + unassigned.length + ' unassigned session(s)? This cannot be undone.')) return;
    fetch('/api/sessions/unassigned', { method: 'DELETE' })
      .then(function (r) { return r.json(); })
      .then(function () { loadManage(); });
  });
}


// ── Did this season race the grid it is judged on? ────────────────────────────
//
// The rating compares a finish against where the car ranks across the whole roster, so a
// session raced on a short grid — or on stock AI — is measured against a field that was not
// there. The server decides all of that and writes the sentences; this only places them.

function loadGridCheck(champId) {
  var panel = document.getElementById('champ-grid-panel');
  if (!panel) return;
  panel.innerHTML = '';
  fetch('/api/championships/' + champId + '/grid-check')
    .then(function (r) { return r.json(); })
    .then(function (data) { renderGridCheck(data); })
    .catch(function () {});
}

function renderGridCheck(data) {
  var panel = document.getElementById('champ-grid-panel');
  if (!panel || !data) return;

  // Nothing to check against is worth saying once, quietly: it is a setup gap, not a mistake
  // in this season.
  if (!data.checked) {
    panel.innerHTML = data.reason
      ? '<div class="grid-box grid-box-info">' + esc(data.reason) + '</div>'
      : '';
    return;
  }

  var cards = {};
  document.querySelectorAll('[data-grid-session]').forEach(function (el) {
    cards[el.getAttribute('data-grid-session')] = el;
  });
  (data.sessions || []).forEach(function (row) {
    var card = cards[row.id];
    if (!card) return;
    var box = card.querySelector('.session-grid-note');
    if (!box) return;
    if (!row.note) { box.hidden = true; box.textContent = ''; return; }
    box.hidden = false;
    box.className = 'session-grid-note';
    box.innerHTML = '<span class="grid-warn-icon">&#9888;</span> ' + esc(row.note);
    card.classList.add('session-card-flagged');
  });

  panel.innerHTML = data.summary
    ? '<div class="grid-box grid-box-warn">' +
        '<span class="grid-warn-icon">&#9888;</span> ' + esc(data.summary) +
        '<div class="grid-box-hint">Race this class with ' + data.seats +
          ' cars on track — one per livery the roster can field — so every result is judged ' +
          'on the grid it was run against.</div>' +
      '</div>'
    // Nothing raced yet: "every session was fine" would be true of no sessions at all.
    : (data.sessions || []).length
      ? '<div class="grid-box grid-box-ok">Every recorded session raced the full ' +
          data.seats + '-car roster.</div>'
      : '';
}

document.querySelectorAll('.tab-btn').forEach(function (btn) {
  btn.addEventListener('click', function () {
    if (btn.dataset.tab === 'manage') loadManage();
  });
});
