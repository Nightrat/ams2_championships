// ── Server tab: the AMS2 Dedicated Server ────────────────────────────────────
// Every sentence and every check comes from the server (`/api/server…`); this file fills the
// form, sends it back and polls the status and the log while the tab is open.

var srvView = null;        // the last ServerView
var srvFormBase = null;    // the setup the form was last filled from — collectSetup() starts there
var srvLogNext = 0;        // the next log line to ask for
var srvDirty = false;      // the setup form has edits not yet saved
var srvMachineDirty = false;
var srvBusy = false;       // a start, stop or restart is under way
var srvPolling = false;
var srvReloading = false;  // a GET /api/server is under way
var SRV_LOG_KEEP = 1000;
var SRV_CLASS_SELECTS = ['srv-class', 'srv-class-2', 'srv-class-3', 'srv-class-4'];

function srvEl(id) { return document.getElementById(id); }

function srvMsg(id, text, isError) {
  var el = srvEl(id);
  if (!el) return;
  el.textContent = text || '';
  el.className = 'config-save-msg' + (isError ? ' config-save-msg-error' : (text ? ' config-save-msg-ok' : ''));
}

/// A notice that shows only while it has something to say.
function srvNote(id, text) {
  var el = srvEl(id);
  if (!el) return;
  el.textContent = text || '';
  el.hidden = !text;
}

/// JSON in, JSON out; a refusal rejects with the server's sentence.
function srvRequest(method, url, body) {
  var opts = { method: method, headers: {} };
  if (body !== undefined) {
    opts.headers['Content-Type'] = 'application/json';
    opts.body = JSON.stringify(body);
  }
  return fetch(url, opts).then(function (r) {
    return r.json().catch(function () { return {}; }).then(function (b) {
      if (!r.ok) throw new Error((b && b.error) || ('The request failed (' + r.status + ').'));
      return b;
    });
  });
}

function srvSetupUrl(name) { return '/api/server/setups/' + encodeURIComponent(name); }

// ── Tab button ───────────────────────────────────────────────────────────────

function srvShowTab(show) {
  var btn = document.querySelector('.tab-btn[data-tab="server"]');
  if (!btn) return;
  btn.style.display = show ? '' : 'none';
  // Never leave the user looking at a tab that has just disappeared.
  if (!show && btn.classList.contains('tab-active')) showTab('live');
}

function srvTabOpen() {
  var panel = srvEl('tab-server');
  return panel && !panel.classList.contains('tab-panel-hidden');
}

// ── Status and log ───────────────────────────────────────────────────────────

function renderServerStatus(st) {
  srvShowTab(st.show_tab);
  srvEl('srv-status').className = 'live-status srv-status srv-' + st.state;
  srvEl('srv-status-text').textContent = st.sentence;
  srvNote('srv-restart-note', st.restart_needed);
  var stopped = st.state === 'stopped';
  srvEl('srv-start').disabled = srvBusy || !stopped;
  srvEl('srv-stop').disabled = srvBusy || stopped || st.state === 'stopping';
  srvEl('srv-restart').disabled = srvBusy || stopped || st.state === 'stopping';
  srvConnected = st.connected || [];
  if (srvEl('srv-handicap-rows').children.length) srvShowConnectedButton();
  var web = srvEl('srv-web');
  web.hidden = !st.web_url;
  if (st.web_url) web.href = st.web_url;
  // The first time a running server has listed its tracks and cars, offer them.
  if (st.lists_loaded && srvView && !srvView.options && !srvReloading) loadServer(true);
}

function appendServerLog(lines, next) {
  var pre = srvEl('srv-log');
  if (next < srvLogNext) {
    // The log has started again (a new app run): read it from the top.
    pre.textContent = '';
    srvLogNext = 0;
    pollServer();
    return;
  }
  srvLogNext = next;
  if (!lines || !lines.length) return;
  var atBottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 4;
  var text = lines.map(function (l) { return l.text; }).join('\n');
  pre.textContent = pre.textContent ? pre.textContent + '\n' + text : text;
  var all = pre.textContent.split('\n');
  if (all.length > SRV_LOG_KEEP) pre.textContent = all.slice(all.length - SRV_LOG_KEEP).join('\n');
  if (atBottom) pre.scrollTop = pre.scrollHeight;
}

