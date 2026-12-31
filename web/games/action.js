// ---------- Hadíky, Pong, Bomby, Reflex ----------

game({ id: "snakes", name: "Hadíky", icon: "🐍", min: 2, max: 8, bots: true, start(x) {
  const P = x.players, W = 48, H = 26, DIRS = [[1, 0], [0, 1], [-1, 0], [0, -1]];
  const wins = P.map(() => 0);
  let snakes, food, wait, clock = 0, round = 0;
  const taken = (a, b) => a < 0 || b < 0 || a >= W || b >= H || snakes.some(s => s.alive && s.body.some(q => q[0] === a && q[1] === b));
  const free = () => { let q; do q = [rnd(W), rnd(H)]; while (snakes.some(s => s.body.some(o => o[0] === q[0] && o[1] === q[1]))); return q; };
  function setup() {
    round++;
    snakes = P.map((p, i) => {
      const left = i % 2 === 0, y = 3 + Math.floor(i / 2) * 6, a = left ? 6 : W - 7;
      return { alive: true, dir: left ? 0 : 2, turn: 0, grow: 2, body: [[a, y], [a + (left ? -1 : 1), y]] };
    });
    food = [free(), free(), free()];
    wait = 2;
  }
  function step() {
    snakes.forEach((s, i) => {
      if (!s.alive) return;
      const head = s.body[0], ahead = d => [head[0] + DIRS[d][0], head[1] + DIRS[d][1]];
      if (absent(P[i])) {
        const ok = [0, 1, 3].map(t => (s.dir + t) % 4).filter(d => !taken(...ahead(d)));
        if (ok.length && (!ok.includes(s.dir) || rnd(8) === 0)) s.dir = ok[rnd(ok.length)];
      } else if (s.turn) s.dir = (s.dir + s.turn + 4) % 4;
      s.turn = 0;
      const next = ahead(s.dir);
      if (taken(...next)) { s.alive = false; return; }
      s.body.unshift(next);
      const f = food.findIndex(q => q[0] === next[0] && q[1] === next[1]);
      if (f >= 0) { s.grow += 3; food[f] = free(); }
      if (s.grow > 0) s.grow--; else s.body.pop();
    });
    const alive = snakes.filter(s => s.alive);
    if (alive.length > 1) return;
    if (alive.length) wins[snakes.indexOf(alive[0])]++;
    const best = Math.max(...wins);
    if (best >= 3 || round >= 9) return x.end(winner(P, wins), scoreLines(P, wins));
    setup();
  }
  setup();
  P.forEach(p => x.ui(p, [{ k: "text", s: "Zatáčaj doľava a doprava" }, { k: "turn" }]));
  return {
    input(p, d) { if (d.turn === 1 || d.turn === -1) snakes[P.indexOf(p)].turn = d.turn; },
    tick(dt) {
      if (wait > 0) { wait -= dt; return; }
      clock += dt;
      while (clock > .13) { clock -= .13; step(); }
    },
    draw(c) {
      box(c, 16, 80, W * 26 + 0, H * 24, "#18181c", 8);
      for (const [a, b] of food) disc(c, 29 + a * 26, 92 + b * 24, 9, "#fff");
      snakes.forEach((s, i) => s.body.forEach(([a, b], k) => box(c, 17 + a * 26, 81 + b * 24, 24, 22, s.alive ? P[i].color : "#48484a", k ? 5 : 11)));
      P.forEach((p, i) => label(c, p.name + " " + wins[i], 40 + i * 155, 42, 24, p.color, "left"));
      if (wait > 0) label(c, "Kolo " + round, 640, 390, 64);
    },
  };
} });

