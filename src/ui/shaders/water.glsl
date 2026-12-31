// A fall over a ledge into a pool, between wet rock walls, under a bright sky.
float lip(float x) { return 0.79 + 0.035 * fbm3(vec2(x * 7.0, 4.0)) - 0.03 * exp(-x * x * 30.0); }
float left_wall(float y) { return -0.19 - 0.2 * fbm(vec2(y * 3.0, 1.0)) - 0.1 * smoothstep(0.55, 0.15, y) * 0.3 + 0.07; }
float right_wall(float y) { return 0.17 + 0.2 * fbm(vec2(y * 3.0, 8.0)) - 0.07; }
const float POOL = 0.27;

// Cracked, layered stone lit from the upper left.
vec3 rock(vec2 p, float scale) {
    vec2 q = p * scale + 1.4 * vec2(fbm3(p * scale * 0.7), fbm3(p * scale * 0.7 + 9.0));
    float h = fbm(q * vec2(1.0, 2.1));
    float lit = fbm(q * vec2(1.0, 2.1) + vec2(0.11, -0.16));
    float shade = clamp(0.55 + 4.2 * (h - lit), 0.08, 1.35);
    vec3 c = mix(vec3(0.07, 0.085, 0.085), vec3(0.3, 0.28, 0.23), fbm(q * 0.55 + 3.0));
    c *= shade * (0.7 + 0.6 * noise(p * 190.0));
    c *= 1.0 - 0.55 * smoothstep(0.055, 0.0, abs(fbm(q * vec2(2.3, 0.8) + 21.0) - 0.5));
    return c;
}
// Moss and hanging plants, thick on ledges.
vec4 moss(vec2 p, float amount) {
    float cover = fbm(p * vec2(11.0, 19.0) + 4.0) + 0.45 * fbm3(p * 55.0) - 0.22 + amount;
    float leaf = noise(p * 150.0);
    vec3 c = mix(vec3(0.025, 0.09, 0.025), vec3(0.2, 0.42, 0.07), leaf * fbm3(p * 30.0) * 1.8);
    return vec4(c, smoothstep(0.68, 0.82, cover));
}

vec2 boulder_at(int i) {
    vec4 r = rnd(vec2(float(i), 90.0));
    return vec2((i < 3 ? -1.0 : 1.0) * (0.2 + 0.45 * r.r), 0.04 + 0.17 * r.g);
}
// Below zero inside boulder i.
float boulder(vec2 p, int i) {
    vec4 r = rnd(vec2(float(i), 90.0));
    vec2 at = boulder_at(i);
    vec2 size = vec2(0.09, 0.05) * (1.3 - at.y * 2.5) * (0.7 + 0.6 * r.b);
    float d = length((p - at) / size) - 1.0;
    // Too far to matter, and the noise costs.
    if (d > 0.6) return d;
    return d + 0.5 * (fbm3(p * 28.0 + r.a * 30.0) - 0.5);
}