function pollServer() {
  if (srvPolling) return;
  srvPolling = true;
  srvRequest('GET', '/api/server/status?since=' + srvLogNext)
    .then(function (st) {
      renderServerStatus(st);
      appendServerLog(st.log, st.log_next);
    })
    .catch(function () {})
    .then(function () { srvPolling = false; });
}

// ── The whole tab ────────────────────────────────────────────────────────────

/// `keepEdits`: an action that leaves the loaded setup as it was (a rename, the lists arriving,
/// the machine form) keeps what is typed into the forms instead of the saved values.
function renderServer(v, keepEdits) {
  var edited = keepEdits && srvDirty && srvFormBase ? collectSetup() : null;
  var machineEdited = keepEdits && srvMachineDirty ? collectMachine() : null;
  srvView = v;
  srvEl('srv-folder').textContent = v.folder;

  // Setups
  var sel = srvEl('srv-setup-select');
  sel.innerHTML = '';
  if (!v.setups.length) {
    var none = document.createElement('option');
    none.value = '';
    none.textContent = 'No setup saved yet';
    sel.appendChild(none);
  } else if (!v.selected) {
    var pick = document.createElement('option');
    pick.value = '';
    pick.textContent = 'Load a setup…';
    sel.appendChild(pick);
  }
  v.setups.forEach(function (s) {
    var o = document.createElement('option');
    o.value = s.name;
    o.textContent = s.error ? s.name + ' (cannot be read)' : s.name;
    o.title = s.error || '';
    o.disabled = !!s.error && !s.selected;
    sel.appendChild(o);
  });
  sel.value = v.selected || '';
  sel.disabled = !v.setups.length;
  srvEl('srv-setup-rename').disabled = !v.selected;
  srvEl('srv-setup-delete').disabled = !v.selected;
  srvNote('srv-setup-error', v.setup_error);

  fillSetupForm(edited || v.setup, v.options);
  srvDirty = !!edited;

  // This computer
  srvNote('srv-machine-error', v.machine_error);
  srvNote('srv-install-problem', v.install_problem);
  fillMachineForm(machineEdited || v.machine);
  srvMachineDirty = !!machineEdited;
  srvEl('srv-detected').hidden = !v.detected_install;
  srvEl('srv-detected-path').textContent = v.detected_install || '';

  renderServerStatus(v.status);
}

/// `keepEdits` as for renderServer. Without it the log is read again from the top too.
function loadServer(keepEdits) {
  srvReloading = true;
  return srvRequest('GET', '/api/server')
    .then(function (v) {
      srvReloading = false;
      renderServer(v, keepEdits);
      if (!keepEdits) {
        srvEl('srv-log').textContent = '';
        srvLogNext = 0;
        appendServerLog(v.status.log, v.status.log_next);
      }
    })
    .catch(function (e) {
      srvReloading = false;
      srvMsg('srv-msg', e.message, true);
    });
}

// ── Setup form ───────────────────────────────────────────────────────────────

function srvOptions(select, items, value, extraLabel) {
  select.innerHTML = '';
  var found = false;
  items.forEach(function (it) {
    var o = document.createElement('option');
    o.value = String(it.value);
    o.textContent = it.label;
    if (String(it.value) === String(value)) found = true;
    select.appendChild(o);
  });
  // A stored value the server no longer lists stays visible rather than silently changing.
  if (!found && value !== null && value !== undefined && value !== '') {
    var keep = document.createElement('option');
    keep.value = String(value);
    keep.textContent = extraLabel;
    select.insertBefore(keep, select.firstChild);
  }
  select.value = value === null || value === undefined ? '' : String(value);
}

