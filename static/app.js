// Improv Coach browser client: game picker, mic capture, partner playback, transcript, coaching.

const $ = (id) => document.getElementById(id);
const STATE_LABELS = {
  announcing: 'Host announcing the scene...',
  your_start: 'You start: say the first line',
  listening: 'Your turn: speak now',
  user_speaking: 'You are speaking',
  thinking: 'Partner thinking',
  partner_speaking: 'Partner speaking',
};
let currentState = '';

let games = [];
let game = null;
let scene = null; // { ws, ctx, stream, capture, playback, timer, started, latencies }

// ---------------------------------------------------------------- views

document.querySelectorAll('.tab').forEach((b) =>
  b.addEventListener('click', () => {
    document.querySelectorAll('.tab').forEach((t) => t.classList.toggle('active', t === b));
    document.querySelectorAll('.view').forEach((v) => (v.hidden = v.id !== `view-${b.dataset.view}`));
    if (b.dataset.view === 'history') loadHistory();
    if (b.dataset.view === 'characters') loadCharacters();
  }),
);

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

async function loadGames() {
  games = await (await fetch('/api/games')).json();
  let tally = {};
  try {
    tally = await (await fetch('/api/ratings')).json();
  } catch {}
  $('games').innerHTML = games
    .map((g, i) => [g, i])
    // drills are in Skillz Drillz, above
    .filter(([g]) => !g.skill)
    .map(([g, i]) => `<button class="game" data-i="${i}">${cardBody(g, { tally: tally[g.id] })}</button>`)
    .join('');
  document.querySelectorAll('#games .game').forEach((b) => b.addEventListener('click', () => pickGame(games[+b.dataset.i])));
  loadSkillz();
}

// Image, name, one-line summary and tags: the same on game and drill cards. A drill card passes its
// family's name, image and skill label.
function cardBody(g, { tally = null, name = g.name, image = g.image, kicker = '' } = {}) {
  return `${image ? `<img class="card-img" src="${esc(image)}" alt="" loading="lazy">` : ''}${kicker}
    <h3>${esc(name)}</h3><p title="${esc(g.description)}">${esc(g.summary || g.description)}</p>
    <div class="tags"><span>${g.minutes} min</span>
    ${g.partner_starts ? '<span>partner starts</span>' : ''}${sourceTag(g)}${tallyTag(tally)}</div>`;
}

function pickGame(g) {
  game = g;
  $('picker').hidden = true;
  $('stage').hidden = false;
  $('game-name').textContent = g.name;
  $('game-how').textContent = g.how_to_play;
  // a drill's levels share its image
  const image = g.image || (drills.get(g.id)?.levels.map(([l]) => l.image).find(Boolean));
  $('game-img').hidden = !image;
  if (image) $('game-img').src = image;
  renderLevels(g);
  $('suggestion').textContent = 'appears when the scene starts';
  $('suggestion').parentElement.hidden = !!(g.card || (g.skill && g.skill.mode === 'prompt_response'));
  describePicks();
  resetScene();
}

$('back').addEventListener('click', () => {
  if (scene) endScene();
  $('stage').hidden = true;
  $('picker').hidden = false;
  loadGames(); // fresh heart/skull counts
});

// ---------------------------------------------------------------- keep or cut a game

const HEART = '\u2764\uFE0F';
const SKULL = '\u{1F480}';
const RATING_ICON = { heart: HEART, skull: SKULL };

function tallyTag(t) {
  if (!t || (!t.heart && !t.skull)) return '';
  return `<span class="tally">${HEART} ${t.heart} ${SKULL} ${t.skull}</span>`;
}

// Credit for a game that comes from someone else (the game's `source`).
function sourceTag(g) {
  return g.source ? `<span class="chip" title="Game from ${esc(g.source)}">${esc(g.source)}</span>` : '';
}

// Heart (keep this game) or skull (cut it), one vote per scene; clicking the chosen one again takes it back.
function renderRating(el, id, current) {
  el.hidden = false;
  el.className = 'rate';
  el.innerHTML = `<span>Keep this game?</span>
    ${['heart', 'skull']
      .map((r) => `<button class="rate-btn${current === r ? ' chosen' : ''}" data-r="${r}"
        title="${r === 'heart' ? 'Keep it' : 'Cut it'}">${RATING_ICON[r]}</button>`)
      .join('')}`;
  el.querySelectorAll('.rate-btn').forEach((b) =>
    b.addEventListener('click', async () => {
      const rating = current === b.dataset.r ? null : b.dataset.r;
      const r = await fetch(`/api/sessions/${encodeURIComponent(id)}/rating`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ rating }),
      });
      if (r.ok) renderRating(el, id, rating);
    }),
  );
}

// Secret cards given a thumbs down: never dealt again, and the list to prune the data from.
const THUMBS_DOWN = '\u{1F44E}';
let badCards = new Set();
fetch('/api/cards/bad').then((r) => r.json()).then((all) => { badCards = new Set(all); }).catch(() => {});

function cardItem(label, text, hidden = false) {
  const bad = badCards.has(text);
  const shown = hidden
    ? `<span class="card-text hidden" title="Tap to show">tap to show</span>`
    : `<span class="card-text">${esc(text)}</span>`;
  return `<li class="card"><span class="who">${esc(label)}</span>${shown}<button class="card-bad${
    bad ? ' chosen' : ''}" data-card="${esc(text)}" title="${bad ? 'Take back' : 'Bad card: never deal it again'}">${THUMBS_DOWN}</button></li>`;
}

