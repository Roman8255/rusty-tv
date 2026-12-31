// ---------- Človeče, Hady a rebríky, Farby, Lode ----------

// A bot or a disconnected player is played for, so a game never stalls.
const absent = p => p.bot || !p.online;

game({ id: "ludo", name: "Človeče", icon: "🎲", min: 2, max: 6, bots: true, start(x) {
  const P = x.players, arms = Math.max(4, P.length), L = arms * 10;
  const pieces = P.map(() => [-1, -1, -1, -1]);   // -1 home, 0..L-1 track, L..L+3 goal
  let turn = 0, die = 0, tries = 0, info = "";
  const at = (i, s) => (i * 10 + s) % L;
  const moves = () => pieces[turn].map((s, k) => {
    const to = s < 0 ? (die === 6 ? 0 : null) : s + die;
    return to === null || to > L + 3 || pieces[turn].includes(to) ? null : { k, to };
  }).filter(Boolean);

  function show() {
    P.forEach((p, i) => {
      if (i !== turn) return x.ui(p, [{ k: "text", s: "Na ťahu je " + P[turn].name }, { k: "text", s: info }]);
      if (!die) return x.ui(p, [{ k: "big", s: "Si na ťahu" }, { k: "text", s: info }, { k: "tap", v: "roll", label: "🎲 Hoď", color: p.color }]);
      x.ui(p, [{ k: "big", s: "Padlo " + die }, { k: "buttons", items: moves().map(m => ({ v: m.k, color: p.color,
        label: "Figúrka " + (m.k + 1) + (pieces[i][m.k] < 0 ? " – von" : m.to >= L ? " – do domčeka" : " – o " + die) })) }]);
    });
    if (absent(P[turn])) x.after(700, () => die ? move(moves().sort((a, b) => b.to - a.to)[0].k) : roll());
  }
  function next() { die = 0; turn = (turn + 1) % P.length; tries = 0; show(); }
  function roll() {
    die = 1 + rnd(6);
    info = P[turn].name + " hodil " + die;
    if (moves().length) return show();
    const stuck = pieces[turn].every((s, _, all) => s < 0 || (s >= L && !all.some(o => o > s && o < L + 4 && o - s === 1)));
    tries++;
    if (die === 6 || (stuck && tries < 3)) { die = 0; return x.after(500, show); }
    die = 0;
    x.after(900, next);
    x.all([{ k: "text", s: info + " – nemá ťah" }]);
  }
  function move(k) {
    const m = moves().find(o => o.k === k);
    if (!m) return;
    pieces[turn][k] = m.to;
    if (m.to < L) P.forEach((_, i) => {
      if (i !== turn) pieces[i] = pieces[i].map(s => s >= 0 && s < L && at(i, s) === at(turn, m.to) ? -1 : s);
    });
    if (pieces[turn].every(s => s >= L)) return x.end(P[turn].name + " vyhráva!");
    const again = die === 6;
    die = 0;
    if (again) { tries = 0; return show(); }
    next();
  }
  show();

  const spot = (k, r) => { const a = k / L * Math.PI * 2 - Math.PI / 2; return [480 + Math.cos(a) * r, 360 + Math.sin(a) * r]; };
  return {
    input(p, d) {
      if (P[turn] !== p) return;
      if (d.a === "roll" && !die) roll();
      else if (die && typeof d.a === "number") move(d.a);
    },
    left(p) { if (P[turn] === p) show(); },
    draw(c) {
      for (let k = 0; k < L; k++) disc(c, ...spot(k, 280), 15, k % 10 === 0 && k / 10 < P.length ? P[k / 10].color : "#3a3a3c");
      P.forEach((p, i) => {
        const home = spot(i * 10 + 2, 330);
        for (let g = 0; g < 4; g++) disc(c, ...spot(i * 10 - .0001, 244 - g * 34), 13, "#1c1c1e", p.color);
        pieces[i].forEach((s, k) => {
          const xy = s < 0 ? [home[0] + (k % 2) * 30 - 15, home[1] + (k >> 1) * 30 - 15] : s >= L ? spot(i * 10, 244 - (s - L) * 34) : spot(at(i, s), 280);
          disc(c, ...xy, 12, p.color, "#fff"); label(c, String(k + 1), ...xy, 14, "#000");
        });
      });
      label(c, die ? String(die) : "", 480, 360, 90);
      names(c, P, 930, 180, i => pieces[P.indexOf(i)].filter(s => s >= L).length + "/4", P[turn]);
      label(c, info, 930, 620, 26, "#8e8e93", "left");
    },
  };
} });