function srvChoiceItems(choices) {
  return choices.map(function (c) { return { value: c.name, label: c.label }; });
}

/// The session fields read by path: `data-s="race.weather.0"` is `session.race.weather[0]`.
function srvFields() {
  return document.querySelectorAll('#srv-setup-form [data-s]');
}

function srvGet(obj, path) {
  var parts = path.split('.');
  for (var i = 0; i < parts.length; i++) {
    if (obj === null || obj === undefined) return undefined;
    obj = obj[parts[i]];
  }
  return obj;
}

function srvSet(obj, path, value) {
  var parts = path.split('.');
  for (var i = 0; i < parts.length - 1; i++) {
    if (obj[parts[i]] === null || obj[parts[i]] === undefined) {
      obj[parts[i]] = /^\d+$/.test(parts[i + 1]) ? [] : {};
    }
    obj = obj[parts[i]];
  }
  obj[parts[parts.length - 1]] = value;
}

/// One field from the stored session. A select draws its options from `options[data-choices]`;
/// one whose list the cached lists lack (read before the app asked for it) shows the stored
/// value, locked, until a running server lists it.
function srvFillField(el, ss, o) {
  var value = srvGet(ss, el.getAttribute('data-s'));
  var list = el.getAttribute('data-choices');
  if (list) {
    var items = srvChoiceItems(o[list] || []);
    el.disabled = !items.length;
    if ((value === undefined || value === null || value === '') && items.length) value = items[0].value;
    srvOptions(el, items, value, value + (items.length ? ' (not on this server)' : ' (listed once the server runs)'));
    return;
  }
  if (el.getAttribute('data-type') === 'bool') {
    if (el.type === 'checkbox') el.checked = !!value;
    else el.value = value ? 'true' : 'false';
    return;
  }
  el.value = value === null || value === undefined ? '' : value;
}

function srvReadField(el) {
  var type = el.getAttribute('data-type');
  if (type === 'bool') return el.type === 'checkbox' ? el.checked : el.value === 'true';
  if (type === 'num') return parseInt(el.value, 10) || 0;
  if (type === 'date') return el.value ? el.value : null;
  return el.value;
}

function srvShowCarPickers() {
  var kind = srvEl('srv-cars-kind').value;
  srvEl('srv-class').hidden = kind !== 'class' && kind !== 'classes';
  srvEl('srv-class-2').hidden = kind !== 'classes';
  srvEl('srv-class-3').hidden = kind !== 'classes';
  srvEl('srv-class-4').hidden = kind !== 'classes';
  srvEl('srv-classes-hint').hidden = kind !== 'classes';
  srvEl('srv-car').hidden = kind !== 'car';
}

/// Each session shows as many weather pickers as it has slots.
function srvShowWeatherSlots() {
  document.querySelectorAll('#srv-setup-form [data-stage]').forEach(function (stage) {
    var count = stage.querySelector('[data-choices="weather_slots"]');
    var n = count ? parseInt(count.value, 10) || 0 : 0;
    stage.querySelectorAll('[data-slot]').forEach(function (sel) {
      sel.hidden = parseInt(sel.getAttribute('data-slot'), 10) > n;
    });
  });
}

/// A field that counts only with another (`data-needs`) is greyed out without it — still saved
/// as set, so switching the other back on brings it back.
function srvApplyNeeds() {
  document.querySelectorAll('#srv-setup-form [data-needs]').forEach(function (el) {
    var other = srvEl(el.getAttribute('data-needs'));
    var want = el.getAttribute('data-needs-value');
    el.disabled = !other || (want ? other.value !== want : !other.checked);
  });
}

/// The Session, Time & weather and Rules sub-tabs: their fields when the setup decides the
/// session and the lists are known; else why not.
function srvShowSession() {
  var decides = srvEl('srv-control').value === 'server';
  var lists = !!(srvView && srvView.options);
  var note = srvView ? srvView.lists_note : '';
  document.querySelectorAll('#srv-setup-form .srv-host-note').forEach(function (el) { el.hidden = decides; });
  document.querySelectorAll('#srv-setup-form .srv-lists-missing').forEach(function (el) {
    el.textContent = note;
    el.hidden = !decides || lists;
  });
  document.querySelectorAll('#srv-setup-form .srv-session-part').forEach(function (el) {
    el.hidden = !decides || !lists;
  });
  srvEl('srv-lists-note').textContent = lists ? note : '';
}