document.addEventListener('click', async (e) => {
  const t = e.target.closest('.card-text.hidden');
  if (t) {
    t.textContent = t.closest('li').querySelector('.card-bad').dataset.card;
    t.classList.remove('hidden');
    return;
  }
  const b = e.target.closest('.card-bad');
  if (!b) return;
  const card = b.dataset.card;
  const r = await fetch('/api/cards/bad', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ card, bad: !badCards.has(card) }),
  });
  if (!r.ok) return;
  badCards = new Set(await r.json());
  const bad = badCards.has(card);
  document.querySelectorAll('.card-bad').forEach((x) => {
    if (x.dataset.card !== card) return;
    x.classList.toggle('chosen', bad);
    x.title = bad ? 'Take back' : 'Bad card: never deal it again';
  });
});

// The scene as a file to paste into any AI chat for judging (friends use their own AI account).
function downloadLink(id) {
  return `<a href="/api/sessions/${encodeURIComponent(id)}/export" download>Download for judging</a>:
    a file to paste into any AI chat (Claude, ChatGPT...) to have this scene judged there`;
}

function resetScene() {
  $('download').hidden = true;
  $('rate').hidden = true;
  $('rate').innerHTML = '';
  $('transcript').innerHTML = '';
  $('transcript').classList.remove('listening');
  $('report').hidden = true;
  $('report').innerHTML = '';
  $('error').hidden = true;
  $('cue').hidden = true;
  $('status-row').hidden = true;
  $('latency').textContent = '';
  $('start').hidden = false;
  $('start').disabled = false;
  $('end').hidden = true;
  try {
    $('barge').checked = localStorage.getItem('barge') === '1';
    $('listen').checked = localStorage.getItem('listen') === '1';
  } catch {}
}

// Listen only: you play by ear. The lines stay hidden until the scene ends; secret cards are read
// out, and their text stays hidden until tapped. Ticking it mid-scene hides or shows the lines.
$('listen').addEventListener('change', () => {
  if (scene) $('transcript').classList.toggle('listening', $('listen').checked);
  try {
    localStorage.setItem('listen', $('listen').checked ? '1' : '0');
  } catch {}
});

$('barge').addEventListener('change', () => {
  try {
    localStorage.setItem('barge', $('barge').checked ? '1' : '0');
  } catch {}
});

// ---------------------------------------------------------------- scene

$('start').addEventListener('click', startScene);
$('end').addEventListener('click', endScene);

async function startScene() {
  resetScene();
  $('start').disabled = true;
  setSetupLocked(true);
  // Create the AudioContext synchronously inside the click: Chrome starts a context made after an
  // await (e.g. the microphone prompt) "suspended", and a suspended context neither plays nor records.
  const ctx = new AudioContext();
  log(`start clicked: game=${game.id} audio=${ctx.state}`);
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 },
    });
  } catch (e) {
    log(`microphone failed: ${e.name}: ${e.message}`);
    showError(`Microphone not available: ${e.message}. Over Tailscale the page must be served over HTTPS.`);
    ctx.close();
    $('start').disabled = false;
    return;
  }
  const track = stream.getAudioTracks()[0];
  log(`microphone ok: ${track && track.label}`);
  await ctx.resume();
  log(`audio context ${ctx.state} at ${ctx.sampleRate} Hz`);
  if (ctx.state !== 'running') {
    showError('The browser has not started audio. Click anywhere on the page, then press Start again.');
  }
  await ctx.audioWorklet.addModule('/audio-worklets.js');
  const capture = new AudioWorkletNode(ctx, 'capture');
  const playback = new AudioWorkletNode(ctx, 'playback', { outputChannelCount: [2] });
  ctx.createMediaStreamSource(stream).connect(capture);
  playback.connect(ctx.destination);

  const proto = location.protocol === 'https:' ? 'wss' : 'ws';
  const ws = new WebSocket(
    `${proto}://${location.host}/ws/scene?game=${encodeURIComponent(game.id)}&barge_in=${$('barge').checked}${partnerQuery()}`,
  );
  ws.binaryType = 'arraybuffer';
  scene = { ws, ctx, stream, capture, playback, timer: null, started: Date.now(), latencies: [] };

  capture.port.onmessage = (e) => {
    if (e.data.pcm && ws.readyState === WebSocket.OPEN) ws.send(e.data.pcm);
    if (e.data.level !== undefined) $('level').style.width = `${Math.min(100, e.data.level * 400)}%`;
  };
  playback.port.onmessage = (e) => {
    log(`playback ${e.data.playing ? 'started' : 'finished'} (audio ${ctx.state})`);
    if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: 'playback', playing: e.data.playing }));
    // when audio finishes it is the player's turn (keep the stronger "you start" prompt if shown)
    if (!e.data.playing && currentState !== 'your_start') setState('listening');
  };

  ws.onopen = () => {
    log('scene connected');
    $('start').hidden = true;
    $('end').hidden = false;
    $('status-row').hidden = false;
    // listen only: the lines stay hidden until the scene ends
    $('transcript').classList.toggle('listening', $('listen').checked);
    scene.timer = setInterval(tick, 500);
  };
  ws.onmessage = (e) => {
    if (e.data instanceof ArrayBuffer) {
      playback.port.postMessage(e.data, [e.data]);
      return;
    }
    onServer(JSON.parse(e.data));
  };
  ws.onclose = () => stopAudio();
  // A scene the server ended (last line said, line limit) closes while the mic is still sending,
  // which the browser reports as an error: only a connection lost mid-scene is one.
  ws.onerror = () => {
    if (scene && !scene.ended) showError('Lost the connection to the server.');
    else log('connection closed after the scene ended');
  };
}

