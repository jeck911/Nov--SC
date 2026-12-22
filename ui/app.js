'use strict';
{
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);
const SVG = 'http://www.w3.org/2000/svg';
const NONE = '—';

const ICONS = {
  ready: 'M12 3v9M6.5 6.5a8 8 0 1 0 11 0',
  gear: 'M12 3v10M7 8h10M5 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0M13 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0',
  atc: 'M4 20h16M12 20V11M8 11h8l-2-5h-4zM4 5a10 10 0 0 0 0 7M20 5a10 10 0 0 1 0 7',
  mode: 'M12 3l8 17-8-4-8 4z',
  quantum: 'M3 12h11M10 6l6 6-6 6M19 5v14',
  lights: 'M9 6c-6 0-6 12 0 12zM13 7l7-2M13 12h8M13 17l7 2',
  ping: 'M12 12l6-6M12 4a8 8 0 1 0 8 8M12 8a4 4 0 1 0 4 4',
  starmap: 'M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8M3 16c3 3 18-5 18-8s-18 5-18 8',
  mobiglas: 'M7 3h10v18H7zM10 7h4M10 11h4M11 18h2',
  flashlight: 'M3 9h9l4-3v12l-4-3H3zM19 8l2-1M19 12h3M19 16l2 1',
  helmet: 'M4 13a8 8 0 0 1 16 0v4l-4 3H8l-4-3zM7 12h10v3l-2 1H9l-2-1z',
};
const LINKS = {
  idle: ['Se connecter', ''], sim: ['Mode simulé', ''], connecting: ['Connexion…', ''],
  connected: ['Jeu connecté', 'ok'], refused: ['Phrase refusée', 'bad'], offline: ['Jeu introuvable', 'bad'],
};

let tab = 'auto';
let reply = null; // Réponse à un clic, affichée quelques secondes.
let shown = '';

const text = (el, value) => { if (el.textContent !== value) el.textContent = value; };
const num = (v, digits = 0) => v == null ? NONE : v.toLocaleString('fr-FR', { minimumFractionDigits: digits, maximumFractionDigits: digits });
const pct = v => v == null ? NONE : `${Math.round(v * 100)} %`;
const time = s => s == null ? '' : s >= 3600 ? `${Math.floor(s / 3600)} h ${String(Math.floor(s % 3600 / 60)).padStart(2, '0')}` : s >= 60 ? `${Math.floor(s / 60)} min` : `${Math.round(s)} s`;

// Garde les mêmes éléments d'un rafraîchissement à l'autre, pour ne jamais perdre un clic.
function fill(box, items, make, update) {
  const key = items.map(i => i.id ?? i.name).join('|');
  if (box.dataset.key !== key) { box.replaceChildren(...items.map(make)); box.dataset.key = key; }
  items.forEach((item, i) => update(box.children[i], item));
}