/// Shows one sub-tab. The setup's own sub-tabs share the setup picker and Save button above and
/// below them; This computer and Log stand alone.
function srvShowSub(name) {
  document.querySelectorAll('#tab-server .sub-tab-btn').forEach(function (b) {
    b.classList.toggle('sub-tab-active', b.getAttribute('data-srv-sub') === name);
  });
  document.querySelectorAll('#tab-server .srv-sub-panel').forEach(function (p) {
    p.hidden = p.id !== 'srv-sub-' + name;
  });
  srvEl('srv-setup-area').hidden = name === 'computer' || name === 'log';
  srvEl('srv-sub-computer').hidden = name !== 'computer';
  srvEl('srv-sub-log').hidden = name !== 'log';
  if (name === 'log') {
    var pre = srvEl('srv-log');
    pre.scrollTop = pre.scrollHeight;
  }
}

/// The picks a stored car rule names: the class, the classes, or the car.
function srvStoredPicks(cars) {
  if (!cars || cars.kind === 'any') return [];
  if (cars.kind === 'classes') return cars.classes || [];
  return [cars];
}

function fillSetupForm(s, o) {
  srvFormBase = s;
  srvEl('srv-name').value = s.server_name;
  srvEl('srv-password').value = s.password;
  srvEl('srv-max-players').value = s.max_players;
  srvEl('srv-secure').checked = !!s.secure;
  srvEl('srv-control').value = s.server_controls_setup ? 'server' : 'host';
  srvShowSession();
  fillHandicaps(s.handicaps);
  if (!o) return;

  var ss = s.session;
  var tracks = [{ value: '', label: 'The host picks the track' }].concat(
    o.tracks.map(function (t) { return { value: t.id, label: t.label }; }));
  srvOptions(srvEl('srv-track'), tracks, ss.track ? ss.track.id : '',
    ss.track ? ss.track.name + ' (not on this server)' : '');

  var cars = ss.cars || { kind: 'any' };
  srvEl('srv-cars-kind').value = cars.kind;
  var picks = cars.kind === 'car' ? [] : srvStoredPicks(cars);
  var classItems = o.classes.map(function (c) { return { value: c.id, label: c.label }; });
  SRV_CLASS_SELECTS.forEach(function (id, i) {
    var pick = picks[i];
    var items = i === 0 ? classItems : [{ value: '', label: '— no more classes —' }].concat(classItems);
    var value = pick ? pick.id : (i === 0 && o.classes.length ? o.classes[0].id : '');
    srvOptions(srvEl(id), items, value, pick ? pick.name + ' (not on this server)' : '');
  });
  var carSel = srvEl('srv-car');
  carSel.innerHTML = '';
  var carId = cars.kind === 'car' ? String(cars.id) : '';
  var carFound = false;
  o.car_groups.forEach(function (g) {
    var group = document.createElement('optgroup');
    group.label = g.class;
    g.cars.forEach(function (c) {
      var opt = document.createElement('option');
      opt.value = String(c.id);
      opt.textContent = c.label;
      if (opt.value === carId) carFound = true;
      group.appendChild(opt);
    });
    carSel.appendChild(group);
  });
  if (carId && !carFound) {
    var keep = document.createElement('option');
    keep.value = carId;
    keep.textContent = cars.name + ' (not on this server)';
    carSel.insertBefore(keep, carSel.firstChild);
  }
  if (carId) carSel.value = carId;
  srvShowCarPickers();

  srvEl('srv-race-unit').value = ss.timed_race ? 'minutes' : 'laps';
  srvFields().forEach(function (el) { srvFillField(el, ss, o); });
  srvShowWeatherSlots();
  srvApplyNeeds();

  var on = {};
  (ss.flags || []).forEach(function (f) { on[f.toUpperCase()] = true; });
  srvEl('srv-flags').innerHTML = o.flags.map(function (f) {
    return '<label class="config-label-check srv-flag"><input type="checkbox" data-flag="' + esc(f.name) + '"' +
      (on[f.name.toUpperCase()] ? ' checked' : '') + ' /> ' + esc(f.label) + '</label>';
  }).join('');
}