game({ id: "ladders", name: "Hady a rebríky", icon: "🪜", min: 2, max: 8, bots: true, start(x) {
  const P = x.players, jumps = { 3: 22, 8: 30, 28: 56, 41: 62, 58: 77, 71: 92, 25: 5, 47: 19, 66: 45, 87: 36, 95: 74, 99: 63 };
  const where = P.map(() => 1);
  let turn = 0, info = "";
  function show() {
    P.forEach((p, i) => x.ui(p, i === turn
      ? [{ k: "big", s: "Si na ťahu" }, { k: "text", s: info }, { k: "tap", v: "roll", label: "🎲 Hoď", color: p.color }]
      : [{ k: "text", s: "Na ťahu je " + P[turn].name }, { k: "text", s: info }]));
    if (absent(P[turn])) x.after(700, roll);
  }
  function roll() {
    const die = 1 + rnd(6);
    let to = where[turn] + die;
    if (to > 100) to = where[turn];
    info = P[turn].name + " hodil " + die + (jumps[to] ? (jumps[to] > to ? " – rebrík!" : " – had!") : "");
    where[turn] = jumps[to] || to;
    if (where[turn] === 100) return x.end(P[turn].name + " vyhráva!");
    if (die !== 6) turn = (turn + 1) % P.length;
    show();
  }
  show();
  const xy = n => { const row = Math.floor((n - 1) / 10), col = (n - 1) % 10; return [112 + (row % 2 ? 9 - col : col) * 68, 666 - row * 68]; };
  return {
    input(p, d) { if (P[turn] === p && d.a === "roll") roll(); },
    left(p) { if (P[turn] === p) show(); },
    draw(c) {
      for (let n = 1; n <= 100; n++) {
        const [a, b] = xy(n);
        box(c, a - 32, b - 32, 64, 64, n % 2 ? "#242428" : "#2e2e33", 6);
        label(c, String(n), a - 14, b - 18, 14, "#8e8e93");
      }
      for (const [from, to] of Object.entries(jumps)) {
        c.lineWidth = 9; c.lineCap = "round"; c.strokeStyle = to > +from ? "rgba(255,214,10,.55)" : "rgba(255,69,58,.55)";
        c.beginPath(); c.moveTo(...xy(+from)); c.lineTo(...xy(to)); c.stroke();
      }
      P.forEach((p, i) => { const [a, b] = xy(where[i]); disc(c, a - 16 + (i % 4) * 11, b + (i > 3 ? 14 : 0), 11, p.color, "#fff"); });
      names(c, P, 860, 160, p => where[P.indexOf(p)], P[turn]);
      label(c, info, 860, 620, 26, "#8e8e93", "left");
    },
  };
} });

