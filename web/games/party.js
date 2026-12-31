// ---------- Kvíz, Kresli a hádaj, Bluf, Kto z nás ----------

// question, right answer, three wrong ones
const QUIZ = `Ktorá planéta je najbližšie k Slnku?|Merkúr|Venuša|Mars|Zem
Aké je hlavné mesto Austrálie?|Canberra|Sydney|Melbourne|Perth
Koľko strán má šesťuholník?|6|5|7|8
Ktorý prvok má značku Fe?|Železo|Fluór|Fosfor|Olovo
V ktorom roku vznikla samostatná Slovenská republika?|1993|1989|1991|1996
Najvyšší štít Slovenska je|Gerlachovský štít|Kriváň|Lomnický štít|Rysy
Najdlhšia rieka Slovenska je|Váh|Dunaj|Hron|Morava
Koľko kostí má dospelý človek?|206|156|256|306
Ktorý oceán je najväčší?|Tichý|Atlantický|Indický|Severný ľadový
Kto namaľoval Monu Lisu?|Leonardo da Vinci|Michelangelo|Raffael|Rembrandt
Koľko hráčov jedného tímu je vo futbale na ihrisku?|11|10|9|12
Aké je hlavné mesto Kanady?|Ottawa|Toronto|Montreal|Vancouver
Najväčší cicavec je|vráskavec obrovský|slon africký|žirafa|kosatka
Pri koľkých °C vrie voda pri normálnom tlaku?|100|90|110|80
Ktorý plyn rastliny prijímajú pri fotosyntéze?|Oxid uhličitý|Kyslík|Dusík|Vodík
Koľko je 7 × 8?|56|54|64|48
Kto napísal Romea a Júliu?|Shakespeare|Dickens|Goethe|Molière
Ktorá krajina má tvar čižmy?|Taliansko|Grécko|Španielsko|Portugalsko
Koľko minút má jeden deň?|1440|1240|1640|2400
Menou Japonska je|jen|jüan|won|rupia
Ktorá púšť je najväčšia horúca púšť?|Sahara|Gobi|Kalahari|Atacama
Koľko farieb má dúha v bežnom delení?|7|5|6|9
Kto vyslovil teóriu relativity?|Einstein|Newton|Tesla|Bohr
Ktoré zviera je na slovenskom eurocente s hodnotou 1 € ?|žiadne, je tam dvojkríž|orol|medveď|kamzík`.split("\n").map(l => l.split("|"));

const WORDS = "pes,mačka,dom,strom,auto,slnko,mesiac,ryba,pizza,gitara,lietadlo,loď,slon,žirafa,bicykel,okuliare,dáždnik,hrad,snehuliak,torta,banán,motýľ,had,korytnačka,telefón,kniha,sopka,most,raketa,kaktus,robot,pirát,princezná,duch,futbal,kľúč,hodiny,čiapka,zmrzlina,pavúk".split(",");

const BLUFFS = [
  ["Trus vombata má tvar ___", "kocky"],
  ["Národným zvieraťom Škótska je ___", "jednorožec"],
  ["Skupina plameniakov sa po anglicky volá ___", "flamboyance"],
  ["Z botanického hľadiska je banán ___", "bobuľa"],
  ["Vo Švajčiarsku sa nesmie chovať osamote ___", "morča"],
  ["Najkratšiu vojnu dejín viedla Británia so štátom ___", "Zanzibar"],
  ["Chobotnica má toľkoto sŕdc", "tri"],
  ["Jediný cicavec, ktorý dokáže aktívne lietať, je ___", "netopier"],
  ["Eiffelova veža je v lete oproti zime o niekoľko centimetrov ___", "vyššia"],
  ["Prvou programátorkou sa nazýva ___", "Ada Lovelace"],
];