// ── Ballast and performance per driver ───────────────────────────────────────

var srvConnected = [];     // the players connected now, with Steam IDs, from the last status

function srvHandicapCell(value, cls, attrs) {
  return '<td><input class="config-input ' + cls + '" ' + attrs + ' value="' + esc(String(value)) + '" /></td>';
}

function srvHandicapRow(d) {
  return '<tr class="srv-handicap-driver">' +
    srvHandicapCell(d.name || '', 'srv-handicap-name', 'type="text" maxlength="63" data-h="name" placeholder="Name"') +
    srvHandicapCell(d.steam_id || '', 'srv-handicap-id', 'type="text" inputmode="numeric" data-h="steam_id" placeholder="7656119…"') +
    srvHandicapCell(d.ballast_kg, '', 'type="number" min="0" max="500" data-h="ballast_kg"') +
    srvHandicapCell(d.power, '', 'type="number" min="0.9" max="1.1" step="0.005" data-h="power"') +
    srvHandicapCell(d.drag, '', 'type="number" min="0.9" max="1.1" step="0.005" data-h="drag"') +
    '<td><button class="manage-btn srv-handicap-remove" type="button" title="Remove this driver">&times;</button></td></tr>';
}

function fillHandicaps(h) {
  var rows = '<tr class="srv-handicap-default"><td>Everyone else</td><td>&mdash;</td>' +
    srvHandicapCell(h.default_ballast_kg, '', 'type="number" min="0" max="500" data-h="default_ballast_kg"') +
    srvHandicapCell(h.default_power, '', 'type="number" min="0.9" max="1.1" step="0.005" data-h="default_power"') +
    srvHandicapCell(h.default_drag, '', 'type="number" min="0.9" max="1.1" step="0.005" data-h="default_drag"') +
    '<td></td></tr>';
  srvEl('srv-handicap-rows').innerHTML = rows + (h.drivers || []).map(srvHandicapRow).join('');
  srvShowConnectedButton();
}

function srvHandicapValue(input) {
  var key = input.getAttribute('data-h');
  if (key === 'name' || key === 'steam_id') return input.value.trim();
  if (key === 'ballast_kg' || key === 'default_ballast_kg') return parseInt(input.value, 10) || 0;
  var n = parseFloat(input.value);
  return isNaN(n) ? 1 : n;
}

function collectHandicaps() {
  var h = { drivers: [] };
  document.querySelectorAll('#srv-handicap-rows .srv-handicap-default [data-h]').forEach(function (i) {
    h[i.getAttribute('data-h')] = srvHandicapValue(i);
  });
  document.querySelectorAll('#srv-handicap-rows .srv-handicap-driver').forEach(function (row) {
    var d = {};
    row.querySelectorAll('[data-h]').forEach(function (i) { d[i.getAttribute('data-h')] = srvHandicapValue(i); });
    h.drivers.push(d);
  });
  return h;
}

function srvListedIds() {
  var ids = {};
  document.querySelectorAll('#srv-handicap-rows [data-h="steam_id"]').forEach(function (i) { ids[i.value.trim()] = true; });
  return ids;
}

/// The button offers only players not listed yet.
function srvShowConnectedButton() {
  var listed = srvListedIds();
  srvEl('srv-handicap-connected').disabled = !srvConnected.some(function (p) { return !listed[p.steam_id]; });
}