game({ id: "cards", name: "Farby", icon: "🃏", min: 2, max: 8, bots: true, start(x) {
  const P = x.players, hex = ["#d70015", "#0a66c2", "#248a3d", "#b08800"], word = ["červená", "modrá", "zelená", "žltá"];
  const fresh = () => {
    const d = [];
    for (let col = 0; col < 4; col++) for (const v of [0,1,2,3,4,5,6,7,8,9,1,2,3,4,5,6,7,8,9,"⊘","⊘","+2","+2"]) d.push({ col, v });
    for (let i = 0; i < 4; i++) d.push({ col: -1, v: "★" });
    return shuffle(d);
  };
  let deck = fresh();
  const take = () => { if (!deck.length) deck = fresh(); return deck.pop(); };
  const hands = P.map(() => Array.from({ length: 7 }, take));
  let top = take(); while (top.col < 0) top = take();
  let color = top.col, turn = 0, drew = false, picking = null, info = "";
  const fits = card => card.col < 0 || card.col === color || card.v === top.v;
  const text = card => card.col < 0 ? "★ zmena farby" : card.v + " " + word[card.col];
  function show() {
    P.forEach((p, i) => {
      const mine = i === turn;
      const items = hands[i].map((card, k) => ({ v: k, label: text(card), color: card.col < 0 ? "#5e5ce6" : hex[card.col], off: !mine || !fits(card) }));
      if (mine && picking !== null) return x.ui(p, [{ k: "big", s: "Vyber farbu" }, { k: "buttons", cols: 2, items: word.map((w, k) => ({ v: "c" + k, label: w, color: hex[k] })) }]);
      x.ui(p, [{ k: "text", s: mine ? "Si na ťahu – platí " + word[color] : "Na ťahu je " + P[turn].name },
        { k: "buttons", cols: 2, items },
        { k: "buttons", items: [{ v: "draw", label: drew && mine ? "Ďalej" : "Potiahnuť kartu", off: !mine }] }]);
    });
    if (absent(P[turn])) x.after(900, auto);
  }
  function auto() {
    if (picking !== null) return pick(hands[turn].length ? Math.max(0, hands[turn][0].col) : rnd(4));
    const k = hands[turn].findIndex(fits);
    if (k >= 0) play(k); else draw();
  }
  function next(steps) { turn = (turn + steps) % P.length; drew = false; show(); }
  function play(k) {
    const card = hands[turn][k];
    if (!card || !fits(card)) return;
    hands[turn].splice(k, 1);
    top = card;
    info = P[turn].name + ": " + text(card);
    if (!hands[turn].length) return x.end(P[turn].name + " vyhráva!");
    if (card.col < 0) { picking = card; return show(); }
    color = card.col;
    if (card.v === "+2") { const v = (turn + 1) % P.length; hands[v].push(take(), take()); return next(2); }
    next(card.v === "⊘" ? 2 : 1);
  }
  function pick(k) { if (!(k >= 0 && k < 4)) return; color = k; picking = null; info += " → " + word[k]; next(1); }
  function draw() {
    if (drew) return next(1);
    hands[turn].push(take());
    drew = true;
    info = P[turn].name + " potiahol kartu";
    if (hands[turn].some(fits)) show(); else next(1);
  }
  show();
  return {
    input(p, d) {
      if (P[turn] !== p) return;
      if (picking !== null) { if (typeof d.a === "string") pick(+d.a.slice(1)); }
      else if (d.a === "draw") draw();
      else if (typeof d.a === "number") play(d.a);
    },
    left(p) { if (P[turn] === p) show(); },
    draw(c) {
      box(c, 390, 170, 240, 340, top.col < 0 ? "#5e5ce6" : hex[top.col], 28);
      label(c, String(top.v), 510, 340, 110);
      label(c, "platí " + word[color], 510, 560, 36, hex[color]);
      label(c, info, 510, 630, 28, "#8e8e93");
      names(c, P, 900, 160, p => hands[P.indexOf(p)].length + " k.", P[turn]);
    },
  };
} });