// Mirror page progress and errors into the server log (logs/server.log) for troubleshooting.
function log(msg) {
  fetch('/api/client-log', { method: 'POST', body: msg }).catch(() => {});
}
window.addEventListener('error', (e) => log(`page error: ${e.message} at ${e.filename}:${e.lineno}`));
window.addEventListener('unhandledrejection', (e) => log(`page error: ${e.reason}`));

function tick() {
  if (!scene) return;
  const left = Math.max(0, game.minutes * 60 - Math.floor((Date.now() - scene.started) / 1000));
  $('clock').textContent = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')} left`;
}

function endScene() {
  if (!scene) return;
  if (scene.ws.readyState === WebSocket.OPEN) scene.ws.send(JSON.stringify({ type: 'end' }));
  else stopAudio();
  $('end').disabled = true;
}

function stopAudio() {
  if (!scene) return;
  clearInterval(scene.timer);
  scene.stream.getTracks().forEach((t) => t.stop());
  scene.ctx.close();
  scene = null;
  $('transcript').classList.remove('listening');
  $('end').hidden = true;
  $('end').disabled = false;
  $('start').hidden = false;
  $('start').disabled = false;
  $('start').textContent = 'Play again';
  setSetupLocked(false);
  setState('ended');
}

function setState(s) {
  currentState = s;
  const el = $('state');
  el.className = `state ${s}`;
  el.textContent = STATE_LABELS[s] || (s === 'ended' ? 'Scene over' : s);
}

function onServer(m) {
  switch (m.type) {
    case 'setup':
      // quick-challenge drills have no suggestion to show: it is the partner's first line
      $('suggestion').parentElement.hidden = m.suggestion == null;
      if (m.suggestion != null) $('suggestion').textContent = m.suggestion;
      if (m.partner) $('partner-desc').innerHTML = `This scene: <span class="name-tag">${esc(m.partner.name)}</span> ${esc(m.partner.summary)}`;
      break;
    case 'state':
      setState(m.state);
      break;
    case 'line':
      renderLine(m);
      break;
    case 'cue':
      $('cue').hidden = false;
      $('cue').textContent = `${m.label}: ${m.text}`;
      break;
    case 'card': {
      // secret card drills: shown in the thread, before the partner's opener
      $('transcript').insertAdjacentHTML('beforeend', cardItem(m.label, m.text, $('listen').checked));
      $('transcript').lastElementChild.scrollIntoView({ block: 'nearest' });
      break;
    }
    case 'flush':
      scene && scene.playback.port.postMessage('flush');
      break;
    case 'retract': {
      // a partner reply that was cancelled before it was heard
      const li = document.querySelector(`#transcript li[data-i="${m.index}"]`);
      if (li) li.remove();
      break;
    }
    case 'metrics':
      if (m.metrics.to_first_audio_ms != null && scene) {
        scene.latencies.push(m.metrics.to_first_audio_ms);
        const avg = Math.round(scene.latencies.reduce((a, b) => a + b, 0) / scene.latencies.length);
        $('latency').textContent = `reply ${m.metrics.to_first_audio_ms} ms (avg ${avg})`;
      }
      break;
    case 'error':
      showError(m.message);
      break;
    case 'ended':
      if (scene) scene.ended = true;
      if (m.session_id) {
        renderRating($('rate'), m.session_id, null);
        $('download').innerHTML = downloadLink(m.session_id);
        $('download').hidden = false;
        requestCoaching(m.session_id);
      }
      break;
  }
}

function renderLine(m) {
  let li = document.querySelector(`#transcript li[data-i="${m.index}"]`);
  if (!li) {
    li = document.createElement('li');
    li.dataset.i = m.index;
    $('transcript').appendChild(li);
  }
  li.className = `${m.speaker}${m.interrupted ? ' interrupted' : ''}`;
  const who = { player: 'You', partner: 'Partner', host: 'Host' }[m.speaker];
  li.innerHTML = `<span class="who">${who}</span>${esc(m.text)}${brokeRule(m)}`;
  li.scrollIntoView({ block: 'nearest' });
}

// The game's rule, checked by the server on what it heard (e.g. "not a question").
function brokeRule(l) {
  return l.broke_rule ? ` <span class="broke">rule: ${esc(l.broke_rule)}</span>` : '';
}

function showError(msg) {
  log(`shown error: ${msg}`);
  $('error').hidden = false;
  $('error').textContent = msg;
}

// ---------------------------------------------------------------- coaching

async function requestCoaching(id, target = $('report'), gameId = game && game.id) {
  target.hidden = false;
  if ($('pick-coach').value === 'off') {
    target.innerHTML = `<p class="hint">The coach is off, so nothing was sent to Claude. Use
      <b>Download for judging</b> above, or pick a coach under Partner and coach and open this
      scene in History.</p>`;
    return;
  }
  target.innerHTML = '<p class="lede">The coach is watching the tape...</p>';
  const model = $('pick-coach').value;
  const r = await fetch(`/api/sessions/${encodeURIComponent(id)}/coach?model=${encodeURIComponent(model)}`, {
    method: 'POST',
  });
  const body = await r.json();
  if (!r.ok) {
    target.innerHTML = `<p class="error">${esc(body.error)}</p>
      <button class="retry">Try again</button>`;
    target.querySelector('.retry').addEventListener('click', () => requestCoaching(id, target, gameId));
    return;
  }
  target.innerHTML = renderReport(body, gameId);
  wireReport(target);
}