function srvAddHandicapRows(drivers) {
  var body = srvEl('srv-handicap-rows');
  drivers.forEach(function (d) { body.insertAdjacentHTML('beforeend', srvHandicapRow(d)); });
  srvDirty = true;
  srvShowConnectedButton();
}

function srvNum(id) { return parseInt(srvEl(id).value, 10) || 0; }

/// The pick an id stands for: from the server's list, or a stored one when the list lacks it.
function srvPick(items, id, stored) {
  for (var i = 0; i < items.length; i++) {
    if (String(items[i].id) === String(id)) return { id: items[i].id, name: items[i].name };
  }
  for (var j = 0; j < stored.length; j++) {
    if (String(stored[j].id) === String(id)) return { id: stored[j].id, name: stored[j].name };
  }
  return null;
}

/// The form as a ServerSetup. Fields the form does not show keep their stored values.
function collectSetup() {
  var s = JSON.parse(JSON.stringify(srvFormBase));
  s.server_name = srvEl('srv-name').value;
  s.password = srvEl('srv-password').value;
  s.max_players = srvNum('srv-max-players');
  s.secure = srvEl('srv-secure').checked;
  s.server_controls_setup = srvEl('srv-control').value === 'server';
  s.handicaps = collectHandicaps();
  var o = srvView && srvView.options;
  if (!o) return s;

  var ss = s.session;
  var old = srvFormBase.session;
  var trackId = srvEl('srv-track').value;
  ss.track = trackId === '' ? null : srvPick(o.tracks, trackId, old.track ? [old.track] : []);

  var kind = srvEl('srv-cars-kind').value;
  var stored = srvStoredPicks(old.cars);
  if (kind === 'class') {
    var one = srvPick(o.classes, srvEl('srv-class').value, stored);
    ss.cars = one ? { kind: 'class', id: one.id, name: one.name } : { kind: 'any' };
  } else if (kind === 'classes') {
    var classes = [];
    SRV_CLASS_SELECTS.forEach(function (id) {
      var value = srvEl(id).value;
      var pick = value === '' ? null : srvPick(o.classes, value, stored);
      if (pick) classes.push(pick);
    });
    ss.cars = { kind: 'classes', classes: classes };
  } else if (kind === 'car') {
    var all = [];
    o.car_groups.forEach(function (g) { all = all.concat(g.cars); });
    var car = srvPick(all, srvEl('srv-car').value, stored);
    ss.cars = car ? { kind: 'car', id: car.id, name: car.name } : { kind: 'any' };
  } else {
    ss.cars = { kind: 'any' };
  }

  ss.timed_race = srvEl('srv-race-unit').value === 'minutes';
  srvFields().forEach(function (el) { srvSet(ss, el.getAttribute('data-s'), srvReadField(el)); });

  // The boxes shown, plus any stored flag this server does not offer — kept, not dropped.
  var offered = {};
  o.flags.forEach(function (f) { offered[f.name.toUpperCase()] = true; });
  var flags = (old.flags || []).filter(function (f) { return !offered[f.toUpperCase()]; });
  document.querySelectorAll('#srv-flags input[data-flag]').forEach(function (cb) {
    if (cb.checked) flags.push(cb.getAttribute('data-flag'));
  });
  ss.flags = flags;
  return s;
}

/// Saves the form over the loaded setup, or — with none loaded — as a new one named by the user.
/// Resolves to true once saved, false when the user backed out.
function saveServerSetup() {
  var setup = collectSetup();
  var req;
  if (srvView.selected) {
    req = srvRequest('PUT', srvSetupUrl(srvView.selected), setup);
  } else {
    var name = prompt('Save this setup as:', '');
    if (!name) return Promise.resolve(false);
    req = srvRequest('POST', '/api/server/setups', { name: name, setup: setup });
  }
  return req.then(function (v) {
    renderServer(v, false);
    srvMsg('srv-setup-msg', 'Saved.');
    return true;
  });
}

/// Before a step that replaces the form, ask whether unsaved edits may go.
function srvMayDiscard() {
  return !srvDirty || confirm('The setup form has changes that are not saved. Discard them?');
}