function makeButton(b) {
  const el = document.createElement('button');
  el.type = 'button';
  const svg = document.createElementNS(SVG, 'svg');
  for (const [k, v] of Object.entries({ width: 28, height: 28, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': 1.7, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  const path = document.createElementNS(SVG, 'path');
  path.setAttribute('d', ICONS[b.id]);
  svg.append(path);
  const label = document.createElement('span');
  label.append(document.createElement('b'), document.createElement('small'));
  el.append(svg, label);
  el.addEventListener('click', async () => {
    try { say(`${b.name} : ${(await invoke('press', { id: b.id })).toLowerCase()}`, 'contente'); }
    catch (error) { say(String(error), 'clin'); }
  });
  return el;
}
function updateButton(el, b) {
  text(el.querySelector('b'), b.name);
  text(el.querySelector('small'), b.available ? b.state : 'Indisponible');
  el.setAttribute('aria-pressed', b.on);
  el.disabled = !b.available;
}
// Voix : préférences gardées sur ce PC, clé ElevenLabs gardée par Windows.
const prefs = { engine: 'windows', alerts: true, voice: {}, volume: 1, muted: false, ...JSON.parse(localStorage.getItem('voix') ?? '{}') };
const save = () => localStorage.setItem('voix', JSON.stringify(prefs));
let warned = false;
let welcoming = true, waiting = false;
function askPhrase() {
  waiting = welcoming;
  if (!welcoming && !$('setup').open) $('setup').showModal();
}
// Tant que tu n'as rien choisi, Nova prend sa voix intégrée dès qu'elle est téléchargée.
async function preferLocal() {
  if (prefs.chosen && prefs.engine !== 'nova') return;
  try { await invoke('voices', { engine: 'nova' }); prefs.engine = 'nova'; prefs.voice.nova ||= 'F4'; prefs.chosen = true; save(); }
  catch { /* Pas encore là : la voix de Windows en attendant. */ }
}
let playing = null, turn = 0, lastAlert = { key: '', at: 0 };

// Le profil choisi n'existe plus dans Voicebox : on prend une autre voix française.
async function otherLocal(ask) {
  if (prefs.engine !== 'voicebox') return null;
  try {
    const list = await invoke('voices', { engine: 'voicebox' });
    const voice = list.find(v => v.french);
    if (!voice || list.some(v => v.id === prefs.voice.voicebox)) return null;
    prefs.voice.voicebox = voice.id; save();
    return await ask('voicebox');
  } catch { return null; }
}
async function speak(message) {
  if (prefs.engine === 'off' || prefs.muted || !message) return;
  const mine = ++turn;
  const ask = engine => invoke('speak', { engine, voice: prefs.voice[engine] ?? '', text: message });
  let audio;
  try { audio = await ask(prefs.engine); warned = false; }
  catch (error) { audio = await otherLocal(ask); if (!audio) {
    $('voice-error').textContent = String(error);
    if (prefs.engine === 'windows') return;
    if (!warned) { warned = true; note(`Voix Windows en secours. ${error}`); }
    audio = await ask('windows').catch(() => null); // Secours : la voix de Windows.
  } }
  while (listening) await new Promise(done => setTimeout(done, 50)); // Nova ne parle pas en même temps que toi.
  if (!audio || mine !== turn || prefs.muted) return; // Une réponse plus récente est arrivée.
  playing?.pause();
  const url = URL.createObjectURL(new Blob([audio]));
  playing = new Audio(url);
  playing.volume = prefs.volume;
  playing.addEventListener('ended', () => URL.revokeObjectURL(url));
  playing.play().catch(error => { $('voice-error').textContent = String(error); });
}
function readAlert(alert) {
  if (!prefs.alerts || !alert?.urgent) return;
  const key = alert.text.replace(/\d+/g, '');
  if (key === lastAlert.key && Date.now() - lastAlert.at < 30000) return;
  lastAlert = { key, at: Date.now() };
  speak(alert.text);
}
async function listVoices() {
  const engine = prefs.engine;
  $('key-box').hidden = engine !== 'elevenlabs';
  $('voice-box').hidden = engine === 'off';
  $('voice-error').textContent = '';
  $('voice-list').replaceChildren();
  if (engine === 'off') return;
  if (engine === 'elevenlabs') $('key').placeholder = await invoke('has_eleven_key') ? 'Clé enregistrée' : 'Colle ta clé ici';
  try {
    const list = await invoke('voices', { engine });
    if (engine !== prefs.engine) return;
    const group = (label, voices) => { const g = document.createElement('optgroup'); g.label = label; g.append(...voices.map(v => new Option(v.name, v.id))); return g; };
    const french = list.filter(v => v.french), others = list.filter(v => !v.french);
    $('voice-list').replaceChildren(...[french.length && group('Voix françaises', french), others.length && group('Autres voix', others)].filter(Boolean));
    if (!list.length) $('voice-error').textContent = engine === 'voicebox' ? 'Crée d\'abord un profil de voix dans Voicebox.' : 'Aucune voix trouvée.';
    if (list.some(v => v.id === prefs.voice[engine])) $('voice-list').value = prefs.voice[engine];
    prefs.voice[engine] = $('voice-list').value; save();
  } catch (error) { $('voice-error').textContent = String(error); }
}

// Flux : les alertes en cours, puis ce qui vient de se passer.
const past = [];
// Une action répétée reste sur une seule ligne, avec un compteur.
function note(message) {
  if (past[0]?.message === message) { past[0].times++; past[0].when = clock(); }
  else past.unshift({ message, times: 1, when: clock() });
  past.length = Math.min(past.length, 8);
  return past[0];
}
const clock = () => new Date().toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
function drawFeed(alerts, calm) {
  const rows = [
    ...alerts.map(a => ({ text: a.text, when: 'Alerte', kind: a.urgent ? 'urgent' : 'warn' })),
    // Ce que Nova est en train de dire n'est pas répété ici.
    ...past.filter(p => p !== reply?.entry).map(p => ({ text: p.times > 1 ? `${p.message} (×${p.times})` : p.message, when: p.when, kind: '' })),
  ].slice(0, 7);
  if (!rows.length) rows.push({ text: calm, when: '', kind: '' });
  fill($('feed'), rows.map((r, i) => ({ ...r, id: i })), () => {
    const li = document.createElement('li');
    li.append(document.createElement('span'), document.createElement('small'));
    return li;
  }, (li, r) => { text(li.firstChild, r.text); text(li.lastChild, r.when); li.className = r.kind; });
}

function say(message, mood = 'normal', heard = '') {
  const entry = note(heard ? `« ${heard} » : ${message}` : message);
  reply = { message, entry, mood, heard, until: Date.now() + Math.max(mood === 'reflechit' || mood === 'clin' ? 8000 : 4000, message.length * 90) }; }

function makeGauge() {
  const el = document.createElement('div');
  el.innerHTML = '<div class="ring"><svg viewBox="0 0 78 78" aria-hidden="true"><circle cx="39" cy="39" r="34"/><circle class="val" cx="39" cy="39" r="34" pathLength="100"/></svg><strong></strong></div><span></span>';
  return el;
}
function updateGauge(el, g) {
  text(el.querySelector('span'), g.name);
  text(el.querySelector('strong'), pct(g.value));
  const ring = el.querySelector('.val');
  ring.setAttribute('stroke-dasharray', `${(g.value ?? 0) * 100} 200`);
  ring.style.visibility = g.value ? '' : 'hidden';
  el.className = g.value != null && g.value < g.low ? 'low' : '';
}
function makeFact() {
  const el = document.createElement('div');
  el.append(document.createElement('span'), document.createElement('strong'));
  return el;
}
function updateFact(el, f) { text(el.firstChild, f.name); text(el.lastChild, f.value); }

// Une, deux ou quatre faces, dans l'ordre du jeu : avant, arrière, gauche, droite.
const LAYOUT = {
  1: [['Bouclier', -89.9, 269.9, 250, 48]],
  2: [['Avant', -172, -8, 250, 48], ['Arrière', 172, 8, 250, 472]],
  4: [['Avant', -132, -48, 250, 48], ['Arrière', 132, 48, 250, 472], ['Gauche', 138, 222, 36, 240], ['Droite', 42, -42, 464, 240]],
};
function arc(from, to) {
  const at = deg => { const a = deg * Math.PI / 180; return `${250 + 166 * Math.cos(a)} ${250 + 166 * Math.sin(a)}`; };
  return `M${at(from)}A166 166 0 ${Math.abs(to - from) > 180 ? 1 : 0} ${to > from ? 1 : 0} ${at(to)}`;
}
function drawShields(faces) {
  const layout = LAYOUT[faces.length] ?? [];
  const arcs = $('shields'), labels = $('shield-text');
  if (arcs.dataset.n !== String(faces.length)) {
    arcs.dataset.n = faces.length;
    arcs.replaceChildren(...layout.flatMap(([, from, to]) => ['#123a5a', ''].map(color => {
      const p = document.createElementNS(SVG, 'path');
      p.setAttribute('d', arc(from, to));
      p.setAttribute('pathLength', 100);
      if (color) p.setAttribute('stroke', color);
      return p;
    })));
    labels.replaceChildren(...layout.flatMap(([name, , , x, y]) => [['big', x, y, ''], ['small', x, y + 20, name]].map(([cls, tx, ty, t]) => {
      const el = document.createElementNS(SVG, 'text');
      el.setAttribute('class', cls); el.setAttribute('x', tx); el.setAttribute('y', y > 400 ? ty - 6 : ty - 14);
      el.textContent = t;
      return el;
    })));
  }
  layout.forEach((_, i) => {
    const level = faces[i], low = level < .5, bar = arcs.children[i * 2 + 1], label = labels.children[i * 2];
    bar.setAttribute('stroke', low ? '#ff9d5c' : '#35d6ff');
    bar.setAttribute('stroke-dasharray', `${level * 100} 200`);
    bar.style.visibility = level > .005 ? '' : 'hidden';
    text(label, pct(level));
    label.setAttribute('class', low ? 'big low' : 'big');
  });
}

function render({ link, view: v }) {
  const [label, dot] = LINKS[link];
  text($('link-text'), label);
  $('dot').className = dot;
  $('board').hidden = link !== 'sim';

  const ship = tab === 'auto' ? v.piloting : tab === 'ship';
  document.body.className = ship ? 'ship' : 'foot';
  $('ship-art').style.display = ship ? '' : 'none';
  $('foot-art').style.display = ship ? 'none' : '';
  document.querySelectorAll('[data-tab]').forEach(b => b.setAttribute('aria-pressed', b.dataset.tab === tab));

  const s = v.ship;
  if (v.session === 'game') {
    text($('title'), ship ? s?.name ?? 'Aucun vaisseau' : v.place ?? 'Lieu inconnu');
    text($('subtitle'), ship ? (s ? (s.landed ? 'Posé' : 'En vol') : 'Prends les commandes') : v.situation + (v.armistice ? ', zone d\'armistice' : ''));
  } else {
    text($('title'), 'Nova');
    text($('subtitle'), link !== 'connected' ? '' : v.session === 'loading' ? 'Chargement du jeu' : 'Menu principal');
  }

  fill($('buttons'), ship ? v.ship_buttons : v.foot_buttons, makeButton, updateButton);
  drawShields(s?.shields ?? []);
  text($('heart'), v.heart_rate == null ? NONE : `${num(v.heart_rate)} bpm`);
  text($('body'), v.body_temp == null ? NONE : `${num(v.body_temp, 1)} °C`);

  const health = { name: 'Santé', value: v.health, low: .5 }, oxygen = { name: 'Oxygène', value: v.oxygen, low: .3 };
  fill($('gauges'), ship
    ? [{ name: 'Coque', value: s?.hull, low: .5 }, { name: 'Hydrogène', value: s?.hydrogen, low: .2 }, { name: 'Carburant quantum', value: s?.quantum_fuel, low: .2 }, health, oxygen]
    : [health, oxygen, { name: 'Faim', value: v.hunger, low: .35 }, { name: 'Hydratation', value: v.thirst, low: .35 }], makeGauge, updateGauge);
  const crime = { name: 'CrimeStat', value: v.balance == null ? NONE : v.crime_stat ? String(v.crime_stat) : 'Aucun' };
  const money = { name: 'Solde', value: v.balance == null ? NONE : `${num(v.balance)} aUEC` };
  const jump = s ? [s.destination ?? s.quantum, time(s.eta)].filter(Boolean).join(', ') : NONE;
  fill($('facts'), ship
    ? [{ name: 'Vitesse', value: s?.speed == null ? NONE : `${num(s.speed)} m/s` }, { name: 'Quantum', value: jump }, { name: 'Lieu', value: v.place ?? NONE }, crime, money]
    : [{ name: 'Extérieur', value: v.outside_temp == null ? NONE : `${num(v.outside_temp)} °C` }, { name: 'Air', value: v.breathable == null ? NONE : v.breathable ? 'Respirable' : 'Irrespirable' }, { name: 'Pression', value: v.pressure == null ? NONE : `${num(v.pressure, 1)} atm` }, crime, money], makeFact, updateFact);

  const c = v.contract;
  text($('c-giver'), c?.giver ?? '');
  text($('c-title'), c ? c.title || 'Contrat sans titre' : 'Aucun contrat suivi');
  text($('c-goal'), c ? c.objective ?? '' : 'Suis un contrat dans ton mobiGlas pour le voir ici.');
  text($('c-count'), c?.total ? `${c.done} ${c.done > 1 ? 'objectifs' : 'objectif'} sur ${c.total}` : '');
  text($('c-time'), c ? time(c.seconds_left) : '');
  const steps = c && c.total <= 20 ? `${c.done}/${c.total}` : '';
  if ($('c-steps').dataset.key !== steps) {
    $('c-steps').dataset.key = steps;
    $('c-steps').replaceChildren(...Array.from({ length: steps ? c.total : 0 }, (_, i) => { const el = document.createElement('i'); if (i < c.done) el.className = 'done'; return el; }));
  }

  if (reply && reply.until < Date.now()) reply = null;
  const [first] = v.alerts;
  if (link === 'connected' || link === 'sim') readAlert(first);
  const calm = { idle: 'Connecte-moi au jeu ou lance le mode simulé.', connecting: 'Je cherche le jeu.', refused: 'Le jeu refuse la phrase secrète. Copie-la à nouveau.', offline: 'Je ne trouve pas le jeu. Je réessaie tout seul.' }[link]
    ?? (v.session === 'game' ? 'Tout va bien.' : 'J\'attends que tu entres en jeu.');
  const urgent = !reply && first?.urgent;
  $('nova').className = `${urgent ? 'urgent' : ''} ${playing && !playing.paused && !playing.ended ? 'talking' : ''}`;
  const awake = v.session === 'game';
  const pose = `nova/${reply?.mood ?? (urgent ? 'alerte' : link === 'connecting' ? 'reflechit' : link === 'refused' ? 'clin' : awake ? 'normal' : 'dodo')}.png`;
  if ($('pose').getAttribute('src') !== pose) $('pose').setAttribute('src', pose);
  $('says').classList.toggle('long', (reply?.message.length ?? 0) > 90);
  text($('heard'), reply?.heard ? `« ${reply.heard} »` : '');
  drawFeed(v.alerts, calm);
  const date = new Date();
  text($('hour'), date.toLocaleTimeString('fr-FR'));
  text($('date'), date.toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' }));
  text($('says'), reply?.message ?? (urgent ? 'Attention, alerte en cours !' : first ? 'Jette un œil aux alertes.' : calm));

  if (shown !== link) {
    if (link === 'connected' && $('setup').open) $('setup').close();
    if (link === 'idle' && shown === '') askPhrase();
    if (link === 'refused') { $('setup-error').textContent = 'Le jeu refuse cette phrase. Copie-la à nouveau.'; askPhrase(); }
    shown = link;
  }
}

document.querySelectorAll('[data-tab]').forEach(b => b.addEventListener('click', () => { tab = b.dataset.tab; }));
$('board').addEventListener('click', () => invoke('sim_board'));
$('link').addEventListener('click', () => { $('setup-error').textContent = ''; $('setup').showModal(); });
$('close').addEventListener('click', () => $('setup').close());
$('sim').addEventListener('click', async () => { await invoke('simulate'); $('setup').close(); });
$('forget').addEventListener('click', async () => {
  try { await invoke('forget'); $('phrase').value = ''; $('setup-error').textContent = 'Phrase oubliée.'; }
  catch (error) { $('setup-error').textContent = String(error); }
});
$('setup-form').addEventListener('submit', async event => {
  event.preventDefault();
  $('setup-error').textContent = 'Connexion en cours…';
  shown = 'pending';
  try { await invoke('connect', { phrase: $('phrase').value, remember: $('remember').checked }); $('phrase').value = ''; }
  catch (error) { $('setup-error').textContent = String(error); }
});
// Parler : on maintient, on parle, on relâche.
let listening = false, holding = false;
const micTexts = () => {
  $('mic-text').textContent = listening ? 'Je t\'écoute, parle' : 'Maintiens pour parler';
  $('mic-hint').textContent = listening ? 'Relâche quand tu as fini' : prefs.bind ? `Raccourci : ${prefs.bind.name}` : 'Raccourci à choisir dans « Voix de Nova »';
  $('bind-text').textContent = prefs.bind ? `${prefs.bind.name}. Ce bouton agit aussi dans le jeu : prends-en un que tu n'utilises pas.` : 'Clavier, souris, manette ou HOTAS. Il marche aussi quand le jeu est au premier plan.';
};
const hold = down => { if (down !== holding) { holding = down; invoke('hold', { down }); } };
$('mic').addEventListener('pointerdown', e => { if (e.button === 0) { $('mic').setPointerCapture(e.pointerId); hold(true); } });
for (const end of ['pointerup', 'pointercancel', 'lostpointercapture', 'blur']) $('mic').addEventListener(end, () => hold(false));
$('mic').addEventListener('keydown', e => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) hold(true); } });
$('mic').addEventListener('keyup', e => { if (e.key === ' ' || e.key === 'Enter') hold(false); });
window.addEventListener('blur', () => hold(false));
listen('ear', ({ payload: { step, level, problem } }) => {
  if (step === 'opening') { playing?.pause(); turn++; }
  if (step === 'thinking') reply = { message: 'Je réfléchis…', mood: 'reflechit', heard: '', until: Infinity };
  if (step === 'ready' || step === 'closed') {
    listening = step === 'ready';
    $('mic').setAttribute('aria-pressed', listening);
    micTexts();
    if (listening) reply = { message: 'Je t\'écoute.', mood: 'reflechit', heard: '', until: Infinity };
    else if (problem) say(problem, 'clin');
    else if (reply?.until === Infinity) reply = null;
  }
  $('mic').style.setProperty('--level', Math.min(1, Math.sqrt(level) * 1.6).toFixed(2));
});
const drawSound = () => {
  $('mute').setAttribute('aria-pressed', prefs.muted);
  $('mute').title = prefs.muted ? 'Remettre la voix de Nova' : 'Couper la voix de Nova';
  $('volume').value = prefs.muted ? 0 : prefs.volume * 100;
};
$('mute').addEventListener('click', () => {
  prefs.muted = !prefs.muted;
  if (prefs.muted) playing?.pause(); else prefs.volume ||= 1;
  if (playing) playing.volume = prefs.volume;
  save(); drawSound();
});
$('volume').addEventListener('input', () => {
  prefs.volume = $('volume').value / 100;
  prefs.muted = prefs.volume === 0;
  if (playing) { playing.volume = prefs.volume; if (prefs.muted) playing.pause(); }
  save(); drawSound();
});
drawSound();
let learning = false;
const swallow = e => { if (learning) { e.preventDefault(); e.stopPropagation(); } };
for (const type of ['keydown', 'keyup', 'mouseup', 'auxclick']) window.addEventListener(type, swallow, true);
$('voice').addEventListener('cancel', swallow);
$('bind').addEventListener('click', async () => {
  if (learning) return;
  learning = true;
  $('bind').textContent = 'Appuie sur un bouton…';
  $('bind-text').textContent = 'Touche, bouton de souris, de manette ou de HOTAS. Échap pour annuler.';
  const found = await invoke('learn').catch(() => null);
  if (found) { prefs.bind = found; save(); invoke('bind', { binding: found }); }
  setTimeout(() => { learning = false; }, 400); // Le relâchement ne doit rien déclencher ici.
  $('bind').textContent = 'Choisir un bouton';
  micTexts();
});
$('unbind').addEventListener('click', () => { prefs.bind = null; save(); invoke('bind', { binding: null }); micTexts(); });
if (prefs.bind) invoke('bind', { binding: prefs.bind });
micTexts();
$('voice-open').addEventListener('click', () => { $('engine').value = prefs.engine; $('alerts').checked = prefs.alerts; $('voice').showModal(); listVoices(); });
$('about-open').addEventListener('click', () => { $('about-error').textContent = ''; $('about').showModal(); });
$('about-close').addEventListener('click', () => $('about').close());
for (const what of ['discord', 'licences']) $('about-' + what).addEventListener('click', () => invoke('open', { what }).catch(error => { $('about-error').textContent = String(error); }));
$('voice-close').addEventListener('click', () => $('voice').close());
$('engine').addEventListener('change', () => { prefs.engine = $('engine').value; prefs.chosen = true; save(); listVoices(); });
$('voice-list').addEventListener('change', () => { prefs.voice[prefs.engine] = $('voice-list').value; save(); });
$('alerts').addEventListener('change', () => { prefs.alerts = $('alerts').checked; save(); });
$('voice-test').addEventListener('click', () => { $('voice-error').textContent = ''; speak('Bonjour, je suis prêt.'); });
$('key-save').addEventListener('click', async () => {
  try { await invoke('save_eleven_key', { key: $('key').value }); $('key').value = ''; await listVoices(); }
  catch (error) { $('voice-error').textContent = String(error); }
});
document.querySelectorAll('.wave').forEach(w => w.replaceChildren(...Array.from({ length: 14 }, (_, i) => { const bar = document.createElement('i'); bar.style.setProperty('--k', (.45 + (i * 7 % 10) / 18).toFixed(2)); return bar; })));
invoke('phrases').then(list => { $('phrases').textContent = list.join(' · '); });
listen('spoken', ({ payload }) => { say(payload.reply, payload.mood, payload.heard); speak(payload.reply); });
listen('snapshot', event => render(event.payload));
// Premier lancement : les modèles se téléchargent une seule fois.
// La connexion au jeu attend que cette fenêtre soit fermée.
const giga = bytes => (bytes / 1e9).toLocaleString('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' Go';
let speed = null;
invoke('models_missing').then(bytes => {
  welcoming = bytes > 0;
  if (!bytes) { if (waiting) askPhrase(); return; }
  $('models-text').textContent = `Taille : ${giga(bytes)}.`;
  $('models').showModal();
});
$('models').addEventListener('close', () => { welcoming = false; if (waiting) askPhrase(); });
$('models-later').addEventListener('click', () => $('models').close());
$('models-go').addEventListener('click', () => {
  $('models-error').textContent = ''; $('models-go').hidden = true; $('models-bar').hidden = false; speed = null;
  $('models-later').textContent = 'Continuer en arrière-plan';
  $('models-text').textContent = 'Connexion…';
  invoke('models_download');
});
listen('setup', ({ payload: { done, total, finished, problem } }) => {
  if (problem) { $('models-error').textContent = problem; $('models-go').textContent = 'Reprendre'; $('models-go').hidden = false; $('models-later').textContent = 'Plus tard'; if (!$('models').open) $('models').showModal(); return; }
  if (finished) { $('models').close(); say('Tout est prêt. On peut discuter !', 'contente'); preferLocal(); return; }
  speed ??= { at: Date.now(), done };
  const rate = (done - speed.done) / (Date.now() - speed.at), left = rate > 0 && Date.now() - speed.at > 4000 ? Math.ceil((total - done) / rate / 60000) : 0;
  $('models-bar').value = done / total;
  $('models-text').textContent = `${giga(done)} sur ${giga(total)}` + (left ? `, encore ${left} min environ` : '');
});
preferLocal();
}