const CHECKS = [
  ['accepted', 'Accepted the offer'],
  ['added', 'Added something'],
  ['specific', 'Was specific'],
  ['playful', 'Stayed playful'],
  ['listened', 'Listened'],
  ['gave', 'Gave, not asked'],
  ['committed', 'Feeling and relationship'],
];
const VERDICT = { yes: '&#10003; yes', partly: '~ partly', no: '&#10007; no' };

// A drill's own score levels, for showing what its score means.
const rubricOf = (gameId) => ((games.find((g) => g.id === gameId) || {}).skill || {}).rubric;

function renderReport(r, gameId) {
  // reports before 2026-11-03 have only the first four checks
  const rows = CHECKS.filter(([key]) => r.checks[key]).map(([key, label]) => {
    const c = r.checks[key];
    return `<span>${label}</span><span class="verdict ${c.verdict}">${VERDICT[c.verdict]}</span><q>${esc(c.quote)}</q>`;
  }).join('');
  return `${renderDrill(r.drill, rubricOf(gameId))}<h3>Coach</h3><div class="checks">${rows}</div>
    <p><strong>Worked:</strong> ${esc(r.worked)}</p>
    <p><strong>Try next:</strong> ${esc(r.try_next)}</p>${renderMore(r)}`;
}

const MOMENT = { worked: 'Worked', missed: 'Missed', dropped: 'Dropped' };

// "More from the coach": the detail section (reports made before it existed only show numbers).
function renderMore(r) {
  const parts = [];
  if (r.focus) {
    parts.push(`<h4>This game's skill <span class="verdict ${r.focus.verdict}">${VERDICT[r.focus.verdict]}</span></h4>
      <p><q>${esc(r.focus.quote)}</q> ${esc(r.focus.why)}</p>`);
  }
  if (r.moments && r.moments.length) {
    const items = r.moments
      .map((m) => `<li><strong>${MOMENT[m.kind] || esc(m.kind)}:</strong> <q>${esc(m.quote)}</q> ${esc(m.note)}
        ${m.stronger ? `<br><span class="stronger">Try: ${quoteLine(m.stronger)}</span>` : ''}</li>`)
      .join('');
    parts.push(`<h4>Key moments</h4><ul class="moments">${items}</ul>`);
  }
  if (r.shape) parts.push(`<h4>Scene shape</h4><p>${esc(r.shape)}</p>`);
  if (r.stats) parts.push(`<h4>Numbers</h4>${renderStats(r.stats)}`);
  if (r.progress) parts.push(`<h4>Progress</h4><p>${esc(r.progress)}</p>`);
  if (r.next_game) {
    const g = games.find((x) => x.id === r.next_game.game);
    if (g) {
      parts.push(`<h4>Play next</h4><p>${esc(r.next_game.why)}</p>
        <button class="primary play-next" data-game="${esc(g.id)}">Play ${esc(g.name)}</button>`);
    }
  }
  if (!parts.length) return '';
  return `<details class="more"><summary>More from the coach</summary>${parts.join('')}</details>`;
}