const WHOS = ["najskôr zaspí pri filme?", "by prežil zombie apokalypsu?", "minie všetko na blbosti?", "príde vždy neskoro?", "sa stane slávnym?",
  "by zjedol aj pizzu s ananásom o tretej ráno?", "najviac visí na telefóne?", "by sa stratil aj s navigáciou?", "rozplače sa pri rozprávke?",
  "by vyhral v hádke?", "najhoršie spieva, ale spieva najhlasnejšie?", "by zabudol na vlastné narodeniny?"];

const scoreLines = (P, score) => P.map((p, i) => [p.name, score[i]]).sort((a, b) => b[1] - a[1]).map(([n, s], i) => (i + 1) + ". " + n + " – " + s);
const winner = (P, score) => P[score.indexOf(Math.max(...score))].name + " vyhráva!";
const online = P => P.filter(p => p.online);

game({ id: "quiz", name: "Kvíz", icon: "❓", min: 1, max: 12, start(x) {
  const P = x.players, score = P.map(() => 0), deck = shuffle(QUIZ.slice()).slice(0, 8), tint = ["#d70015", "#0a66c2", "#248a3d", "#b08800"];
  let n = -1, options, right, picks, open = false, time = 0;
  function ask() {
    if (++n >= deck.length) return x.end(winner(P, score), scoreLines(P, score));
    const [, good, ...bad] = deck[n];
    options = shuffle([good, ...bad]); right = options.indexOf(good);
    picks = P.map(() => -1); open = true; time = 20;
    x.all([{ k: "buttons", cols: 1, items: options.map((o, i) => ({ v: i, label: o, color: tint[i] })) }]);
  }
  function close() {
    open = false;
    P.forEach((p, i) => x.ui(p, [{ k: "big", s: picks[i] === right ? "Správne ✓" : "Nesprávne ✗" }, { k: "text", s: "Skóre " + score[i] }]));
    x.after(3500, ask);
  }
  ask();
  return {
    input(p, d) {
      const i = P.indexOf(p);
      if (!open || picks[i] >= 0 || !(d.a >= 0 && d.a < 4)) return;
      picks[i] = d.a;
      if (d.a === right) score[i] += 500 + Math.round(time * 25);
      x.ui(p, [{ k: "big", s: "Odpovedané" }]);
      if (online(P).every(o => picks[P.indexOf(o)] >= 0)) close();
    },
    tick(dt) { if (open && (time -= dt) <= 0) { time = 0; close(); } },
    draw(c) {
      if (n >= deck.length) return;
      label(c, "Otázka " + (n + 1) + "/" + deck.length, 640, 50, 24, "#8e8e93");
      wrap(c, deck[n][0], 640, 130, 1100, 46);
      options.forEach((o, i) => {
        const a = 100 + (i % 2) * 550, b = 280 + (i >> 1) * 130;
        box(c, a, b, 530, 110, !open && i !== right ? "#2c2c2e" : tint[i]);
        label(c, o, a + 265, b + 55, 30);
      });
      if (open) box(c, 100, 250, 1080 * time / 20, 10, "#ff9500", 5);
      P.forEach((p, i) => { const a = 120 + (i % 6) * 200, b = 580 + Math.floor(i / 6) * 60;
        disc(c, a, b, 11, picks[i] >= 0 ? p.color : "#3a3a3c"); label(c, p.name + " " + score[i], a + 20, b, 22, p.color, "left"); });
    },
  };
} });

