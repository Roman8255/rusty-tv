"use strict";
// ---------- shared by all games ----------
const COLORS = ["#ff453a","#0a84ff","#30d158","#ffd60a","#bf5af2","#ff9500","#64d2ff","#ff375f","#ac8e68","#5e5ce6","#66d4cf","#98989d"];
const GAMES = [];
const game = def => GAMES.push(def);
const rnd = n => Math.floor(Math.random() * n);
const shuffle = a => { for (let i = a.length - 1; i > 0; i--) { const j = rnd(i + 1); [a[i], a[j]] = [a[j], a[i]]; } return a; };

// Drawing helpers; `c` is the 1280x720 context.
function box(c, x, y, w, h, color, r = 14) { c.fillStyle = color; c.beginPath(); c.roundRect(x, y, w, h, r); c.fill(); }
function disc(c, x, y, r, color, edge) {
  c.beginPath(); c.arc(x, y, r, 0, 7); c.fillStyle = color; c.fill();
  if (edge) { c.lineWidth = 3; c.strokeStyle = edge; c.stroke(); }
}
function label(c, s, x, y, size = 28, color = "#f5f5f7", align = "center") {
  c.fillStyle = color; c.font = "600 " + size + "px sans-serif"; c.textAlign = align; c.textBaseline = "middle";
  c.fillText(s, x, y);
}
function wrap(c, s, x, y, width, size = 40, color = "#f5f5f7") {
  c.font = "600 " + size + "px sans-serif";
  let line = "";
  for (const word of s.split(" ")) {
    if (line && c.measureText(line + " " + word).width > width) { label(c, line, x, y, size, color); y += size * 1.3; line = word; }
    else line = line ? line + " " + word : word;
  }
  label(c, line, x, y, size, color);
  return y + size * 1.3;
}
function names(c, players, x, y, extra, mark) {
  players.forEach((p, i) => {
    const top = y + i * 46;
    if (mark === p) box(c, x - 26, top - 22, 300, 44, "#2c2c2e");
    disc(c, x, top, 11, p.color);
    label(c, p.name + (p.online || p.bot ? "" : " (odpojený)"), x + 22, top, 24, "#f5f5f7", "left");
    if (extra) label(c, String(extra(p)), x + 262, top, 24, "#8e8e93", "right");
  });
}

// ---------- the room ----------
const people = new Map();   // number -> player
let bots = 0, room = null, current = null, chosen = 0, socket = null;
const canvas = document.getElementById("board"), c = canvas.getContext("2d");

function person(p, name, online) {
  const old = people.get(p);
  if (old) { old.name = name; old.online = online; return old; }
  const made = { p, name, online, bot: false, color: COLORS[(p - 1) % COLORS.length] };
  people.set(p, made);
  return made;
}
const seated = () => [...people.values()].filter(p => p.online || p.bot);
const leader = () => seated().filter(p => !p.bot).sort((a, b) => a.p - b.p)[0];

function ui(p, widgets) {
  if (p.bot) return;
  const last = p === leader() && current ? [{ k: "buttons", items: [{ v: "quit", label: "Ukončiť hru", color: "#3a3a3c" }] }] : [];
  p.ui = widgets;
  if (socket && socket.readyState === 1) socket.send(JSON.stringify({ t: "ui", p: p.p, d: widgets.concat(last) }));
}

function lobbyUi() {
  const lead = leader();
  for (const p of people.values()) {
    if (p !== lead) { ui(p, [{ k: "big", s: "Si v hre" }, { k: "text", s: "Hru vyberá " + (lead ? lead.name : "prvý hráč") + "." }]); continue; }
    ui(p, [{ k: "text", s: "Vyber hru. Počet hráčov: " + seated().length },
      { k: "buttons", cols: 2, items: GAMES.map((g, i) => ({ v: "g" + i, label: g.name, off: !canStart(g) })) },
      { k: "buttons", cols: 2, items: [{ v: "bot", label: "+ počítač", off: seated().length >= 6 }, { v: "nobot", label: "bez počítača", off: !bots }] }]);
  }
}

