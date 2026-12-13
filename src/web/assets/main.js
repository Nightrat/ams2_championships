// ── Tab switching ─────────────────────────────────────────────────────────────
function showTab(name) {
  var panel = document.getElementById('tab-' + name);
  if (!panel) return;
  document.querySelectorAll('.tab-btn').forEach(function (b) { b.classList.remove('tab-active'); });
  document.querySelectorAll('.tab-panel').forEach(function (p) { p.classList.add('tab-panel-hidden'); });
  var btn = document.querySelector('.tab-btn[data-tab="' + name + '"]');
  if (btn) btn.classList.add('tab-active');
  panel.classList.remove('tab-panel-hidden');
  loadHeaderRoster();
  // A roster edited in another tab may now differ from the one the season was signed on, and
  // the live banner only re-asks when the grid changes — so ask again on the way in.
  if (name === 'live') {
    loadLiveTeams();
    // A session recorded or reassigned since moves the title fight.
    loadLiveTitle();
  }
}

document.querySelectorAll('.tab-btn').forEach(function (btn) {
  btn.addEventListener('click', function () { showTab(btn.dataset.tab); });
});

// ── Header: restore the active season's roster ───────────────────────────────
// The button is there only while the game's roster file is not the one the active season was
// signed on; the server decides that, and says why in the tooltip. Asked on load, on every tab
// switch, and every few seconds — an edit in a performance tab, or a file copied by hand, changes
// the answer without anything else on the page knowing.
function renderHeaderRoster(roster) {
  var btn = document.getElementById('header-roster-btn');
  if (!btn) return;
  if (roster && roster.text) {
    btn.hidden = false;
    btn.disabled = false;
    btn.title = roster.text;
    btn.dataset.champ = roster.champ_id;
    document.getElementById('header-roster-note').hidden = true;
  } else {
    btn.hidden = true;
  }
}

function loadHeaderRoster() {
  fetch('/api/active-roster')
    .then(function (r) { return r.json(); })
    .then(renderHeaderRoster)
    .catch(function () {});
}

document.getElementById('header-roster-btn').addEventListener('click', function () {
  var btn = this;
  btn.disabled = true;
  fetch('/api/championships/' + encodeURIComponent(btn.dataset.champ) + '/roster/restore', { method: 'POST' })
    .then(function (r) {
      return r.json().then(function (body) { return { ok: r.ok, body: body }; });
    })
    .then(function (r) {
      if (!r.ok) { alert(r.body.error || 'Could not copy the roster.'); btn.disabled = false; return; }
      btn.hidden = true;
      var note = document.getElementById('header-roster-note');
      note.textContent = 'Season roster copied to AMS2 — (re)start AMS2 to load it.';
      note.hidden = false;
      // The Live tab's banner tells the same story, and keeps the restart reminder up.
      liveRosterRestored = true;
      loadLiveTeams();
    })
    .catch(function () { alert('Could not copy the roster.'); btn.disabled = false; });
});

document.getElementById('header-roster-note').addEventListener('click', function () {
  this.hidden = true;
});

loadHeaderRoster();
setInterval(loadHeaderRoster, 10000);

// ── Sub-tab init ──────────────────────────────────────────────────────────────
initSubTabs('tab-career', 'careerSub', 'career-sub-');

// The sub-tab bars stick just under the sticky header, so they need its height — which changes
// when the header wraps on a narrow window.
(function () {
  var header = document.querySelector('header');
  if (!header) return;
  function syncHeaderHeight() {
    document.documentElement.style.setProperty('--header-h', header.offsetHeight + 'px');
  }
  syncHeaderHeight();
  if (window.ResizeObserver) new ResizeObserver(syncHeaderHeight).observe(header);
  else window.addEventListener('resize', syncHeaderHeight);
})();