game({ id: "draw", name: "Kresli a hádaj", icon: "✏️", min: 2, max: 10, start(x) {
  const P = x.players, score = P.map(() => 0), words = shuffle(WORDS.slice());
  let round = -1, drawer, word, lines, solved, time, open = false, feed = [];
  const plain = s => String(s).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").trim();
  function next() {
    if (++round >= P.length) return x.end(winner(P, score), scoreLines(P, score));
    drawer = P[round]; word = words[round]; lines = []; solved = new Set(); time = 75; open = true; feed = [];
    if (!drawer.online) return next();
    P.forEach(p => x.ui(p, p === drawer ? [{ k: "text", s: "Nakresli" }, { k: "big", s: word }, { k: "draw" }]
      : [{ k: "text", s: "Kreslí " + drawer.name + ". Čo to je?" }, { k: "input", ph: "Tvoj tip" }]));
  }
  function close() { open = false; x.all([{ k: "big", s: word }]); x.after(4000, next); }
  next();
  return {
    input(p, d) {
      if (!open) return;
      if (p === drawer) {
        if (d.clear) lines = [];
        if (Array.isArray(d.lines) && lines.length < 6000) lines.push(...d.lines.slice(0, 60).filter(l => Array.isArray(l) && l.length === 4));
        return;
      }
      if (typeof d.text !== "string" || solved.has(p)) return;
      if (plain(d.text) === plain(word)) {
        solved.add(p);
        score[P.indexOf(p)] += 200 + Math.round(time * 5);
        score[P.indexOf(drawer)] += 100;
        feed.push(p.name + " uhádol!");
        x.ui(p, [{ k: "big", s: "Uhádol si ✓" }]);
        if (online(P).every(o => o === drawer || solved.has(o))) close();
      } else feed.push(p.name + ": " + d.text.slice(0, 24));
    },
    left(p) { if (open && p === drawer) close(); },
    tick(dt) { if (open && (time -= dt) <= 0) { time = 0; close(); } },
    draw(c) {
      if (round >= P.length) return;
      box(c, 60, 90, 800, 600, "#fff");
      c.lineWidth = 7; c.lineCap = "round"; c.strokeStyle = "#111"; c.beginPath();
      for (const [a, b, d, e] of lines) { c.moveTo(60 + a * 2, 90 + b * 2); c.lineTo(60 + d * 2, 90 + e * 2); }
      c.stroke();
      label(c, "Kreslí " + drawer.name, 60, 46, 32, drawer.color, "left");
      label(c, open ? [...word].map(ch => ch === " " ? "  " : "_").join(" ") : word, 640, 46, 36);
      label(c, String(Math.ceil(time)), 860, 46, 32, "#ff9500", "right");
      names(c, P, 910, 110, p => score[P.indexOf(p)]);
      feed.slice(-5).forEach((s, i) => label(c, s, 900, 570 + i * 30, 22, "#8e8e93", "left"));
    },
  };
} });

game({ id: "bluff", name: "Bluf", icon: "🤥", min: 3, max: 8, start(x) {
  const P = x.players, score = P.map(() => 0), deck = shuffle(BLUFFS.slice()).slice(0, 5);
  let n = -1, lies, options, votes, step = "", time = 0;
  const same = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
  function ask() {
    if (++n >= deck.length) return x.end(winner(P, score), scoreLines(P, score));
    lies = P.map(() => null); step = "write"; time = 60;
    x.all([{ k: "text", s: deck[n][0] }, { k: "input", ph: "Vymysli falošnú odpoveď" }]);
  }
  function choose() {
    step = "vote"; time = 40; votes = P.map(() => -1);
    const texts = [deck[n][1]];
    for (const l of lies) if (l && !texts.some(t => same(t, l))) texts.push(l);
    options = shuffle(texts);
    P.forEach((p, i) => x.ui(p, [{ k: "text", s: "Ktorá je pravá?" }, { k: "buttons", items: options.map((o, k) => ({ v: k, label: o, off: !!lies[i] && same(o, lies[i]) })) }]));
  }
  function reveal() {
    step = "show";
    votes.forEach((v, i) => {
      if (v < 0) return;
      if (same(options[v], deck[n][1])) score[i] += 1000;
      else lies.forEach((l, j) => { if (j !== i && l && same(l, options[v])) score[j] += 500; });
    });
    P.forEach((p, i) => x.ui(p, [{ k: "big", s: "Skóre " + score[i] }]));
    x.after(7000, ask);
  }
  ask();
  return {
    input(p, d) {
      const i = P.indexOf(p);
      if (step === "write" && typeof d.text === "string") {
        if (same(d.text, deck[n][1])) return x.ui(p, [{ k: "text", s: "To je pravá odpoveď! Vymysli inú.\n" + deck[n][0] }, { k: "input", ph: "Iná odpoveď" }]);
        lies[i] = d.text.slice(0, 40);
        x.ui(p, [{ k: "big", s: "Odoslané" }]);
        if (online(P).every(o => lies[P.indexOf(o)])) choose();
      } else if (step === "vote" && options[d.a] !== undefined && votes[i] < 0) {
        votes[i] = d.a;
        x.ui(p, [{ k: "big", s: "Zahlasované" }]);
        if (online(P).every(o => votes[P.indexOf(o)] >= 0)) reveal();
      }
    },
    tick(dt) { if ((step === "write" || step === "vote") && (time -= dt) <= 0) (step === "write" ? choose : reveal)(); },
    draw(c) {
      if (n >= deck.length) return;
      wrap(c, deck[n][0], 640, 90, 1100, 42);
      if (step === "write") {
        label(c, "Píšte vymyslené odpovede… " + Math.ceil(time), 640, 330, 34, "#8e8e93");
        names(c, P, 520, 390, p => lies[P.indexOf(p)] ? "✓" : "");
        return;
      }
      options.forEach((o, k) => {
        const b = 210 + k * 52, good = step === "show" && same(o, deck[n][1]);
        box(c, 240, b - 23, 800, 46, good ? "#248a3d" : "#2c2c2e");
        label(c, o, 640, b, 28);
        if (step === "show" && !good) label(c, P.filter((_, j) => lies[j] && same(lies[j], o)).map(p => p.name).join(", "), 1060, b, 20, "#ff9500", "left");
        if (step === "show") P.filter((_, j) => votes[j] === k).forEach((p, m) => disc(c, 210 - m * 24, b, 10, p.color));
      });
      label(c, P.map((p, i) => p.name + " " + score[i]).join("   "), 640, 690, 22, "#8e8e93");
    },
  };
} });

