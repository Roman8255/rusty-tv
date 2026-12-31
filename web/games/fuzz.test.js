// Plays every game many times with random taps: `node web/games/fuzz.test.js`.
"use strict";
const fs = require("fs"), vm = require("vm"), assert = require("assert");

let now = 0, timers = [], nextTimer = 1, sent = new Map(), socket;
const ctx = new Proxy({}, { get: (_, k) => k === "measureText" ? s => ({ width: s.length * 20 }) : () => {}, set: () => true });
const env = {
  console, Math, JSON,
  performance: { now: () => now },
  setTimeout: (fn, ms) => { const id = nextTimer++; timers.push({ id, fn, at: now + ms }); return id; },
  clearTimeout: id => { timers = timers.filter(t => t.id !== id); },
  setInterval: () => 0, clearInterval: () => {},
  requestAnimationFrame: () => 0,
  addEventListener: () => {},
  location: { hash: "#k", host: "x" },
  document: { getElementById: () => ({ getContext: () => ctx, addEventListener: () => {} }) },
  WebSocket: class { constructor() { this.readyState = 1; socket = this; }
    send(text) { const m = JSON.parse(text); if (m.t === "ui") sent.set(m.p, m.d); } },
};
vm.createContext(env);
const source = ["core", "board", "party", "action"].map(f => fs.readFileSync(__dirname + "/" + f + ".js", "utf8")).join("\n");
vm.runInContext(source + "\n;this.api={GAMES,start,quit,paint,get current(){return current}};", env);
const tell = m => socket.onmessage({ data: JSON.stringify(m) });
const pick = a => a[Math.floor(Math.random() * a.length)];

// Something a phone showing these widgets could send.
function act(widgets) {
  const options = [];
  for (const w of widgets) {
    if (w.k === "buttons") for (const i of w.items) if (!i.off && !["quit", "again"].includes(i.v)) options.push({ a: i.v });
    if (w.k === "tap") options.push({ a: w.v });
    if (w.k === "grid") w.cells.forEach((c, i) => { if (!c.off) options.push({ cell: i }); });
    if (w.k === "input") options.push({ text: pick(["pes", "kocky", "lož " + Math.floor(Math.random() * 99)]) });
    if (w.k === "dpad") options.push({ dir: pick(["l", "r", "u", "d"]), down: Math.random() < .7 }, { act: 1 });
    if (w.k === "turn") options.push({ turn: pick([-1, 1]) });
    if (w.k === "slider") options.push({ pos: Math.random() });
    if (w.k === "draw") options.push({ lines: [[1, 1, 2, 2]] });
  }
  return options.length ? pick(options) : pick([{ a: 0 }, { cell: -1 }, { text: 5 }]);
}

tell({ t: "room", code: "1", url: "http://x/play#1", qr: ["1"], players: [] });
const { GAMES } = env.api;
assert.strictEqual(GAMES.length, 12);
let joined = 0;
const join = () => tell({ t: "join", p: ++joined, name: "P" + joined });

GAMES.forEach((def, index) => {
  const counts = [...new Set([def.bots ? 1 : def.min, def.min, def.max])];
  for (const count of counts) for (let round = 0; round < 4; round++) {
    for (let p = 1; p <= joined; p++) tell({ t: "gone", p });
    const first = joined + 1;
    for (let i = 0; i < count; i++) join();
    sent = new Map();
    env.api.start(index);
    assert(env.api.current, def.id + " did not start with " + count);
    let steps = 0, left = false;
    while (!env.api.current.over) {
      assert(++steps < 400000, def.id + " with " + count + " never ends");
      now += 40;
      for (const t of timers.filter(t => t.at <= now)) { timers = timers.filter(o => o !== t); t.fn(); }
      const run = env.api.current.run;
      if (run.tick && !env.api.current.over) run.tick(.04);
      if (Math.random() < .5) { const p = first + Math.floor(Math.random() * count); if (sent.has(p)) tell({ t: "in", p, d: act(sent.get(p)) }); }
      // One player walks away in the middle of some games.
      if (!left && round === 3 && steps === 300 && count > 2) { left = true; tell({ t: "leave", p: first + count - 1 }); }
      if (steps % 50 === 0) env.api.paint();
    }
    env.api.paint();
    env.api.quit();
    timers = [];
  }
  console.log("ok", def.id, counts.join("/"));
});