// ── This computer ────────────────────────────────────────────────────────────

function fillMachineForm(m) {
  srvEl('srv-install').value = m.install_dir || '';
  srvEl('srv-bind-ip').value = m.bind_ip || '';
  srvEl('srv-steam-port').value = m.steam_port;
  srvEl('srv-host-port').value = m.host_port;
  srvEl('srv-query-port').value = m.query_port;
  srvEl('srv-http-port').value = m.http_api_port;
}

function collectMachine() {
  var install = srvEl('srv-install').value;
  return {
    install_dir: install.trim() ? install : null,
    bind_ip: srvEl('srv-bind-ip').value,
    steam_port: srvNum('srv-steam-port'),
    host_port: srvNum('srv-host-port'),
    query_port: srvNum('srv-query-port'),
    http_api_port: srvNum('srv-http-port'),
  };
}

function saveServerMachine() {
  srvMsg('srv-machine-msg', '');
  srvRequest('PUT', '/api/server/settings', collectMachine())
    .then(function (v) {
      srvMachineDirty = false;
      renderServer(v, true);
      srvMsg('srv-machine-msg', 'Saved.');
    })
    .catch(function (e) { srvMsg('srv-machine-msg', e.message, true); });
}

// ── Start, stop, restart ─────────────────────────────────────────────────────

/// Posts to `url` with the buttons held; `saveFirst` saves unsaved edits to the loaded setup
/// before it, and a refused save stops it there.
function srvRun(url, saveFirst) {
  srvMsg('srv-msg', '');
  srvBusy = true;
  if (srvView) renderServerStatus(srvView.status);
  var before = saveFirst && srvDirty && srvView && srvView.selected
    ? saveServerSetup()
    : Promise.resolve(true);
  return before
    .then(function () { return srvRequest('POST', url); })
    .then(function (st) {
      srvBusy = false;
      if (srvView) srvView.status = st;
      renderServerStatus(st);
      pollServer();
    })
    .catch(function (e) {
      srvBusy = false;
      srvMsg('srv-msg', e.message, true);
      pollServer();
    });
}

// ── Events ───────────────────────────────────────────────────────────────────

