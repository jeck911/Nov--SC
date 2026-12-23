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
  emotes: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M8 14c2 3 6 3 8 0M9 9v1M15 9v1',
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
    if (b.id === 'emotes') { openEmotes(); return; }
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
// Emotes : la liste vient du jeu, les favoris restent sur ce PC.
const EMOTES = { agree: 'Oui', angry: 'En colère', atease: 'Repos', attention: 'Garde-à-vous', blah: 'Blabla', bored: 'Ennui', bow: "S'incliner", burp: 'Roter', cheer: 'Acclamer', chicken: 'Poulet', clap: 'Applaudir', come: 'Viens', cry: 'Pleurer', dance: 'Danser', disagree: 'Non', failure: 'Raté', flex: 'Montrer ses muscles', flirt: 'Séduire', follow: 'Suis-moi', forward: 'En avant', gasp: 'Surprise', gloat: 'Se vanter', greet: 'Accueillir', laugh: 'Rire', launch: 'Décollage', left: 'À gauche', no: 'Non', point: 'Montrer du doigt', right: 'À droite', rude: 'Geste grossier', salute: 'Salut militaire', sit: "S'asseoir", sleep: 'Dormir', smell: 'Ça sent mauvais', stop: 'Stop', taunt: 'Provoquer', threaten: 'Menacer', wait: 'Attends', wave: 'Coucou', whistle: 'Siffler', yes: 'Oui' };
const favorites = new Set(JSON.parse(localStorage.getItem('emotes') ?? '[]'));
const flat = s => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
let emotes = [];
function emoteName(id) {
  const raw = id.slice('emote_'.length), words = raw.replace(/_+/g, ' ').trim();
  return EMOTES[raw.toLowerCase()] ?? words.charAt(0).toUpperCase() + words.slice(1);
}
function emoteRow(e) {
  const row = document.createElement('div'), play = document.createElement('button'), star = document.createElement('button');
  play.type = star.type = 'button';
  play.className = 'play'; play.textContent = play.title = e.name;
  play.addEventListener('click', async () => {
    try { await invoke('emote', { name: e.id }); $('emote-note').textContent = `${e.name} : c'est fait.`; }
    catch (error) { $('emote-note').textContent = `${e.name} : ${error}`; }
  });
  const kept = favorites.has(e.id);
  star.className = 'star'; star.textContent = kept ? '★' : '☆'; star.dataset.id = e.id;
  star.setAttribute('aria-pressed', kept); star.setAttribute('aria-label', `${e.name} en favori`);
  star.addEventListener('click', () => {
    if (!favorites.delete(e.id)) favorites.add(e.id);
    localStorage.setItem('emotes', JSON.stringify([...favorites]));
    listEmotes();
    document.querySelector(`.star[data-id="${CSS.escape(e.id)}"]`)?.focus();
  });
  row.append(play, star);
  return row;
}
function listEmotes() {
  const words = flat($('emote-search').value).split(' ').filter(Boolean);
  const found = emotes.filter(e => words.every(w => e.key.includes(w)));
  const group = (title, list) => { if (!list.length) return []; const h = document.createElement('h3'); h.textContent = title; return [h, ...list.map(emoteRow)]; };
  $('emote-list').replaceChildren(...group('Favoris', found.filter(e => favorites.has(e.id))), ...group('Toutes les emotes', found.filter(e => !favorites.has(e.id))));
  $('emote-note').textContent = !emotes.length ? 'Le jeu ne propose aucune emote pour le moment.' : !found.length ? 'Aucune emote ne correspond.' : '';
}
async function openEmotes() {
  const ids = await invoke('emotes').catch(() => []);
  emotes = [...new Set(ids)].map(id => { const name = emoteName(id); return { id, name, key: flat(`${name} ${id.replace(/_/g, ' ')}`) }; }).sort((a, b) => a.name.localeCompare(b.name, 'fr'));
  $('emote-search').value = '';
  listEmotes();
  $('emotes').showModal();
}
$('emote-search').addEventListener('input', listEmotes);
$('emotes-close').addEventListener('click', () => $('emotes').close());
// Voix : préférences gardées sur ce PC, clé ElevenLabs gardée par Windows.
const prefs = { engine: 'windows', alerts: true, voice: {}, volume: 1, muted: false, ...JSON.parse(localStorage.getItem('voix') ?? '{}') };
// Avant, un seul bouton était possible : on le garde.
prefs.binds ??= prefs.bind ? [prefs.bind] : [];
delete prefs.bind;
const save = () => localStorage.setItem('voix', JSON.stringify(prefs));
// ElevenLabs était déjà choisi avant l'avertissement : la voix incluse parle en attendant l'accord.
const askOnline = prefs.engine === 'elevenlabs' && !prefs.online;
if (askOnline) { prefs.engine = 'nova'; save(); }
let warned = false;
let welcoming = true, waiting = false;
function askPhrase() {
  waiting = welcoming;
  if (!welcoming && !$('setup').open) $('setup').showModal();
}
// Tant que tu n'as rien choisi, Nova prend sa voix intégrée dès qu'elle est téléchargée.
async function preferLocal() {
  if (prefs.chosen && prefs.engine !== 'nova') return;
  try {
    const wanted = prefs.voice.nova ?? 'douce', list = await invoke('voices', { engine: 'nova', voice: wanted });
    const kept = list.some(v => v.id === wanted) ? wanted : 'douce';
    prefs.engine = 'nova'; prefs.voice.nova = kept; prefs.chosen = true; save();
  } catch { /* Pas encore là : la voix de Windows en attendant. */ }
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
// Une longue réponse est dite phrase par phrase : la première part sans attendre les autres.
function sentences(message) {
  const out = [];
  for (const piece of message.match(/[^.!?…]+[.!?…]*[»"]?\s*/g) ?? [message]) {
    if (out.length && out.at(-1).length < 25) out[out.length - 1] += piece; else out.push(piece);
  }
  if (out.length > 1 && out.at(-1).length < 12) out.splice(-2, 2, out.at(-2) + out.at(-1));
  return out;
}
async function voiceOf(message) {
  const ask = engine => invoke('speak', { engine, voice: prefs.voice[engine] ?? '', text: message });
  try { const audio = await ask(prefs.engine); warned = false; return audio; }
  catch (error) {
    const audio = await otherLocal(ask);
    if (audio) return audio;
    $('voice-error').textContent = String(error);
    if (prefs.engine === 'elevenlabs') { // Sans Internet ou sans crédits : la voix incluse prend le relais.
      const local = await invoke('speak', { engine: 'nova', voice: prefs.voice.nova ?? 'douce', text: message }).catch(() => null);
      if (local) { if (!warned) { warned = true; say(`Voix incluse en secours. ${error}`, 'clin'); } return local; }
    }
    if (prefs.engine === 'windows') return null;
    if (!warned) { warned = true; say(`Voix Windows en secours. ${error}`, 'clin'); }
    return ask('windows').catch(() => null); // Secours : la voix de Windows.
  }
}
async function speak(message) {
  if (prefs.engine === 'off' || prefs.muted || !message) return;
  const mine = ++turn;
  let before = null; // La phrase d'avant, encore en train d'être dite.
  for (const part of ['nova', 'voicebox'].includes(prefs.engine) ? sentences(message) : [message]) {
    const audio = await voiceOf(part);
    await before;
    while (listening) await new Promise(done => setTimeout(done, 50)); // Nova ne parle pas en même temps que toi.
    if (!audio || mine !== turn || prefs.muted) return; // Une réponse plus récente est arrivée.
    playing?.pause();
    const url = URL.createObjectURL(new Blob([audio]));
    const sound = playing = new Audio(url);
    sound.volume = prefs.volume;
    before = new Promise(done => { for (const end of ['ended', 'pause', 'error']) sound.addEventListener(end, done, { once: true }); }).then(() => URL.revokeObjectURL(url));
    sound.play().catch(error => { $('voice-error').textContent = String(error); sound.dispatchEvent(new Event('error')); });
  }
}
function readAlert(alert) {
  if (!prefs.alerts || !alert?.urgent) return;
  const key = alert.key + alert.level;
  if (key === lastAlert.key && Date.now() - lastAlert.at < 30000) return;
  lastAlert = { key, at: Date.now() };
  speak(alert.text);
}
async function listVoices() {
  const engine = prefs.engine;
  $('key-box').hidden = engine !== 'elevenlabs';
  $('voice-box').hidden = engine === 'off';
  $('online-note').hidden = engine !== 'elevenlabs';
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

function say(message, mood = 'normal', heard = '') {
  reply = { message, mood, heard, until: Date.now() + Math.max(mood === 'reflechit' || mood === 'clin' ? 8000 : 6000, message.length * 90) };
}

// Vert, jaune, orange puis rouge : les mêmes paliers que les blessures.
const shade = level => level == null ? '' : level >= .8 ? 'l4' : level >= .5 ? 'l3' : level >= .25 ? 'l2' : 'l1';
// Une ligne : nom, barre, pourcentage.
function makeBar() {
  const el = document.createElement('div');
  el.innerHTML = '<span></span><i><b></b></i><strong></strong>';
  return el;
}
function updateBar(el, g) {
  text(el.querySelector('span'), g.name);
  text(el.querySelector('strong'), g.note ?? pct(g.value));
  el.querySelector('b').style.width = `${(g.value ?? 0) * 100}%`;
  el.className = g.note ? 'noted' : shade(g.value);
}
// Une jauge ronde : icône au centre, pourcentage dessous.
const DIALS = {
  health: 'M12 5v14M5 12h14',
  oxygen: 'M12 4v8M12 9c-1 3-2 3-3 3M12 9c1 3 2 3 3 3M9 7c-4 1-6 6-6 11 0 3 6 2 6-1zM15 7c4 1 6 6 6 11 0 3-6 2-6-1z',
  thirst: 'M12 3c4 5 6 8 6 11a6 6 0 0 1-12 0c0-3 2-6 6-11z',
  hunger: 'M7 3v7a2.5 2.5 0 0 0 5 0V3M9.5 12v9M17 21V3c-3 2-3 7-3 10h3',
};
function makeDial(g) {
  const el = document.createElement('div'), ring = 'M23.2 90.9A48 48 0 1 1 96.8 90.9';
  el.innerHTML = `<svg viewBox="0 0 120 106" aria-hidden="true"><path class="track" d="${ring}"/><path class="val" pathLength="100" d="${ring}"/><path class="ico" transform="translate(36 34) scale(2)" d="${DIALS[g.id]}"/></svg><strong></strong><span></span>`;
  return el;
}
function updateDial(el, g) {
  text(el.querySelector('span'), g.name);
  text(el.querySelector('strong'), pct(g.value));
  const val = el.querySelector('.val');
  val.setAttribute('stroke-dasharray', `${(g.value ?? 0) * 100} 200`);
  val.style.visibility = g.value ? '' : 'hidden';
  el.className = shade(g.value);
}
// Dans l'ordre donné par le jeu.
const SYSTEMS = ['Armes', 'Moteurs', 'Boucliers', 'Refroidissement', 'Radar', 'Air à bord'];
function makeFact() {
  const el = document.createElement('div');
  el.append(document.createElement('span'), document.createElement('strong'));
  return el;
}
function updateFact(el, f) { text(el.firstChild, f.name); text(el.lastChild, f.value); el.lastChild.className = f.tone ?? ''; }

// Quatre plaques autour du vaisseau, dans l'ordre du jeu : avant, arrière, gauche, droite.
const PLATES = [
  ['M172 44Q320 12 468 44L454 92Q320 64 186 92Z', 320, 60],
  ['M186 398Q320 426 454 398L468 446Q320 478 172 446Z', 320, 445],
  ['M112 88C56 180 56 300 112 392L134 306C122 262 122 218 134 174Z', 98, 246],
  ['M528 88C584 180 584 300 528 392L506 306C518 262 518 218 506 174Z', 542, 246],
];
// Un bouclier d'un seul tenant entoure tout le vaisseau : quatre plaques, un seul chiffre.
const faceOf = (faces, i) => faces.length === 1 ? 0 : i < faces.length ? i : -1;
function drawShields(faces, on, rest) {
  const plates = $('shields'), labels = $('shield-text');
  if (!plates.children.length) {
    plates.append(...PLATES.map(([d]) => { const el = document.createElementNS(SVG, 'path'); el.setAttribute('d', d); return el; }));
    labels.append(...PLATES.map(([, x, y]) => { const el = document.createElementNS(SVG, 'text'); el.setAttribute('x', x); el.setAttribute('y', y); return el; }));
  }
  PLATES.forEach((_, i) => {
    const face = faceOf(faces, i), level = faces[face], alive = on && level > .005;
    plates.children[i].setAttribute('class', face < 0 ? 'none' : alive ? shade(level) : 'off');
    plates.children[i].style.fillOpacity = alive ? .1 + .35 * level : 0;
    text(labels.children[i], face < 0 || i > 0 && (rest || faces.length === 1) ? '' : rest ? 'Coupés en NAV' : on ? pct(level) : 'Éteint');
    labels.children[i].setAttribute('class', alive ? shade(level) : 'off');
  });
}
// Les logos du Fan Kit officiel, jamais modifiés. Sans logo, un vaisseau dessiné et un écusson montrent les initiales du constructeur.
const LOGOS = [['roberts space', 'rsi'], ['musashi', 'misc'], ...['aegis', 'anvil', 'aopoa', 'argo', 'banu', 'consolidated', 'crusader', 'drake', 'esperia', 'gatac', 'greycat', 'kruger', 'mirai', 'misc', 'origin', 'tumbril'].map(n => [n, n]), ['grey', 'greys']];
$('community').addEventListener('error', () => { $('community').hidden = true; });
const missing = new Set();
const logoOf = maker => { const name = (maker ?? '').toLowerCase(), file = LOGOS.find(([start]) => name.startsWith(start))?.[1]; return missing.has(file) ? undefined : file; };
$('logo').addEventListener('error', () => missing.add($('logo').dataset.name));
const initials = maker => { const words = (maker ?? '').split(/[^A-Za-zÀ-ÿ0-9']+/).filter(Boolean); return (words.length > 1 ? words.map(w => w[0]).join('') : words[0] ?? '').slice(0, 4).toUpperCase(); };
const metres = m => m == null ? NONE : m >= 1e9 ? `${num(m / 1e9, 1)} M km` : m >= 1000 ? `${num(m / 1000, 1)} km` : `${num(m)} m`;

// La zone du haut : le plus grave en grand, le reste dessous. En voyage quantum, le temps et la distance prennent la grande place.
const eta = s => s == null ? NONE : s < 60 ? `${num(s)} s` : s < 3600 ? `${Math.floor(s / 60)} min ${String(Math.floor(s % 60)).padStart(2, '0')} s` : `${Math.floor(s / 3600)} h ${String(Math.floor(s % 3600 / 60)).padStart(2, '0')} min`;
const makeLine = () => document.createElement('li');
function updateLine(el, a) { text(el, a.text.replace(/\.$/, '')); el.className = a.level; }
function drawZone(v, s) {
  const zone = $('zone');
  zone.hidden = v.session !== 'game';
  const trip = !!s?.traveling;
  const notes = v.note && !s?.traveling ? [{ id: 'note', text: v.note, level: 'bleu' }] : [];
  const list = [...v.alerts.map(a => ({ id: a.key, text: a.text, level: a.level })), ...notes];
  const main = trip ? null : list[0] ?? { text: 'Tout va bien', level: 'vert' };
  // En voyage, le temps restant garde toujours la grande place : les alertes se lisent juste dessous.
  const under = (trip ? list : list.slice(1)).slice(0, 3);
  zone.className = main?.level ?? `voyage ${list[0]?.level ?? ''}`;
  $('zone-main').hidden = trip;
  $('zone-trip').hidden = !trip;
  text($('zone-main'), main?.text.replace(/\.$/, '') ?? '');
  if (trip) { text($('trip-to'), s.destination ? `Vers ${s.destination}` : 'Voyage quantum'); text($('trip-time'), eta(s.eta)); text($('trip-far'), metres(s.distance)); }
  fill($('zone-more'), under.slice(0, 3), makeLine, updateLine);
}

function render({ link, view: v }) {
  const [label, dot] = LINKS[link];
  text($('link-text'), label);
  $('dot').className = dot;
  $('board').hidden = link !== 'sim';

  const ship = tab === 'auto' ? v.piloting : tab === 'ship';
  document.body.className = ship ? 'ship' : 'foot';
  document.querySelectorAll('[data-tab]').forEach(b => b.setAttribute('aria-pressed', b.dataset.tab === tab));

  const s = v.ship;
  if (v.session === 'game') {
    text($('title'), ship ? s?.name ?? 'Aucun vaisseau' : v.place ?? 'Lieu inconnu');
    text($('subtitle'), ship ? (s ? s.maker : 'Prends les commandes') : v.region + (v.armistice ? (v.region ? ', ' : '') + 'zone d\'armistice' : ''));
  } else {
    text($('title'), 'Nova');
    text($('subtitle'), link !== 'connected' ? '' : v.session === 'loading' ? 'Chargement du jeu' : 'Menu principal');
  }

  // Le mode de vol et le ping restent possibles à la voix.
  fill($('buttons'), ship ? v.ship_buttons.filter(b => b.id !== 'mode' && b.id !== 'ping') : [...v.foot_buttons, { id: 'emotes', name: 'Emotes', state: 'Chercher et jouer', on: false, available: v.foot_buttons.some(b => b.available) }], makeButton, updateButton);
  // En NAV, une seule mention suffit : c'est normal.
  drawShields(s?.shields ?? [], s?.shields_on && !s?.shields_rest, s?.shields_rest);
  const sigle = initials(s?.maker), logo = logoOf(s?.maker);
  if (logo && $('logo').dataset.name !== logo) { $('logo').dataset.name = logo; $('logo').setAttribute('href', `logos/${logo}.png`); }
  $('logo').style.display = logo ? '' : 'none'; $('craft').style.display = logo ? 'none' : '';
  text($('badge-text'), sigle); $('badge').style.display = sigle && !logo ? '' : 'none';
  text($('ship-name'), s?.name ?? 'Aucun vaisseau'); text($('ship-maker'), s ? s.maker : 'Prends les commandes');
  fill($('facts'), [{ name: 'Vitesse', value: s?.speed == null ? NONE : `${num(s.speed)} m/s` },
    { name: 'Altitude', value: metres(s?.altitude) }], makeFact, updateFact);
  $('p-arms').hidden = !ship;
  text($('group'), s?.group === 'All Weapons' ? 'Toutes les armes' : s?.group ?? '');
  fill($('arms'), (s?.weapons ?? []).map(a => ({ name: a.count > 1 ? `${a.count} × ${a.name}` : a.name, value: s.weapons_rest ? 'Coupé' : a.ready === a.count ? 'Prêt' : a.ready ? `${a.ready} sur ${a.count}` : 'Pas prêt', tone: s.weapons_rest ? 'dim' : a.ready === a.count ? 'good' : 'warn' })), makeFact, updateFact);
  const rest = { armistice: 'Coupées : zone d\'armistice', nav: 'Coupées en NAV' }[s?.weapons_rest];
  $('arms-rest').hidden = !rest; text($('arms-rest'), rest ?? '');
  fill($('fight'), [{ name: 'Mode', value: s?.mode || NONE }, { name: 'Tir', value: s?.staggered == null ? NONE : s.staggered ? 'Alterné' : 'Groupé' },
    { name: 'Leurres', value: num(s?.decoys) }, { name: 'Brouillage', value: num(s?.noise) }], makeFact, updateFact);
  fill($('tanks'), [{ name: 'Coque', value: s?.hull }, { name: 'Hydrogène', value: s?.hydrogen, note: s?.engines_off && s.hydrogen == null ? 'Moteurs éteints' : null }, { name: 'Quantum', value: s?.quantum_fuel, note: s?.engines_off && s.quantum_fuel == null ? 'Moteurs éteints' : null }], makeBar, updateBar);
  const open = s?.doors_open, locked = s?.doors_locked;
  text($('doors'), open == null ? NONE : open ? 'Ouvertes' : locked ? 'Fermées à clé' : 'Fermées');
  $('doors').className = open && !s.landed ? 'warn' : '';
  const faults = s?.faults;
  text($('faults'), !faults ? NONE : faults.map(f => f.major ? f.name : `${f.name} (léger)`).join(', ') || 'Aucune');
  $('faults').className = !faults ? '' : !faults.length ? 'good' : faults.some(f => f.major) ? 'bad' : 'warn';
  $('assists-row').hidden = !s?.assists_off.length;
  text($('assists'), s?.assists_off.join(', ') ?? '');
  // Coupé par le jeu : c'est normal, donc ni orange ni compté comme éteint.
  const normal = [!!s?.weapons_rest, !!s?.traveling, !!s?.shields_rest];
  const off = s?.systems && SYSTEMS.filter((_, i) => !s.systems[i] && !normal[i]);
  text($('systems'), !off ? NONE : !off.length ? 'Tous allumés' : off.length === SYSTEMS.length ? 'Tous éteints' : `Éteint : ${off.join(', ')}`);
  $('systems').className = !off ? '' : off.length ? 'warn' : 'good';
  fill($('dials-l'), [{ id: 'health', name: 'Santé', value: v.health }, { id: 'oxygen', name: 'Oxygène', value: v.oxygen }], makeDial, updateDial);
  fill($('dials-r'), [{ id: 'thirst', name: 'Soif', value: v.thirst }, { id: 'hunger', name: 'Faim', value: v.hunger }], makeDial, updateDial);
  $('vitals').hidden = ship || v.session !== 'game';
  fill($('vitals'), [{ name: 'Cœur', value: v.heart == null ? NONE : `${num(v.heart)} bpm` }, { name: 'Corps', value: v.body_temp == null ? NONE : `${num(v.body_temp, 1)} °C` },
    ...(v.drugs > 0 ? [{ name: 'Drogue', value: ['', 'Légère', 'Forte', 'Overdose'][Math.min(3, v.drugs)], tone: v.drugs > 2 ? 'bad' : 'warn' }] : [])], makeFact, updateFact);
  drawZone(v, ship ? s : null);
  text($('air'), v.breathable == null ? NONE : v.breathable ? 'Air respirable' : 'Air non respirable, garde ton casque');
  $('air').className = v.breathable == null ? '' : v.breathable ? 'good' : 'bad';
  fill($('outside'), [{ name: 'Température', value: v.outside_temp == null ? NONE : `${num(v.outside_temp)} °C` }, { name: 'Pression', value: v.pressure == null ? NONE : `${num(v.pressure, 1)} atm` },
    { name: 'Radiation', value: v.radiation == null ? NONE : v.radiation < .005 ? 'Aucune' : `${num(v.radiation, 2)} R/s` }], makeFact, updateFact);
  // Les dessins réagissent : jaune, orange puis rouge selon la santé, la tête aussi quand l'air est mauvais.
  $('foot-art').setAttribute('class', `holo ${v.wound} ${v.breathable === false ? 'sealed' : ''}`);
  $('ship-art').setAttribute('class', `holo ${(s?.hull ?? 1) < .5 ? 'hurt' : ''}`);

  const c = v.contract;
  // En vaisseau, la droite est pleine : le contrat passe sous les raccourcis.
  $('contract').hidden = ship && !c;
  const side = ship ? $('left') : $('right');
  if ($('contract').parentNode !== side) side.append($('contract'));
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
  const urgent = !reply && first?.level === 'rouge';
  $('nova').className = `panel ${urgent ? 'urgent' : ''} ${playing && !playing.paused && !playing.ended ? 'talking' : ''}`;
  const awake = v.session === 'game';
  const pose = `nova/${reply?.mood ?? (urgent ? 'alerte' : link === 'connecting' ? 'reflechit' : link === 'refused' ? 'clin' : awake ? 'normal' : 'dodo')}.png`;
  if ($('pose').getAttribute('src') !== pose) $('pose').setAttribute('src', pose);
  $('says').classList.toggle('long', (reply?.message.length ?? 0) > 90);
  text($('heard'), reply?.heard ? `Tu as dit : « ${reply.heard} »` : '');
  const date = new Date();
  text($('hour'), date.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' }));
  // Les alertes sont en haut de l'image : ici, seulement ce que Nova dit.
  text($('says'), reply?.message ?? (first && v.session === 'game' ? { rouge: 'Attention, regarde en haut !', orange: 'Il y a quelque chose à régler.', jaune: 'Rien de grave.' }[first.level] : calm));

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
  $('mic-hint').textContent = listening ? 'Relâche quand tu as fini' : prefs.binds.length ? prefs.binds.map(b => b.name).join(', ') : 'Bouton à choisir dans « Réglages »';
  $('bind-text').textContent = prefs.binds.length ? 'N\'importe lequel fait parler. Ces boutons agissent aussi dans le jeu : prends-en que tu n\'utilises pas.' : 'Clavier, souris, manette ou HOTAS. Ils marchent aussi quand le jeu est au premier plan.';
  $('binds').replaceChildren(...prefs.binds.map(b => {
    const row = document.createElement('li'), drop = document.createElement('button');
    row.append(b.name, drop);
    drop.type = 'button'; drop.textContent = '✕'; drop.title = 'Retirer'; drop.setAttribute('aria-label', `Retirer ${b.name}`);
    drop.addEventListener('click', () => { prefs.binds = prefs.binds.filter(x => x !== b); applyBinds(); $('bind').focus(); });
    return row;
  }));
};
const sameBind = (a, b) => { const { name: _, ...x } = a, { name: __, ...y } = b; return JSON.stringify(x) === JSON.stringify(y); };
const applyBinds = () => { save(); invoke('bind', { bindings: prefs.binds }); micTexts(); };
const hold = down => { if (down !== holding) { holding = down; invoke('hold', { down }); } };
$('mic').addEventListener('pointerdown', e => { if (e.button === 0) { $('mic').setPointerCapture(e.pointerId); hold(true); } });
for (const end of ['pointerup', 'pointercancel', 'lostpointercapture', 'blur']) $('mic').addEventListener(end, () => hold(false));
$('mic').addEventListener('keydown', e => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) hold(true); } });
$('mic').addEventListener('keyup', e => { if (e.key === ' ' || e.key === 'Enter') hold(false); });
window.addEventListener('blur', () => hold(false));
let lastSound = 0; // Dernier instant où tu parlais, pour mesurer l'attente.
listen('ear', ({ payload: { step, level, problem } }) => {
  if (level > .02) lastSound = performance.now();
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
  if (found && !prefs.binds.some(b => sameBind(b, found))) { prefs.binds.push(found); applyBinds(); }
  setTimeout(() => { learning = false; }, 400); // Le relâchement ne doit rien déclencher ici.
  $('bind').textContent = 'Ajouter un bouton';
  micTexts();
});
applyBinds();
// Mémoire et journal : effacer demande un deuxième clic.
const KEEP = { memoire: ['Tout effacer', 'Mémoire effacée.'], journal: ['Effacer le journal', 'Journal effacé.'] };
const calmWipes = () => { for (const [what, [label]] of Object.entries(KEEP)) { $('wipe-' + what).textContent = label; $('wipe-' + what).dataset.sure = ''; } };
for (const [what, [, done]] of Object.entries(KEEP)) {
  $('open-' + what).addEventListener('click', () => invoke('open', { what }).then(() => { $('keep-text').textContent = ''; }, error => { $('keep-text').textContent = String(error); }));
  $('wipe-' + what).addEventListener('click', async () => {
    const button = $('wipe-' + what);
    if (!button.dataset.sure) { calmWipes(); button.dataset.sure = '1'; button.textContent = 'Sûr ? Clique encore'; return; }
    calmWipes();
    $('keep-text').textContent = await invoke('wipe', { what }).then(() => done, String);
  });
}
$('voice-open').addEventListener('click', () => { calmWipes(); $('keep-text').textContent = ''; found = null; drawUpdate(); $('engine').value = prefs.engine; $('alerts').checked = prefs.alerts; $('voice').showModal(); listVoices(); });
$('about-open').addEventListener('click', () => { $('voice').close(); $('about-error').textContent = ''; $('about').showModal(); });
// Mise à jour : un clic pour chercher, un deuxième pour installer.
let found = null;
const drawUpdate = message => {
  $('update-go').disabled = false;
  $('update-go').textContent = found ? 'Installer et redémarrer' : 'Chercher une mise à jour';
  $('update-text').textContent = message ?? 'Nova regarde sur GitHub à chaque démarrage. Rien ne s\'installe sans ton clic.';
};
$('update-go').addEventListener('click', async () => {
  $('update-go').disabled = true;
  try {
    if (found) { $('update-text').textContent = 'Téléchargement…'; await invoke('update_install'); return; }
    $('update-text').textContent = 'Je regarde sur GitHub…';
    found = await invoke('update_check');
    drawUpdate(found ? `Version ${found.version} disponible, ${num(found.size / 1e6)} Mo. Tes réglages et tes modèles sont gardés.` : 'Tu as déjà la dernière version.');
  } catch (error) { found = null; drawUpdate(String(error)); }
});
// Au démarrage, un bandeau prévient s'il existe une nouvelle version. Sans Internet, Nova n'en dit rien.
let fresh = null;
invoke('update_check').then(next => {
  if (!next) return;
  fresh = next;
  $('news-text').textContent = `Nova ${next.version} est disponible (${num(next.size / 1e6)} Mo). Tes réglages et tes modèles sont gardés.`;
  $('news').hidden = false;
}, () => {});
$('news-later').addEventListener('click', () => { $('news').hidden = true; });
$('news-go').addEventListener('click', async () => {
  $('news-go').disabled = true; $('news-later').disabled = true;
  $('news-text').textContent = 'Téléchargement…';
  try { await invoke('update_install'); }
  catch (error) { $('news-text').textContent = String(error); $('news-go').disabled = false; $('news-later').disabled = false; }
});
listen('update', ({ payload }) => {
  if (fresh) $('news-text').textContent = payload < 1 ? `Téléchargement : ${Math.round(payload * 100)} %` : 'Installation, Nova va redémarrer…'; $('update-text').textContent = payload < 1 ? `Téléchargement : ${Math.round(payload * 100)} %` : 'Installation, Nova va redémarrer…'; });
$('about-close').addEventListener('click', () => $('about').close());
for (const what of ['discord', 'licences']) $('about-' + what).addEventListener('click', () => invoke('open', { what }).catch(error => { $('about-error').textContent = String(error); }));
$('voice-close').addEventListener('click', () => $('voice').close());
$('engine').addEventListener('change', () => {
  if ($('engine').value === 'elevenlabs' && !prefs.online) { $('online').showModal(); return; }
  prefs.engine = $('engine').value; prefs.chosen = true; save(); listVoices();
});
// ElevenLabs : rien ne part avant « J'accepte ». Refuser garde la voix d'avant.
$('online-yes').addEventListener('click', () => { prefs.online = true; prefs.engine = 'elevenlabs'; prefs.chosen = true; save(); $('online').close(); listVoices(); });
$('online-no').addEventListener('click', () => $('online').close());
$('online').addEventListener('close', () => { $('engine').value = prefs.engine; });
$('voice-list').addEventListener('change', () => { prefs.voice[prefs.engine] = $('voice-list').value; save(); });
$('alerts').addEventListener('change', () => { prefs.alerts = $('alerts').checked; save(); });
$('voice-test').addEventListener('click', () => { $('voice-error').textContent = ''; speak('Bonjour, tout est prêt.'); });
$('key-save').addEventListener('click', async () => {
  try { await invoke('save_eleven_key', { key: $('key').value }); $('key').value = ''; await listVoices(); }
  catch (error) { $('voice-error').textContent = String(error); }
});
document.querySelectorAll('.wave').forEach(w => w.replaceChildren(...Array.from({ length: 14 }, (_, i) => { const bar = document.createElement('i'); bar.style.setProperty('--k', (.45 + (i * 7 % 10) / 18).toFixed(2)); return bar; })));
invoke('phrases').then(list => { $('phrases').textContent = list.join(' · '); });
listen('spoken', ({ payload }) => {
  if (lastSound) { $('delay').hidden = false; $('delay').textContent = `Dernière réponse : ${num((performance.now() - lastSound) / 1000, 1)} s après la fin de ta phrase.`; }
  say(payload.reply, payload.mood, payload.heard); speak(payload.reply);
});
listen('snapshot', event => render(event.payload));
// Premier lancement : les modèles se téléchargent une seule fois.
// La connexion au jeu attend que cette fenêtre soit fermée.
const giga = bytes => (bytes / 1e9).toLocaleString('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 }) + ' Go';
let speed = null;
let wantChat = false, chatOn = false;
function offer(bytes, chat) {
  wantChat = chat;
  $('models-title').textContent = chat ? 'Discuter avec Nova' : 'Bienvenue à bord';
  $('models-why').textContent = chat
    ? 'La discussion a besoin d\'une IA et d\'une écoute plus fine, à télécharger une seule fois. Les ordres marchent sans elles.'
    : 'Nova doit télécharger sa voix, une seule fois. Ensuite, tout se passe sur ton PC, sans Internet.';
  $('models-text').textContent = `Taille : ${giga(bytes)}.`;
  $('models-error').textContent = ''; $('models-bar').hidden = true;
  $('models-go').textContent = 'Télécharger'; $('models-go').hidden = false; $('models-later').textContent = 'Plus tard';
  $('models').showModal();
}
if (askOnline) $('online').showModal();
invoke('models_missing', { chat: false }).then(bytes => {
  welcoming = bytes > 0;
  if (!bytes) { if (waiting) askPhrase(); return; }
  offer(bytes, false);
});
// La discussion prend plusieurs Go : elle est éteinte à chaque lancement.
function drawChat(label) { $('chat').setAttribute('aria-pressed', chatOn); $('chat-text').textContent = label ?? 'Discussion'; }
async function setChat(on) {
  if (on) {
    const bytes = await invoke('models_missing', { chat: true });
    if (bytes) { offer(bytes, true); return; }
  }
  $('chat').disabled = true; drawChat(on ? 'Je charge…' : 'J\'éteins…');
  try { await invoke('discuss', { on }); chatOn = on; say(on ? 'On peut discuter !' : 'Discussion éteinte, la mémoire est rendue au jeu.', on ? 'contente' : 'normal'); }
  catch (error) { chatOn = false; say(String(error), 'clin'); }
  $('chat').disabled = false; drawChat();
}
$('chat').addEventListener('click', () => setChat(!chatOn));
$('models').addEventListener('close', () => { welcoming = false; if (waiting) askPhrase(); });
$('models-later').addEventListener('click', () => $('models').close());
$('models-go').addEventListener('click', () => {
  $('models-error').textContent = ''; $('models-go').hidden = true; $('models-bar').hidden = false; speed = null;
  $('models-later').textContent = 'Continuer en arrière-plan';
  $('models-text').textContent = 'Connexion…';
  invoke('models_download', { chat: wantChat });
});
listen('setup', ({ payload: { done, total, finished, problem } }) => {
  if (problem) { $('models-error').textContent = problem; $('models-go').textContent = 'Reprendre'; $('models-go').hidden = false; $('models-later').textContent = 'Plus tard'; if (!$('models').open) $('models').showModal(); return; }
  if (finished) { $('models').close(); if (wantChat) setChat(true); else { say('Tout est prêt. Donne-moi un ordre !', 'contente'); preferLocal(); } return; }
  speed ??= { at: Date.now(), done };
  const rate = (done - speed.done) / (Date.now() - speed.at), left = rate > 0 && Date.now() - speed.at > 4000 ? Math.ceil((total - done) / rate / 60000) : 0;
  $('models-bar').value = done / total;
  $('models-text').textContent = `${giga(done)} sur ${giga(total)}` + (left ? `, encore ${left} min environ` : '');
});
preferLocal();
}