game({ id: "who", name: "Kto z nás", icon: "👀", min: 3, max: 12, start(x) {
  const P = x.players, chosenTimes = P.map(() => 0), deck = shuffle(WHOS.slice()).slice(0, 7);
  let n = -1, votes, open = false;
  function ask() {
    if (++n >= deck.length) return x.end("Koniec!", scoreLines(P, chosenTimes));
    votes = P.map(() => -1); open = true;
    x.all([{ k: "text", s: "Kto z nás " + deck[n] }, { k: "buttons", cols: 2, items: P.map((p, i) => ({ v: i, label: p.name, color: p.color })) }]);
  }
  function close() {
    open = false;
    const count = P.map((_, i) => votes.filter(v => v === i).length);
    count.forEach((v, i) => { if (v === Math.max(...count) && v) chosenTimes[i]++; });
    x.all([{ k: "big", s: "Pozri na telku" }]);
    x.after(5000, ask);
  }
  ask();
  return {
    input(p, d) {
      const i = P.indexOf(p);
      if (!open || !P[d.a] || votes[i] >= 0) return;
      votes[i] = d.a;
      x.ui(p, [{ k: "big", s: "Zahlasované" }]);
      if (online(P).every(o => votes[P.indexOf(o)] >= 0)) close();
    },
    left() { if (open && online(P).every(o => votes[P.indexOf(o)] >= 0)) close(); },
    draw(c) {
      if (n >= deck.length) return;
      wrap(c, "Kto z nás " + deck[n], 640, 130, 1100, 52);
      if (open) return label(c, "Hlasovalo " + votes.filter(v => v >= 0).length + " z " + online(P).length, 640, 400, 36, "#8e8e93");
      const count = P.map((_, i) => votes.filter(v => v === i).length), most = Math.max(1, ...count);
      P.forEach((p, i) => {
        const b = 260 + i * 37;
        label(c, p.name, 380, b, 24, p.color, "right");
        box(c, 400, b - 14, 600 * count[i] / most + 4, 28, p.color, 6);
        label(c, String(count[i]), 420 + 600 * count[i] / most, b, 22, "#f5f5f7", "left");
      });
    },
  };
} });