function addBot() {
  if (seated().length >= 6) return;
  bots++;
  const p = person(100 + bots, "Počítač " + bots, false);
  p.bot = true;
  p.color = COLORS[(11 - bots + 12) % 12];
}
function dropBots() { for (const [k, p] of people) if (p.bot) people.delete(k); bots = 0; }

// Games with bots fill the missing seats themselves.
const canStart = g => seated().length >= (g.bots ? 1 : g.min) && seated().length > 0;

function start(index) {
  const def = GAMES[index];
  if (!canStart(def)) return;
  while (def.bots && seated().length < def.min) addBot();
  const players = seated().sort((a, b) => a.p - b.p).slice(0, def.max);
  const timers = new Set();
  const x = {
    players,
    ui,
    all: widgets => players.forEach(p => ui(p, widgets)),
    after(ms, fn) { const t = setTimeout(() => { timers.delete(t); if (current && current.x === x) { fn(); redraw(); } }, ms); timers.add(t); return t; },
    cancel(t) { clearTimeout(t); timers.delete(t); },
    end(title, lines = []) {
      timers.forEach(clearTimeout);
      current.over = { title, lines };
      for (const p of seated()) {
        ui(p, [{ k: "big", s: title }].concat(p === leader()
          ? [{ k: "buttons", items: [{ v: "again", label: "Hrať znova", color: "#ff9500" }] }] : []));
      }
      redraw();
    },
  };
  current = { def, index, x, timers, over: null, run: null };
  // Spectators: more people than the game has room for.
  for (const p of seated()) if (!players.includes(p)) ui(p, [{ k: "big", s: "Pozeráš sa" }, { k: "text", s: "Hrať budeš v ďalšom kole." }]);
  current.run = def.start(x);
  redraw();
}

function quit() {
  if (!current) return;
  current.timers.forEach(clearTimeout);
  current = null;
  lobbyUi();
  redraw();
}

function input(p, d) {
  if (!d || typeof d !== "object") return;
  if (p === leader()) {
    if (d.a === "quit") return quit();
    if (d.a === "again" && current && current.over) { const i = current.index; quit(); return start(i); }
    if (!current && typeof d.a === "string") {
      if (d.a === "bot") addBot();
      else if (d.a === "nobot") dropBots();
      else if (d.a[0] === "g" && GAMES[d.a.slice(1)]) return start(+d.a.slice(1));
      lobbyUi(); redraw();
      return;
    }
  }
  if (current && !current.over && current.x.players.includes(p)) { current.run.input(p, d); redraw(); }
}

// ---------- drawing ----------
let queued = false;
function redraw() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => { queued = false; paint(); });
}
function paint() {
  c.clearRect(0, 0, 1280, 720);
  if (!current) return lobby();
  if (current.run) current.run.draw(c);
  if (current.over) {
    box(c, 290, 180, 700, 360, "rgba(10,10,12,.93)", 28);
    label(c, current.over.title, 640, 250, 52, "#ff9500");
    current.over.lines.slice(0, 6).forEach((s, i) => label(c, s, 640, 320 + i * 34, 26));
    label(c, "Späť: tlačidlo Back • znova: vodca v telefóne", 640, 515, 20, "#8e8e93");
  }
}
const cell = i => ({ x: 420 + (i % 3) * 275, y: 140 + Math.floor(i / 3) * 135 });
function lobby() {
  label(c, "Rusty TV hry", 60, 64, 48, "#ff9500", "left");
  if (!room) return label(c, "Pripájam…", 640, 360, 36);
  const n = room.qr.length, size = 270 / (n + 4);
  box(c, 60, 110, 270, 270, "#fff");
  c.fillStyle = "#000";
  room.qr.forEach((row, y) => [...row].forEach((v, x) => { if (v === "1") c.fillRect(60 + (x + 2) * size, 110 + (y + 2) * size, size + .4, size + .4); }));
  label(c, room.url.split("#")[0].replace("http://", ""), 195, 405, 22);
  label(c, "kód " + room.code, 195, 440, 34, "#ff9500");
  const list = seated();
  if (!list.length) label(c, "Naskenujte QR", 195, 500, 26, "#8e8e93");
  names(c, list.slice(0, 5), 82, 490);
  if (list.length > 5) names(c, list.slice(5, 10), 1010, 40 + 0);
  GAMES.forEach((g, i) => {
    const { x, y } = cell(i);
    box(c, x, y, 260, 120, i === chosen ? "#3a2a12" : "#1c1c1e", 18);
    if (i === chosen) { c.lineWidth = 4; c.strokeStyle = "#ff9500"; c.beginPath(); c.roundRect(x, y, 260, 120, 18); c.stroke(); }
    label(c, g.icon, x + 42, y + 60, 44);
    label(c, g.name, x + 80, y + 45, 24, canStart(g) ? "#f5f5f7" : "#636366", "left");
    label(c, (g.min === g.max ? g.min : g.min + "–" + g.max) + " hráči", x + 80, y + 80, 18, "#8e8e93", "left");
  });
}