// A suggested line in quotes, once: the coach sometimes quotes it already, sometimes adds a lead-in.
function quoteLine(text) {
  const t = text.trim();
  const m = t.match(/^["\u201c](.*)["\u201d]$/s);
  if (m && !/["\u201c\u201d]/.test(m[1])) return `<q>${esc(m[1])}</q>`;
  return /["\u201c]/.test(t) ? esc(t) : `<q>${esc(t)}</q>`;
}

function renderStats(s) {
  const rows = [
    ['Your lines', s.your_lines],
    ['Words per line', `${s.avg_words.toFixed(0)} on average, ${s.longest_words} at most`],
    ['Rule breaks', s.rule_breaks],
  ];
  if (s.repeated_opening) rows.push(['Repeated opening', `"${s.repeated_opening[0]}..." on ${s.repeated_opening[1]} lines`]);
  if (s.interruptions) rows.push(['Interruptions', s.interruptions]);
  if (s.partner_reply_ms != null) rows.push(['Partner replied in', `${(s.partner_reply_ms / 1000).toFixed(1)} s`]);
  return `<dl class="stats">${rows.map(([k, v]) => `<dt>${k}</dt><dd>${esc(v)}</dd>`).join('')}</dl>`;
}

// Buttons inside a rendered report.
function wireReport(el) {
  el.querySelectorAll('.play-next').forEach((b) =>
    b.addEventListener('click', () => {
      const g = games.find((x) => x.id === b.dataset.game);
      if (!g) return;
      document.querySelector('.tab[data-view="play"]').click();
      pickGame(g);
      window.scrollTo({ top: 0, behavior: 'smooth' });
    }),
  );
}

// ---------------------------------------------------------------- Skillz Drillz

const SKILLS = [
  ['initiation', 'Scene initiation', 'Make who, where and what clear, fast.'],
  ['idea_generation', 'Idea generation', 'Get past the first, obvious idea.'],
  ['building', 'Building offers', 'Accept what you are given and add to it.'],
  ['specificity', 'Specificity', 'Concrete names, objects and details.'],
  ['escalation', 'Escalation', 'Heighten the idea you already have.'],
  ['listening', 'Listening and continuity', 'Keep everything that was said in play.'],
];
// Drill cards are in skill order, except these: Who, Where and What lead (one row on a wide
// screen) and the hardest come last.
const DRILLS_FIRST = ['Who Are We to Each Other?', 'Where Are We?', 'What Are We Doing?'];
const DRILLS_LAST = ['One Word POV'];
const NEXT_LEVEL = { increase: 'go up a level', repeat: 'repeat this level', decrease: 'go down a level' };

// What 1 to 5 means when a drill has no score levels of its own (the coach's general scale).
const GENERAL_SCALE = ['', 'not shown', 'starting to show', 'shown some of the time',
  'shown consistently', 'shown strongly, without help'];

// Reps that got it right: landed, and not named outright.
const repsRight = (reps) => reps.filter((r) => r.landed === 'yes' && !r.named).length;

// A drill's score as shown: "5 of 8 right" for drills rated per rep, else "3/5" with its meaning.
function scoreText(d, rubric) {
  if (d.reps && d.reps.length) return `${repsRight(d.reps)} of ${d.reps.length} right`;
  const meaning = (rubric && rubric[d.score - 1]) || GENERAL_SCALE[d.score] || '';
  return `${d.score}/5${meaning ? `: ${meaning}` : ''}`;
}

// The drill part of a coach report: the skill score and what to do next.
function renderDrill(d, rubric) {
  if (!d) return '';
  const skill = (SKILLS.find(([id]) => id === d.skill) || [d.skill, d.skill])[1];
  return `<div class="drill-score"><h3>${esc(skill)}: ${esc(scoreText(d, rubric))}</h3>
    <p><q>${esc(d.evidence)}</q></p>
    <p><strong>Missed:</strong> <q>${esc(d.missed.quote)}</q> ${esc(d.missed.note)}</p>
    <p><strong>Next time:</strong> ${esc(d.recommendation)} <span class="hint">(${NEXT_LEVEL[d.next] || esc(d.next)})</span></p>
    ${renderReps(d.reps)}</div>`;
}

// Drills rated per rep: one row per card or partner opener - right or not, and named outright.
function renderReps(reps) {
  if (!reps || !reps.length) return '';
  const landed = { yes: 'right', partly: 'partly', no: 'not right' };
  const rows = reps.map((r) => `<tr><td>${esc(r.card)}</td><td><q>${esc(r.line)}</q></td>
    <td class="verdict ${esc(r.landed)}">${landed[r.landed] || esc(r.landed)}</td>
    <td>${r.named ? 'named it' : ''}</td></tr>`).join('');
  return `<h4>${repsRight(reps)} of ${reps.length} right (clear, and not named outright)</h4>
    <table class="reps"><tbody>${rows}</tbody></table>`;
}

// Drills by game id: { levels: [[game, index]], last (the latest coached session), rows (its sessions) }.
let drills = new Map();

async function loadSkillz() {
  if (!games.length) await loadGames();
  let rows = [];
  try {
    rows = await (await fetch('/api/sessions')).json();
  } catch {}
  // one card per drill, in skill order; drills of one family are its levels, chosen on the drill's page
  const families = new Map();
  SKILLS.forEach(([id, label, what]) =>
    games.forEach((g, i) => {
      if (!g.skill || g.skill.target !== id) return;
      const key = g.skill.family || g.name;
      if (!families.has(key)) families.set(key, { label, what, levels: [] });
      families.get(key).levels.push([g, i]);
    }),
  );
  drills = new Map();
  const rank = ([name]) => {
    const first = DRILLS_FIRST.indexOf(name);
    return first >= 0 ? first - DRILLS_FIRST.length : DRILLS_LAST.includes(name) ? 1 : 0;
  };
  $('skills').innerHTML = [...families].sort((a, b) => rank(a) - rank(b)).map(([name, { label, what, levels }]) => {
    levels.sort(([a], [b]) => a.skill.level - b.skill.level);
    const ids = levels.map(([g]) => g.id);
    const drill = { levels, rows: rows.filter((r) => r.drill && ids.includes(r.game_id)) };
    drill.last = drill.rows[0];
    ids.forEach((id) => drills.set(id, drill));
    // the coach's last advice picks the level the card opens
    let at = 0;
    if (drill.last) {
      const step = { increase: 1, repeat: 0, decrease: -1 }[drill.last.drill.next] || 0;
      at = Math.max(0, Math.min(levels.length - 1, ids.indexOf(drill.last.game_id) + step));
    }
    const [shown, pick] = levels[at];
    const image = levels.map(([g]) => g.image).find(Boolean);
    const kicker = `<span class="kicker" title="${esc(what)}">${esc(label)}</span>`;
    return `<button class="game drill-card" data-i="${pick}">${cardBody(shown, { name, image, kicker })}</button>`;
  }).join('');
  document.querySelectorAll('.drill-card').forEach((c) => c.addEventListener('click', () => pickGame(games[+c.dataset.i])));
}

// On a drill's page: its levels, this level's recent scores and the coach's last advice.
function renderLevels(g) {
  const d = drills.get(g.id);
  $('levels').hidden = !d;
  if (!d) return;
  const buttons = d.levels.map(([l, i]) =>
    `<button class="level-btn${l.id === g.id ? ' primary' : ''}" data-i="${i}" title="${esc(l.skill.objective)}">
      Level ${l.skill.level}${l.skill.step ? `: ${esc(l.skill.step)}` : ''}</button>`,
  ).join('');
  const done = d.rows.filter((r) => r.game_id === g.id).slice(0, 5);
  const meta = [
    done.length
      ? `Recent scores: ${done.map((r) => `<a href="#" class="drill-result" data-id="${esc(r.id)}">${r.drill.reps && r.drill.reps.length ? `${repsRight(r.drill.reps)}/${r.drill.reps.length}` : r.drill.score}</a>`).join(' ')}`
      : 'Not played yet',
    d.last ? `coach's last advice: ${NEXT_LEVEL[d.last.drill.next] || esc(d.last.drill.next)}` : '',
  ].filter(Boolean).join(' &middot; ');
  $('levels').innerHTML = `<div class="levels">${buttons}</div><p class="hint">${meta}</p>`;
  $('levels').querySelectorAll('.level-btn').forEach((b) =>
    b.addEventListener('click', () => {
      if (!scene) pickGame(games[+b.dataset.i]);
    }),
  );
  $('levels').querySelectorAll('.drill-result').forEach((a) =>
    a.addEventListener('click', (e) => {
      e.preventDefault();
      document.querySelector('.tab[data-view="history"]').click();
      showSession(a.dataset.id);
    }),
  );
}

// ---------------------------------------------------------------- history

async function loadHistory() {
  $('session-detail').hidden = true;
  const rows = await (await fetch('/api/sessions')).json();
  if (!rows.length) {
    $('sessions').innerHTML = '<p class="lede">No scenes yet.</p>';
    return;
  }
  $('sessions').innerHTML = rows
    .map((s) => {
      const checks = s.checks ? Object.values(s.checks).filter(Boolean) : null;
      const yes = checks ? checks.filter((c) => c.verdict === 'yes').length : null;
      return `<button class="session-row" data-id="${esc(s.id)}"><span>${esc(s.game_name)}
        <span class="meta">${new Date(s.started_at).toLocaleString()} &middot; ${s.lines} lines &middot; ${esc(s.backend)}</span></span>
        <span class="meta">${s.rating ? RATING_ICON[s.rating] + ' ' : ''}${yes !== null ? `${yes}/${checks.length} checks` : 'not coached'}</span></button>`;
    })
    .join('');
  document.querySelectorAll('.session-row').forEach((b) => b.addEventListener('click', () => showSession(b.dataset.id)));
}

async function showSession(id) {
  const s = await (await fetch(`/api/sessions/${encodeURIComponent(id)}`)).json();
  const d = $('session-detail');
  d.hidden = false;
  // secret cards: the first before everything, each next one after the player's line before it
  const cards = s.cards || [];
  const card = (k) => (k < cards.length ? cardItem('secret card', cards[k]) : '');
  let said = 0;
  const lines = card(0) + s.transcript
    .map((l) => {
      const li = `<li class="${l.speaker}${l.interrupted ? ' interrupted' : ''}"><span class="who">${
        { player: 'You', partner: 'Partner', host: 'Host' }[l.speaker]}</span>${esc(l.text)}${brokeRule(l)}</li>`;
      if (l.speaker !== 'player') return li;
      said += 1;
      return said < s.transcript.filter((x) => x.speaker === 'player').length ? li + card(said) : li;
    })
    .join('');
  const lat = s.turns.map((t) => t.to_first_audio_ms).filter((x) => x != null);
  const avg = lat.length ? Math.round(lat.reduce((a, b) => a + b, 0) / lat.length) : null;
  d.innerHTML = `<h2>${esc(s.game_name)}</h2><p class="suggestion">Suggestion: ${esc(s.suggestion)}
    ${avg ? ` &middot; avg reply ${avg} ms (+${s.end_of_turn_silence_ms} ms end-of-turn silence)` : ''}</p>
    ${partnerSummary(s.partner, s)}
    ${s.has_trace ? `<p class="hint"><a href="/api/sessions/${encodeURIComponent(s.id)}/trace" target="_blank">Full trace</a>: the prompt, each note, every reply the model wrote, and what the voice did</p>` : ''}
    <div id="detail-rate"></div>
    <p class="hint">${downloadLink(s.id)}</p>
    <ol class="transcript">${lines}</ol><div class="report" id="detail-report"></div>`;
  renderRating($('detail-rate'), s.id, s.rating);
  if (s.coach) {
    $('detail-report').innerHTML = renderReport({ ...s.coach, stats: s.stats }, s.game_id);
    wireReport($('detail-report'));
  } else {
    $('detail-report').innerHTML = '<button class="primary">Get coaching</button>';
    $('detail-report').querySelector('button').addEventListener('click', () => requestCoaching(id, $('detail-report'), s.game_id));
  }
  d.scrollIntoView({ behavior: 'smooth' });
}

// ---------------------------------------------------------------- partner and coach choices

let partnerOptions = { characters: [], coach_models: [], brains: [], default_brain: 'local' };
const PICKS = { character: 'pick-character', coach: 'pick-coach', brain: 'pick-brain' };
const opt = (value, label, title = '') => `<option value="${esc(value)}" title="${esc(title)}">${esc(label)}</option>`;

function charName(id) {
  const c = partnerOptions.characters.find((x) => x.id === id);
  return c ? c.name : id || '';
}

async function loadPartners() {
  partnerOptions = await (await fetch('/api/partners')).json();
  fillCharacterPicker();
  $('pick-coach').innerHTML = partnerOptions.coach_models.map((m) => opt(m.id, m.name)).join('');
  // COACH_MODEL in .env (e.g. off, for friends' browsers); a browser's own saved pick wins
  if (partnerOptions.default_coach) $('pick-coach').value = partnerOptions.default_coach;
  $('pick-brain').innerHTML = partnerOptions.brains.map((b) => opt(b.id, b.name)).join('');
  $('pick-brain').value = partnerOptions.default_brain;
  // only worth showing when there is a choice (Claude needs CLAUDE_PARTNER_API_KEY in .env)
  $('pick-brain').closest('label').hidden = partnerOptions.brains.length < 2;
  for (const [key, id] of Object.entries(PICKS)) {
    try {
      const saved = localStorage.getItem(`pick-${key}`);
      // a saved choice that is no longer offered (e.g. the key was removed) falls back to the default
      if (saved !== null && [...$(id).options].some((o) => o.value === saved)) $(id).value = saved;
    } catch {}
    $(id).addEventListener('change', () => {
      try {
        localStorage.setItem(`pick-${key}`, $(id).value);
      } catch {}
      describePicks();
    });
  }
  describePicks();
}

function fillCharacterPicker() {
  const current = $('pick-character').value;
  $('pick-character').innerHTML =
    opt('', 'Random each scene') +
    partnerOptions.characters.map((c) => opt(c.id, `${c.name}: ${c.summary}`, c.personality)).join('');
  $('pick-character').value = partnerOptions.characters.some((c) => c.id === current) ? current : '';
  fillCharacterStrip();
}

// Thumbnails beside the Character dropdown: clicking one sets the dropdown (which saves the pick).
function fillCharacterStrip() {
  const tile = (id, label, art, title) =>
    `<button type="button" class="char-tile" data-id="${esc(id)}" title="${esc(title)}" role="option">${art}<span>${esc(label)}</span></button>`;
  $('char-strip').innerHTML =
    tile('', 'Random', '<span class="char-thumb name-tag">?</span>', 'A different character each scene') +
    partnerOptions.characters
      .map((c) =>
        tile(
          c.id,
          c.name,
          c.builtin
            ? `<img class="char-thumb" src="/images/characters/${esc(c.id)}.webp" alt="" loading="lazy">`
            : `<span class="char-thumb name-tag">${esc(c.name.slice(0, 1))}</span>`,
          `${c.name}: ${c.summary}`,
        ),
      )
      .join('');
  document.querySelectorAll('#char-strip .char-tile').forEach((b) =>
    b.addEventListener('click', () => {
      if ($('pick-character').disabled) return;
      $('pick-character').value = b.dataset.id;
      $('pick-character').dispatchEvent(new Event('change'));
    }),
  );
  markCharacterStrip();
}

function markCharacterStrip() {
  const id = $('pick-character').value;
  document.querySelectorAll('#char-strip .char-tile').forEach((b) => {
    b.classList.toggle('chosen', b.dataset.id === id);
    b.setAttribute('aria-selected', b.dataset.id === id);
  });
}

function describePicks() {
  const id = $('pick-character').value;
  const c = partnerOptions.characters.find((x) => x.id === id);
  $('partner-desc').textContent = c ? `${c.name}: ${c.personality}` : 'A different character each scene, picked at random.';
  markCharacterStrip();
}

function partnerQuery() {
  const id = $('pick-character').value;
  const brain = $('pick-brain').value;
  return (id ? `&character=${encodeURIComponent(id)}` : '') + (brain ? `&brain=${encodeURIComponent(brain)}` : '');
}

function setSetupLocked(locked) {
  $('pick-character').disabled = locked;
  $('char-strip').classList.toggle('locked', locked);
  $('pick-brain').disabled = locked;
}

function partnerSummary(p, s = {}) {
  const parts = [];
  if (p && p.character) parts.push(`Partner: ${esc(charName(p.character))}`);
  if (s.brain && s.brain !== 'local') {
    const b = partnerOptions.brains.find((x) => x.id === s.brain);
    let brain = `brain: ${esc(b ? b.name.split(' (')[0] : s.brain)}`;
    if (s.partner_tokens) {
      brain += ` (${s.partner_tokens.input.toLocaleString()} tokens in, ${s.partner_tokens.output.toLocaleString()} out`;
      brain += s.partner_cost_usd != null ? `, about $${s.partner_cost_usd.toFixed(4)}` : '';
      if (s.partner_tokens.fallbacks) brain += `, ${s.partner_tokens.fallbacks} lines written by local Gemma after a Claude error`;
      brain += ')';
    }
    parts.push(brain);
  }
  return parts.length ? `<p class="suggestion">${parts.join(' &middot; ')}</p>` : '';
}

// ---------------------------------------------------------------- characters page

async function loadCharacters() {
  partnerOptions.characters = await (await fetch('/api/characters')).json();
  fillCharacterPicker();
  $('char-list').innerHTML = partnerOptions.characters
    .map(
      (c) => `<div class="game character">
        <div class="char-art${c.builtin ? '' : ' no-img'}">
          ${c.builtin ? `<img class="char-img" src="/images/characters/${esc(c.id)}.webp" alt="" loading="lazy">` : ''}
          <span class="name-tag">${esc(c.name)}</span>
        </div>
        <p class="char-summary">${esc(c.summary)}</p>
        <p><strong>Voice:</strong> ${esc(c.voice)}</p>
        <p><strong>Personality:</strong> ${esc(c.personality)}</p>
        ${c.backstory ? `<p><strong>Backstory:</strong> ${esc(c.backstory)}</p>` : ''}
        <div class="tags"><span>${c.builtin ? 'built in' : 'yours'}</span></div>
        <p><button class="play" data-src="/api/characters/${esc(c.id)}/sample">&#9654; Hear ${esc(c.name)}</button>
        ${c.builtin ? '' : `<button class="link delete" data-id="${esc(c.id)}">Delete</button>`}</p>
      </div>`,
    )
    .join('');
  document.querySelectorAll('#char-list .char-img').forEach((img) => {
    const art = img.parentElement;
    img.addEventListener('load', () => {
      const colour = vividColour(img);
      if (colour) art.querySelector('.name-tag').style.color = colour;
    });
    img.addEventListener('error', () => { art.classList.add('no-img'); img.remove(); });
  });
  document.querySelectorAll('#char-list .play').forEach((b) => b.addEventListener('click', () => play(b.dataset.src)));
  document.querySelectorAll('#char-list .delete').forEach((b) =>
    b.addEventListener('click', async () => {
      if (!confirm(`Delete ${charName(b.dataset.id)}?`)) return;
      await fetch(`/api/characters/${encodeURIComponent(b.dataset.id)}`, { method: 'DELETE' });
      loadCharacters();
    }),
  );
}

// The portrait's colour pop: the most common hue among its bright, saturated pixels, brightened a
// little so the name tag stands out on the dark wall.
function vividColour(img) {
  const n = 48;
  const cv = document.createElement('canvas');
  cv.width = cv.height = n;
  const ctx = cv.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(img, 0, 0, n, n);
  const px = ctx.getImageData(0, 0, n, n).data;
  const bins = Array.from({ length: 24 }, () => ({ w: 0, r: 0, g: 0, b: 0 }));
  for (let i = 0; i < px.length; i += 4) {
    const [r, g, b] = [px[i], px[i + 1], px[i + 2]];
    const max = Math.max(r, g, b), min = Math.min(r, g, b);
    const v = max / 255, s = max ? (max - min) / max : 0;
    if (v < 0.45 || s < 0.45) continue;
    let h = 0;
    if (max === r) h = ((g - b) / (max - min) + 6) % 6;
    else if (max === g) h = (b - r) / (max - min) + 2;
    else h = (r - g) / (max - min) + 4;
    const bin = bins[Math.floor((h / 6) * 24) % 24];
    const w = s * v;
    bin.w += w; bin.r += r * w; bin.g += g * w; bin.b += b * w;
  }
  const best = bins.reduce((a, b) => (b.w > a.w ? b : a));
  if (!best.w) return null;
  const lift = (c) => Math.round(Math.min(255, (c / best.w) * 1.15 + 20));
  return `rgb(${lift(best.r)}, ${lift(best.g)}, ${lift(best.b)})`;
}

let player = null;
function play(src) {
  if (player) player.pause();
  player = new Audio(src);
  player.play();
}

let design = null; // { job, chosen }

$('new-char').addEventListener('click', () => {
  $('char-form').hidden = false;
  $('nc-takes').innerHTML = '';
  $('nc-status').textContent = '';
  $('nc-save').disabled = true;
  design = null;
  $('nc-name').focus();
});
$('nc-cancel').addEventListener('click', () => ($('char-form').hidden = true));

$('nc-design').addEventListener('click', async () => {
  const voice = $('nc-voice').value.trim();
  if (!voice) {
    $('nc-status').textContent = 'Describe the voice first.';
    return;
  }
  $('nc-design').disabled = true;
  $('nc-save').disabled = true;
  $('nc-takes').innerHTML = '';
  $('nc-status').textContent = 'Starting the voice designer...';
  const r = await fetch('/api/characters/design', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ voice }),
  });
  const body = await r.json();
  if (!r.ok) {
    $('nc-status').textContent = body.error;
    $('nc-design').disabled = false;
    return;
  }
  design = { job: body.job, chosen: null, takes: body.takes };
  pollDesign();
});