game({ id: "ships", name: "Lode", icon: "🚢", min: 2, max: 2, bots: true, start(x) {
  const P = x.players, N = 8;
  const fleet = () => {
    const sea = Array(N * N).fill(0);
    for (const len of [4, 3, 3, 2, 2]) {
      for (;;) {
        const down = rnd(2), a = rnd(down ? N : N - len + 1), b = rnd(down ? N - len + 1 : N);
        const cells = Array.from({ length: len }, (_, i) => (b + (down ? i : 0)) * N + a + (down ? 0 : i));
        const free = cells.every(k => [-1, 0, 1].every(dy => [-1, 0, 1].every(dx => {
          const cx = k % N + dx, cy = Math.floor(k / N) + dy;
          return cx < 0 || cy < 0 || cx >= N || cy >= N || !sea[cy * N + cx];
        })));
        if (free) { cells.forEach(k => sea[k] = 1); break; }
      }
    }
    return sea;
  };
  // Random placement can run out of room, so a stuck attempt is started again.
  const seas = [fleet(), fleet()], shots = [new Set(), new Set()], ready = [false, false];
  let turn = 0, info = "Rozmiestnite lode";
  const left = i => seas[i].filter((v, k) => v && !shots[1 - i].has(k)).length;
  const own = i => seas[i].map((v, k) => ({ color: shots[1 - i].has(k) ? (v ? "#d70015" : "#0a3d62") : v ? "#8e8e93" : "#10324f", off: true }));
  const enemy = (i, mine) => Array.from({ length: N * N }, (_, k) => {
    const shot = shots[i].has(k);
    return { color: shot ? (seas[1 - i][k] ? "#d70015" : "#3a3a3c") : "#0a66c2", off: shot || !mine };
  });
  function show() {
    P.forEach((p, i) => {
      if (!ready.every(Boolean)) {
        if (absent(p)) ready[i] = true;
        x.ui(p, ready[i] ? [{ k: "text", s: "Čakáme na súpera" }, { k: "grid", n: N, cells: own(i) }]
          : [{ k: "text", s: "Tvoje lode" }, { k: "grid", n: N, cells: own(i) }, { k: "buttons", cols: 2, items: [{ v: "mix", label: "Premiešať" }, { v: "ok", label: "Hotovo", color: "#ff9500" }] }]);
      } else {
        x.ui(p, [{ k: "text", s: i === turn ? "Strieľaj na súpera" : "Strieľa " + P[turn].name }, { k: "grid", n: N, cells: enemy(i, i === turn) },
          { k: "text", s: "Tvoje more" }, { k: "grid", n: N, cells: own(i) }]);
      }
    });
    if (ready.every(Boolean) && absent(P[turn])) x.after(700, auto);
  }
  function auto() {
    const open = [...Array(N * N).keys()].filter(k => !shots[turn].has(k));
    const near = open.filter(k => [k - 1, k + 1, k - N, k + N].some(n => shots[turn].has(n) && seas[1 - turn][n]));
    const from = near.length ? near : open;
    fire(from[rnd(from.length)]);
  }
  function fire(k) {
    if (!(k >= 0 && k < N * N) || shots[turn].has(k)) return;
    shots[turn].add(k);
    const hit = seas[1 - turn][k];
    info = P[turn].name + (hit ? " zasiahol!" : " minul");
    if (!left(1 - turn)) return x.end(P[turn].name + " vyhráva!");
    if (!hit) turn = 1 - turn;
    show();
  }
  show();
  if (ready.every(Boolean)) show();
  return {
    input(p, d) {
      const i = P.indexOf(p);
      if (!ready.every(Boolean)) {
        if (ready[i]) return;
        if (d.a === "mix") seas[i] = fleet();
        if (d.a === "ok") { ready[i] = true; if (ready.every(Boolean)) info = "Paľba!"; }
        show();
      } else if (i === turn) fire(d.cell);
    },
    left() { show(); },
    draw(c) {
      P.forEach((p, i) => {
        const ox = 110 + i * 600;
        label(c, p.name + " – zostáva " + left(i), ox + 200, 90, 32, p.color);
        for (let k = 0; k < N * N; k++) {
          const shot = shots[1 - i].has(k);
          box(c, ox + (k % N) * 52, 140 + Math.floor(k / N) * 52, 48, 48, shot ? (seas[i][k] ? "#d70015" : "#48484a") : "#10324f", 6);
        }
      });
      label(c, info, 640, 620, 32, "#8e8e93");
    },
  };
} });