(function () {
  if (!srvEl('tab-server')) return;

  document.querySelectorAll('#tab-server .sub-tab-btn').forEach(function (btn) {
    btn.addEventListener('click', function () { srvShowSub(btn.getAttribute('data-srv-sub')); });
  });

  srvEl('srv-start').addEventListener('click', function () { srvRun('/api/server/start', true); });
  srvEl('srv-restart').addEventListener('click', function () { srvRun('/api/server/restart', true); });
  srvEl('srv-stop').addEventListener('click', function () { srvRun('/api/server/stop', false); });

  var sel = srvEl('srv-setup-select');
  sel.addEventListener('change', function () {
    var name = sel.value;
    if (!name || !srvMayDiscard()) { sel.value = srvView.selected || ''; return; }
    srvRequest('POST', '/api/server/setups/select', { name: name })
      .then(function (v) { renderServer(v, false); srvMsg('srv-setup-msg', ''); })
      .catch(function (e) { sel.value = srvView.selected || ''; srvMsg('srv-setup-msg', e.message, true); });
  });

  srvEl('srv-setup-new').addEventListener('click', function () {
    if (!srvMayDiscard()) return;
    var name = prompt('Name of the new setup (it starts from the defaults):', '');
    if (!name) return;
    srvRequest('POST', '/api/server/setups', { name: name })
      .then(function (v) { renderServer(v, false); srvMsg('srv-setup-msg', 'Created.'); })
      .catch(function (e) { srvMsg('srv-setup-msg', e.message, true); });
  });

  srvEl('srv-setup-saveas').addEventListener('click', function () {
    var name = prompt('Save the form as a new setup called:', srvView && srvView.selected ? srvView.selected + ' copy' : '');
    if (!name) return;
    srvRequest('POST', '/api/server/setups', { name: name, setup: collectSetup() })
      .then(function (v) { renderServer(v, false); srvMsg('srv-setup-msg', 'Saved.'); })
      .catch(function (e) { srvMsg('srv-setup-msg', e.message, true); });
  });

  srvEl('srv-setup-rename').addEventListener('click', function () {
    if (!srvView || !srvView.selected) return;
    var name = prompt('Rename the setup to:', srvView.selected);
    if (!name || name === srvView.selected) return;
    srvRequest('PATCH', srvSetupUrl(srvView.selected), { new_name: name })
      .then(function (v) { renderServer(v, true); srvMsg('srv-setup-msg', 'Renamed.'); })
      .catch(function (e) { srvMsg('srv-setup-msg', e.message, true); });
  });

  srvEl('srv-setup-delete').addEventListener('click', function () {
    if (!srvView || !srvView.selected) return;
    if (!confirm('Delete the setup "' + srvView.selected + '"? This cannot be undone.')) return;
    srvRequest('DELETE', srvSetupUrl(srvView.selected))
      .then(function (v) { renderServer(v, false); srvMsg('srv-setup-msg', 'Deleted.'); })
      .catch(function (e) { srvMsg('srv-setup-msg', e.message, true); });
  });

  var form = srvEl('srv-setup-form');
  form.addEventListener('submit', function (e) {
    e.preventDefault();
    srvMsg('srv-setup-msg', '');
    saveServerSetup().catch(function (err) { srvMsg('srv-setup-msg', err.message, true); });
  });
  form.addEventListener('input', function (e) {
    srvDirty = true;
    if (e.target.getAttribute('data-h') === 'steam_id') srvShowConnectedButton();
  });
  form.addEventListener('click', function (e) {
    if (!e.target.classList.contains('srv-handicap-remove')) return;
    var row = e.target.closest('tr');
    if (row) row.parentNode.removeChild(row);
    srvDirty = true;
    srvShowConnectedButton();
  });
  srvEl('srv-handicap-add').addEventListener('click', function () {
    srvAddHandicapRows([{ name: '', steam_id: '', ballast_kg: 0, power: 1, drag: 1 }]);
  });
  srvEl('srv-handicap-connected').addEventListener('click', function () {
    var listed = srvListedIds();
    srvAddHandicapRows(srvConnected
      .filter(function (p) { return !listed[p.steam_id]; })
      .map(function (p) { return { name: p.name, steam_id: p.steam_id, ballast_kg: 0, power: 1, drag: 1 }; }));
  });
  form.addEventListener('change', function (e) {
    srvDirty = true;
    if (e.target.id === 'srv-control') srvShowSession();
    if (e.target.id === 'srv-cars-kind') srvShowCarPickers();
    srvShowWeatherSlots();
    srvApplyNeeds();
  });

  var machine = srvEl('srv-machine-form');
  machine.addEventListener('submit', function (e) { e.preventDefault(); saveServerMachine(); });
  machine.addEventListener('input', function () { srvMachineDirty = true; });
  srvEl('srv-use-detected').addEventListener('click', function () {
    srvEl('srv-install').value = srvEl('srv-detected-path').textContent;
    saveServerMachine();
  });

  document.querySelectorAll('.tab-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      if (btn.dataset.tab === 'server') loadServer(false);
    });
  });

  // Every 2 s while the tab is open; every 15 s otherwise, only to keep the tab button right
  // (a server that ends by itself hides it again in a singleplayer career).
  var ticks = 0;
  setInterval(function () {
    ticks++;
    if (srvTabOpen()) { if (srvView) pollServer(); return; }
    if (ticks % 8 === 0) {
      srvRequest('GET', '/api/server/status?since=999999999999')
        .then(function (st) { srvShowTab(st.show_tab); })
        .catch(function () {});
    }
  }, 2000);

  srvRequest('GET', '/api/server/status?since=999999999999')
    .then(function (st) { srvShowTab(st.show_tab); })
    .catch(function () {});
})();