game({ id: "pong", name: "Pong pre 4", icon: "🏓", min: 2, max: 4, bots: true, start(x) {
  const P = x.players, lives = P.map(() => 5), at = [.5, .5, .5, .5], size = 600, ox = 340, oy = 60, half = 65;
  // Sides: left, right, top, bottom.
  let bx, by, vx, vy, wait;
  const alive = side => side < P.length && lives[side] > 0;
  function serve() {
    bx = by = size / 2; wait = 1;
    const a = Math.random() * Math.PI * 2;
    vx = Math.cos(a) * 260; vy = Math.sin(a) * 260;
    if (Math.abs(vx) < 90) vx = 90 * Math.sign(vx || 1);
    if (Math.abs(vy) < 90) vy = 90 * Math.sign(vy || 1);
  }
  function wall(side, along) {
    if (!alive(side)) return true;
    if (Math.abs(along - at[side] * size) <= half + 8) {
      const faster = Math.min(1.06, 700 / Math.hypot(vx, vy));
      vx *= faster; vy *= faster;
      return true;
    }
    if (--lives[side] <= 0) P.forEach((p, i) => { if (i === side) x.ui(p, [{ k: "big", s: "Vypadol si" }]); });
    const left = P.filter((_, i) => lives[i] > 0);
    if (left.length <= 1) x.end((left[0] || P[0]).name + " vyhráva!");
    else serve();
    return false;
  }
  serve();
  P.forEach(p => x.ui(p, [{ k: "text", s: "Posúvaj pálku" }, { k: "slider" }]));
  return {
    input(p, d) { if (d.pos >= 0 && d.pos <= 1) at[P.indexOf(p)] = d.pos; },
    tick(dt) {
      P.forEach((p, i) => {
        if (!absent(p)) return;
        const aim = (i < 2 ? by : bx) / size;
        at[i] += Math.max(-dt * .55, Math.min(dt * .55, aim - at[i]));
      });
      if (wait > 0) { wait -= dt; return; }
      bx += vx * dt; by += vy * dt;
      if (bx < 14 && vx < 0 && wall(0, by)) vx = Math.abs(vx);
      if (bx > size - 14 && vx > 0 && wall(1, by)) vx = -Math.abs(vx);
      if (by < 14 && vy < 0 && wall(2, bx)) vy = Math.abs(vy);
      if (by > size - 14 && vy > 0 && wall(3, bx)) vy = -Math.abs(vy);
    },
    draw(c) {
      box(c, ox, oy, size, size, "#18181c", 6);
      for (let side = 0; side < 4; side++) {
        const open = alive(side), color = open ? P[side].color : "#48484a", mid = at[side] * size;
        const edge = side % 2 ? size - 12 : 0;
        if (side < 2) box(c, ox + edge, oy + (open ? mid - half : 0), 12, open ? half * 2 : size, color, 6);
        else box(c, ox + (open ? mid - half : 0), oy + edge, open ? half * 2 : size, 12, color, 6);
      }
      disc(c, ox + bx, oy + by, 12, "#fff");
      names(c, P, 990, 200, p => "♥ " + lives[P.indexOf(p)]);
    },
  };
} });