// A game chosen on the home screen of the TV.
function choose(id) {
  const i = GAMES.findIndex(g => g.id === id);
  if (i < 0 || (current && current.index === i && !current.over)) return;
  quit();
  chosen = i;
  if (seated().length >= GAMES[i].min) start(i);
  redraw();
}

// The TV remote: arrows choose, Enter starts, Back (Escape) leaves a game.
addEventListener("keydown", e => {
  if (current) { if (e.key === "Escape") quit(); else if (current.over && e.key === "Enter") { const i = current.index; quit(); start(i); } return; }
  const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -3, ArrowDown: 3 }[e.key];
  if (step) chosen = (chosen + step + GAMES.length) % GAMES.length;
  if (e.key === "Enter") start(chosen);
  if (e.key === "b" || e.key === "+") { addBot(); lobbyUi(); }
  redraw();
});
canvas.addEventListener("click", e => {
  if (current) return;
  const r = canvas.getBoundingClientRect(), k = Math.min(r.width / 1280, r.height / 720);
  const x = (e.clientX - r.left - (r.width - 1280 * k) / 2) / k, y = (e.clientY - r.top - (r.height - 720 * k) / 2) / k;
  GAMES.forEach((g, i) => { const b = cell(i); if (x > b.x && x < b.x + 260 && y > b.y && y < b.y + 120) { chosen = i; start(i); } });
  redraw();
});

// Real-time games advance in small fixed steps.
let before = 0;
function frame(now) {
  const dt = Math.min(.05, (now - before) / 1000 || 0);
  before = now;
  if (current && !current.over && current.run && current.run.tick) { current.run.tick(dt); paint(); }
  requestAnimationFrame(frame);
}

function connect() {
  const key = location.hash.slice(1);
  socket = new WebSocket("ws://" + location.host + "/game");
  let ping;
  socket.onopen = () => { socket.send(JSON.stringify({ t: "board", key })); ping = setInterval(() => socket.send('{"t":"ping"}'), 5000); };
  socket.onclose = () => { clearInterval(ping); setTimeout(connect, 2000); };
  socket.onmessage = e => {
    const m = JSON.parse(e.data);
    if (m.t === "room") {
      room = m;
      for (const p of m.players) person(p.p, p.name, p.online);
      if (!current) lobbyUi();
      if (m.pick) choose(m.pick);
    }
    if (m.t === "pick") choose(m.game);
    if (m.t === "join") {
      const p = person(m.p, m.name, true);
      if (!current) lobbyUi();
      else if (p.ui) ui(p, p.ui);
      else ui(p, [{ k: "big", s: "Hra už beží" }, { k: "text", s: "Pridáš sa v ďalšom kole." }]);
    }
    if (m.t === "leave" || m.t === "gone") {
      const p = people.get(m.p);
      if (p) {
        p.online = false;
        if (m.t === "gone") people.delete(m.p);
        if (!current) lobbyUi();
        else if (current.run.left && current.x.players.includes(p)) current.run.left(p);
      }
    }
    if (m.t === "in" && people.has(m.p)) input(people.get(m.p), m.d);
    redraw();
  };
}
connect();
requestAnimationFrame(frame);
redraw();