vec4 still(vec2 p) {
    // Sky, haze and far forest.
    vec3 c = mix(vec3(0.78, 0.88, 0.9), vec3(0.28, 0.52, 0.78), smoothstep(0.75, 1.0, p.y));
    c = mix(c, vec3(1.0), smoothstep(0.5, 0.8, fbm(p * vec2(3.0, 7.0))) * 0.5);
    for (int i = 0; i < 3; i++) {
        float k = float(i);
        float x = p.x * (26.0 - 6.0 * k) + k * 13.0;
        float tip = abs(fract(x) - 0.5) * 2.0;
        float ridge = 0.93 - 0.035 * k + 0.07 * (fbm3(vec2(p.x * 3.0 + k * 5.0, k)) - 0.5)
            + (0.05 + 0.02 * k) * (1.0 - tip) * rnd(vec2(floor(x), 40.0 + k)).r - 0.03;
        float tree = smoothstep(ridge + 0.004, ridge - 0.004, p.y + 0.008 * noise(p * 160.0));
        vec3 green = mix(vec3(0.38, 0.52, 0.5), vec3(0.05, 0.15, 0.1), k / 2.0);
        c = mix(c, green * (0.75 + 0.5 * noise(p * vec2(90.0, 60.0))), tree);
    }
    // The back cliff behind the water.
    float top = lip(p.x);
    if (p.y < top) {
        vec3 back = rock(p, 7.0) * 0.6;
        vec4 m = moss(p + 2.0, -0.06);
        c = mix(back, m.rgb * 0.6, m.a);
        c *= 0.4 + 0.6 * smoothstep(top, top - 0.2, p.y);
    }
    // The walls in front.
    float dl = left_wall(p.y) - p.x + 0.015 * fbm3(p * 30.0);
    float dr = p.x - right_wall(p.y) + 0.015 * fbm3(p * 30.0 + 5.0);
    float wall_top = 0.86 + 0.09 * fbm(vec2(p.x * 4.0, 12.0)) + 0.05 * smoothstep(0.3, 0.8, abs(p.x));
    float d = max(dl, dr);
    if (d > 0.0 && p.y < wall_top) {
        vec3 w = rock(p * vec2(1.0, 1.15), 5.0) * (0.55 + 0.7 * smoothstep(0.1, 0.9, p.y));
        // A bright edge where the wall turns towards the fall.
        w += vec3(0.16, 0.2, 0.19) * smoothstep(0.03, 0.0, d) * fbm3(p * 25.0);
        vec4 m = moss(p, 0.22 * smoothstep(wall_top - 0.2, wall_top, p.y) + 0.07 * smoothstep(0.1, 0.0, d));
        c = mix(w, m.rgb * (0.6 + 0.6 * p.y), m.a);
    }
    // Ferns and grass hanging over the top edges.
    if (d > -0.02) {
        float blade = smoothstep(0.55, 0.75, noise(vec2(p.x * 130.0 + 6.0 * p.y, p.y * 18.0)));
        float near = smoothstep(0.06, 0.0, abs(p.y - wall_top + 0.015));
        c = mix(c, vec3(0.08, 0.22, 0.05) * (0.7 + p.y), blade * near);
    }
    for (int i = 0; i < 6; i++) {
        if (boulder(p, i) < 0.0) {
            vec2 at = boulder_at(i);
            float up = (p.y - at.y) / 0.05;
            vec4 green = moss(p, 0.15 * smoothstep(-0.2, 0.8, up));
            vec3 stone = rock(p, 13.0) * (0.45 + 0.7 * smoothstep(-1.0, 1.0, up));
            c = mix(stone, green.rgb, green.a);
        }
    }
    return vec4(c, 1.0);
}

// The falling water at p: how white it is and how much it covers.
vec2 curtain(vec2 p) {
    float top = lip(p.x);
    float fallen = top - p.y;
    float spread = 0.11 + 0.05 * sqrt(max(fallen, 0.0)) + 0.012 * fbm3(vec2(p.y * 6.0 - u_time, 2.0));
    float x = p.x + 0.012 * (fbm3(vec2(p.x * 9.0, p.y * 4.0 + u_time * 1.1)) - 0.5);
    float inside = smoothstep(spread, spread - 0.04, abs(x)) * step(p.y, top + 0.006) * step(POOL - 0.02, p.y);
    if (inside <= 0.0) return vec2(0.0);
    // Stretched noise, faster the further it has fallen.
    float run = sqrt(max(fallen, 0.0) + 0.02) * 2.6 - u_time * 1.55;
    float strands = fbm(vec2(x * 62.0, run * 3.4));
    float ropes = fbm(vec2(x * 21.0 + 7.0, run * 2.1));
    float spray = fbm3(vec2(x * 150.0, run * 14.0));
    float white = smoothstep(0.33, 0.72, strands * 0.55 + ropes * 0.45) + 0.45 * smoothstep(0.6, 0.85, spray);
    white = clamp(white + smoothstep(0.025, 0.0, fallen) + 0.55 * smoothstep(0.22, 0.0, p.y - POOL), 0.0, 1.0);
    float thick = inside * clamp(0.45 + 0.75 * ropes + 0.3 * smoothstep(0.03, 0.0, fallen), 0.0, 1.0);
    return vec2(white, thick);
}