game({ id: "bombs", name: "Bomby", icon: "💣", min: 2, max: 4, start(x) {
  const P = x.players, W = 15, H = 11, S = 60, ox = 40, oy = 30, V = { l: [-1, 0], r: [1, 0], u: [0, -1], d: [0, 1] };
  const corners = [[1, 1], [W - 2, H - 2], [W - 2, 1], [1, H - 2]];
  const map = Array.from({ length: H }, (_, y) => Array.from({ length: W }, (_, a) =>
    a === 0 || y === 0 || a === W - 1 || y === H - 1 || (a % 2 === 0 && y % 2 === 0) ? 1 : Math.random() < .6 ? 2 : 0));
  for (const [a, b] of corners) for (const [dx, dy] of [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]]) if (map[b + dy][a + dx] === 2) map[b + dy][a + dx] = 0;
  const men = P.map((p, i) => ({ x: corners[i][0], y: corners[i][1], alive: true, dir: null, wait: 0 }));
  let bombs = [], fire = [], time = 0;
  const bombAt = (a, b) => bombs.some(o => o.x === a && o.y === b);
  function boom(bomb) {
    bombs = bombs.filter(o => o !== bomb);
    fire.push({ x: bomb.x, y: bomb.y, t: .5 });
    for (const [dx, dy] of Object.values(V)) for (let k = 1; k <= 2; k++) {
      const a = bomb.x + dx * k, b = bomb.y + dy * k;
      if (map[b][a] === 1) break;
      fire.push({ x: a, y: b, t: .5 });
      const other = bombs.find(o => o.x === a && o.y === b);
      if (other) other.t = Math.min(other.t, .05);
      if (map[b][a] === 2) { map[b][a] = 0; break; }
    }
  }
  P.forEach(p => x.ui(p, [{ k: "text", s: "Drž šípku, v strede je bomba" }, { k: "dpad", act: "💣" }]));
  return {
    input(p, d) {
      const i = P.indexOf(p), m = men[i];
      if (!m.alive) return;
      if (V[d.dir]) m.dir = d.down ? d.dir : (m.dir === d.dir ? null : m.dir);
      if (d.act && !bombAt(m.x, m.y) && !bombs.some(o => o.by === i)) bombs.push({ x: m.x, y: m.y, t: 2.5, by: i });
    },
    left(p) { men[P.indexOf(p)].alive = false; },
    tick(dt) {
      time += dt;
      for (const m of men) {
        m.wait -= dt;
        if (!m.alive || !m.dir || m.wait > 0) continue;
        const a = m.x + V[m.dir][0], b = m.y + V[m.dir][1];
        if (!map[b][a] && !bombAt(a, b)) { m.x = a; m.y = b; m.wait = .17; }
      }
      for (const b of bombs.slice()) if ((b.t -= dt) <= 0 && bombs.includes(b)) boom(b);
      fire = fire.filter(f => (f.t -= dt) > 0);
      men.forEach((m, i) => {
        if (m.alive && fire.some(f => f.x === m.x && f.y === m.y)) { m.alive = false; x.ui(P[i], [{ k: "big", s: "Vybuchol si 💥" }]); }
      });
      const left = P.filter((_, i) => men[i].alive);
      // Wait for the flames to die: the last two may go down together.
      if (left.length <= 1 && !fire.length) x.end(left.length ? left[0].name + " vyhráva!" : "Remíza");
      else if (time > 180) x.end("Čas vypršal – remíza");
    },
    draw(c) {
      map.forEach((row, y) => row.forEach((v, a) => box(c, ox + a * S, oy + y * S, S - 2, S - 2, ["#18181c", "#636366", "#8a5a2b"][v], 6)));
      for (const b of bombs) disc(c, ox + b.x * S + 29, oy + b.y * S + 29, 18 + (b.t * 4 % 1) * 5, "#000", "#ff9500");
      for (const f of fire) box(c, ox + f.x * S + 4, oy + f.y * S + 4, S - 10, S - 10, "#ff9f0a", 18);
      men.forEach((m, i) => { if (m.alive) { disc(c, ox + m.x * S + 29, oy + m.y * S + 29, 22, P[i].color, "#fff"); label(c, P[i].name[0], ox + m.x * S + 29, oy + m.y * S + 29, 24, "#000"); } });
      names(c, P, 970, 200, p => men[P.indexOf(p)].alive ? "" : "💥");
    },
  };
} });

game({ id: "reflex", name: "Reflex", icon: "⚡", min: 1, max: 12, start(x) {
  const P = x.players, score = P.map(() => 0);
  let n = 0, state, start, timer, order, early;
  const button = color => x.all([{ k: "tap", v: "go", label: "ŤUKNI", color }]);
  function round() {
    if (++n > 7) return x.end(winner(P, score), scoreLines(P, score));
    state = "wait"; order = []; early = new Set();
    button("#8e1010");
    timer = x.after(1500 + Math.random() * 4000, () => {
      state = "go"; start = performance.now();
      button("#1f8a3b");
      timer = x.after(3000, close);
    });
  }
  function close() {
    x.cancel(timer);
    state = "shown";
    order.forEach(({ i }, place) => score[i] += Math.max(1, 5 - place));
    x.after(2500, round);
  }
  round();
  return {
    input(p, d) {
      const i = P.indexOf(p);
      if (d.a !== "go" || early.has(i) || order.some(o => o.i === i)) return;
      if (state === "wait") { early.add(i); score[i] = Math.max(0, score[i] - 2); x.ui(p, [{ k: "big", s: "Priskoro! −2" }]); }
      else if (state === "go") {
        order.push({ i, ms: Math.round(performance.now() - start) });
        x.ui(p, [{ k: "big", s: order[order.length - 1].ms + " ms" }]);
        if (online(P).every(o => early.has(P.indexOf(o)) || order.some(q => q.i === P.indexOf(o)))) close();
      }
    },
    draw(c) {
      box(c, 40, 80, 800, 560, state === "go" ? "#1f8a3b" : "#8e1010", 40);
      label(c, state === "go" ? "TERAZ!" : state === "wait" ? "Čakaj…" : "Poradie", 440, 160, 80);
      order.slice(0, 8).forEach((o, k) => label(c, (k + 1) + ". " + P[o.i].name + "  " + o.ms + " ms", 440, 260 + k * 45, 34));
      label(c, "Kolo " + Math.min(n, 7) + "/7", 440, 680, 26, "#8e8e93");
      names(c, P, 900, 110, p => score[P.indexOf(p)]);
    },
  };
} });