async function pollDesign() {
  const j = await (await fetch(`/api/characters/design/${design.job}`)).json();
  const labels = {
    starting: 'Starting the voice designer (about 30 seconds the first time)...',
    designing: `Designing take ${Math.min(j.takes + 1, design.takes)} of ${design.takes}...`,
    ready: 'Pick the take you like best, then save.',
    failed: `Something went wrong: ${j.error}`,
  };
  $('nc-status').textContent = labels[j.state];
  $('nc-takes').innerHTML = Array.from({ length: j.takes }, (_, i) => i + 1)
    .map(
      (n) => `<label class="take"><input type="radio" name="take" value="${n}" ${design.chosen === n ? 'checked' : ''}>
        Take ${n} <button class="play" data-src="/api/characters/design/${design.job}/take/${n}">&#9654;</button></label>`,
    )
    .join('');
  document.querySelectorAll('#nc-takes .play').forEach((b) =>
    b.addEventListener('click', (e) => {
      e.preventDefault();
      play(b.dataset.src);
    }),
  );
  document.querySelectorAll('#nc-takes input').forEach((r) =>
    r.addEventListener('change', () => {
      design.chosen = +r.value;
      $('nc-save').disabled = false;
    }),
  );
  if (j.state === 'starting' || j.state === 'designing') setTimeout(pollDesign, 1500);
  else $('nc-design').disabled = false;
}

$('nc-save').addEventListener('click', async () => {
  if (!design || !design.chosen) return;
  const payload = {
    name: $('nc-name').value,
    summary: $('nc-summary').value,
    voice: $('nc-voice').value,
    personality: $('nc-personality').value,
    backstory: $('nc-backstory').value,
    job: design.job,
    take: design.chosen,
  };
  $('nc-save').disabled = true;
  $('nc-status').textContent = 'Saving...';
  const r = await fetch('/api/characters', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  const body = await r.json();
  if (!r.ok) {
    $('nc-status').textContent = body.error;
    $('nc-save').disabled = false;
    return;
  }
  $('char-form').hidden = true;
  for (const id of ['nc-name', 'nc-summary', 'nc-voice', 'nc-personality', 'nc-backstory']) $(id).value = '';
  loadCharacters();
});

loadPartners().catch((e) => showError(`Could not load partner options: ${e.message}`));
loadGames().catch((e) => showError(`Could not load games: ${e.message}`));