vec4 moving(vec2 p) {
    vec3 c = vec3(0.0);
    float a = 0.0;
    // Two thin side falls, then the main one.
    for (int i = 0; i < 2; i++) {
        float at = i == 0 ? -0.2 : 0.215;
        float x = p.x - at - 0.01 * fbm3(vec2(p.y * 14.0, float(i)));
        float thin = smoothstep(0.017, 0.0, abs(x)) * step(p.y, 0.62 + 0.08 * float(i)) * step(POOL, p.y);
        float s = fbm(vec2(x * 130.0, p.y * 9.0 + u_time * 4.0 + float(i) * 8.0));
        float k = thin * smoothstep(0.35, 0.75, s);
        c = mix(c, vec3(0.82, 0.92, 0.95), k);
        a = max(a, k * 0.85);
    }
    vec2 w = curtain(p);
    vec3 water = mix(vec3(0.17, 0.42, 0.44), vec3(0.96, 0.99, 1.0), w.x);
    c = c * (1.0 - w.y) + water * w.y;
    a = a * (1.0 - w.y) + w.y;
    // Mist boiling up where it lands.
    vec2 m = (p - vec2(0.0, POOL + 0.015)) * vec2(2.9, 6.5);
    float puff = fbm(p * vec2(9.0, 11.0) + vec2(0.0, -u_time * 0.75)) * 0.7 + 0.5 * fbm3(p * 24.0 - vec2(u_time * 0.4, u_time * 1.3));
    float mist = clamp(exp(-dot(m, m)) * puff * 1.7, 0.0, 0.93);
    c = c * (1.0 - mist) + vec3(0.9, 0.95, 0.97) * mist;
    a = a * (1.0 - mist) + mist;
    // Drifting haze.
    float haze = fbm3(vec2(p.x * 3.0 - u_time * 0.08, p.y * 5.0)) * exp(-36.0 * (p.y - POOL - 0.09) * (p.y - POOL - 0.09)) * 0.22;
    c = c * (1.0 - haze) + vec3(0.75, 0.85, 0.88) * haze;
    a = a * (1.0 - haze) + haze;
    return vec4(c, a);
}

vec3 combine(vec2 p, vec3 base, vec4 m) {
    vec3 c = base;
    float shore = POOL + 0.02 * fbm3(vec2(p.x * 8.0, 6.0)) * smoothstep(0.1, 0.4, abs(p.x));
    if (p.y < shore) {
        float depth = (shore - p.y) / shore;
        float rings = sin(length(vec2(p.x * 0.75, (p.y - POOL) * 3.2)) * 120.0 - u_time * 6.0);
        float chop = noise(vec2(p.x * 30.0, p.y * 140.0 - u_time * 1.8)) - 0.5;
        vec2 wobble = vec2(chop * 0.02 + rings * 0.004 * exp(-abs(p.x) * 5.0), chop * 0.03);
        // The pool mirrors what stands above it.
        vec2 up = vec2(p.x, shore + (shore - p.y) * 1.5) + wobble;
        vec3 mirror = TEXTURE(u_still, vec2(up.x / u_aspect + 0.5, up.y)).rgb;
        vec2 fall = curtain(up);
        mirror = mix(mirror, vec3(0.75, 0.88, 0.9), fall.x * fall.y);
        vec3 deep = vec3(0.015, 0.11, 0.11);
        c = mix(deep, mirror, 0.55 * (1.0 - depth) + 0.1);
        // Foam spreading from where the water lands, and glints.
        float foam = fbm(vec2(p.x * 26.0, p.y * 70.0 + u_time * 0.9)) - 0.1;
        foam = smoothstep(0.42, 0.72, foam + 0.3 * exp(-pow(length(vec2(p.x * 3.2, (p.y - POOL) * 9.0)), 2.0)))
            * exp(-abs(p.x) * 4.5) * exp(-depth * 2.0);
        c = mix(c, vec3(0.85, 0.94, 0.95), foam);
        c += vec3(0.3, 0.42, 0.4) * smoothstep(0.34, 0.5, chop) * (1.0 - depth * 0.6);
        // Boulders standing in the shallows: painted once, only their wash moves.
        for (int i = 0; i < 6; i++) {
            float d = boulder(p, i);
            if (d < 0.0) c = base;
            else c = mix(c, vec3(0.8, 0.9, 0.92), smoothstep(0.22, 0.0, d) * step(p.y, boulder_at(i).y) * (0.4 + 0.4 * chop));
        }
    }
    c = c * (1.0 - m.a) + m.rgb;
    // Soft rays from the sky.
    float ray = fbm3(vec2((p.x + p.y * 0.45) * 7.0, u_time * 0.07));
    c += vec3(0.16, 0.18, 0.14) * smoothstep(0.55, 0.85, ray) * smoothstep(0.1, 0.9, p.y);
    return c * (1.0 - 0.22 * dot(p - vec2(0.0, 0.55), p - vec2(0.0, 0.55)));
}
