// p: x from -aspect/2 to aspect/2, y from 0 (floor) to 1.
float flicker() {
    return 0.78 + 0.34 * noise(vec2(u_time * 5.5, 3.0)) - 0.12 * noise(vec2(u_time * 13.0, 9.0));
}

float opening(vec2 p) {
    // The fire box, with an arched top.
    float body = box(p, vec2(0.0, 0.36), vec2(0.46, 0.25), 0.015);
    float arch = length((p - vec2(0.0, 0.56)) * vec2(1.0, 3.4)) - 0.46;
    return min(body, max(arch, 0.56 - p.y));
}

vec3 bricks(vec2 p, vec2 size, vec3 tone, float mortar) {
    vec2 g = p / size;
    g.x += 0.5 * mod(floor(g.y), 2.0);
    vec2 id = floor(g), f = fract(g);
    vec4 r = rnd(id + vec2(37.0, 11.0));
    // Worn, uneven edges.
    float wear = 0.05 * (fbm3(p * 46.0) - 0.5);
    float edge = min(min(f.x, 1.0 - f.x) * size.x, min(f.y, 1.0 - f.y) * size.y) + wear * size.y;
    float face = smoothstep(mortar, mortar + 0.006, edge);
    vec3 brick = tone * (0.65 + 0.7 * r.r) * mix(vec3(1.0), vec3(1.15, 0.85, 0.75), r.g);
    brick *= 0.75 + 0.5 * fbm(p * 22.0 + r.ba * 40.0);
    brick *= 1.0 - 0.45 * smoothstep(0.62, 0.8, fbm3(p * 70.0)); // pits
    // Lit from below: the upper edge of a brick catches less.
    brick *= 0.85 + 0.3 * smoothstep(0.0, 0.25, 1.0 - f.y);
    vec3 joint = vec3(0.17, 0.15, 0.13) * (0.7 + 0.6 * noise(p * 140.0));
    return mix(joint, brick, face);
}

// One log from a to b: bark, rounded, with end grain at b. Returns colour and coverage.
vec4 log_at(vec2 p, vec2 a, vec2 b, float r, float seed) {
    vec2 dir = normalize(b - a), side = vec2(-dir.y, dir.x);
    float along = dot(p - a, dir), across = dot(p - a, side);
    float d = segment(p, a, b) - r * (1.0 + 0.12 * (noise(vec2(along * 30.0, seed)) - 0.5));
    if (d > 0.004) return vec4(0.0);
    float round_ = sqrt(max(0.0, 1.0 - across * across / (r * r)));
    float ridges = fbm(vec2(along * 14.0, across * 95.0 + seed * 7.0));
    vec3 bark = mix(vec3(0.045, 0.025, 0.015), vec3(0.23, 0.13, 0.07), smoothstep(0.35, 0.72, ridges));
    // Charred where the flames lick.
    float charred = smoothstep(0.45, 0.62, fbm(vec2(along * 9.0 + seed, across * 26.0)));
    bark = mix(bark, vec3(0.018, 0.015, 0.014), charred * smoothstep(0.34, 0.05, abs(p.x)));
    bark *= 0.35 + 0.85 * round_;
    // The sawn end.
    float cap = length(vec2(dot(p - b, dir) * 2.4, dot(p - b, side))) - r * 0.94;
    if (cap < 0.0) {
        float rings = sin(length(vec2(dot(p - b, dir) * 2.4, dot(p - b, side))) * 520.0 + 4.0 * noise(p * 60.0));
        vec3 wood = vec3(0.34, 0.2, 0.1) * (0.8 + 0.2 * rings) * (0.7 + 0.6 * noise(p * 130.0));
        bark = mix(wood, vec3(0.06, 0.03, 0.02), smoothstep(-0.008, 0.0, cap));
    }
    return vec4(bark, smoothstep(0.003, -0.002, d));
}

vec4 still(vec2 p) {
    vec3 c = bricks(p, vec2(0.15, 0.062), vec3(0.42, 0.17, 0.11), 0.005);
    float hole = opening(p);
    // Stone surround.
    float surround = smoothstep(0.055, 0.05, hole);
    vec3 stone = vec3(0.36, 0.33, 0.29) * (0.6 + 0.75 * fbm(p * 9.0)) * (0.85 + 0.3 * noise(p * 90.0));
    stone *= 1.0 - 0.35 * smoothstep(0.004, 0.0, abs(fract(atan(p.y - 0.3, p.x) * 3.2) - 0.5) * 0.12);
    stone *= 0.6 + 0.4 * smoothstep(0.0, 0.035, hole);
    c = mix(c, stone, surround);
    // Inside: sooty fire bricks, darker up and to the sides.
    if (hole < 0.0) {
        vec3 back = bricks(p * vec2(1.0, 1.0) + 3.1, vec2(0.1, 0.045), vec3(0.2, 0.11, 0.08), 0.003);
        float soot = fbm(p * vec2(5.0, 3.0));
        back *= mix(1.0, 0.18, smoothstep(0.2, 0.75, p.y + 0.35 * soot - 0.15));
        back *= mix(0.3, 1.0, smoothstep(0.0, 0.12, -hole));
        c = back;
        // Ash bed.
        float ash = smoothstep(0.17, 0.12, p.y - 0.035 * fbm(vec2(p.x * 11.0, 2.0)) + 0.06 * p.x * p.x);
        c = mix(c, vec3(0.2, 0.17, 0.15) * (0.3 + 0.9 * fbm(p * 38.0)), ash);
    }
    // Iron grate.
    for (int i = 0; i < 7; i++) {
        float x = -0.3 + 0.1 * float(i);
        float bar = segment(p, vec2(x, 0.11), vec2(x * 1.04, 0.185)) - 0.008;
        c = mix(c, vec3(0.05, 0.045, 0.045), smoothstep(0.002, -0.001, bar));
    }
    float rail = segment(p, vec2(-0.34, 0.185), vec2(0.34, 0.185)) - 0.009;
    c = mix(c, vec3(0.07, 0.06, 0.06), smoothstep(0.002, -0.001, rail));
    // Logs, the back ones first.
    vec4 l = log_at(p, vec2(-0.3, 0.235), vec2(0.25, 0.3), 0.04, 1.0);
    c = mix(c, l.rgb, l.a);
    l = log_at(p, vec2(0.31, 0.23), vec2(-0.22, 0.31), 0.037, 2.0);
    c = mix(c, l.rgb, l.a);
    l = log_at(p, vec2(-0.33, 0.205), vec2(0.3, 0.215), 0.047, 3.0);
    c = mix(c, l.rgb, l.a);
    // Hearth slab, mantel shelf and its shadow.
    float slab = box(p, vec2(0.0, 0.07), vec2(0.62, 0.036), 0.006);
    vec3 slate = vec3(0.27, 0.25, 0.23) * (0.6 + 0.8 * fbm(p * vec2(7.0, 24.0)));
    slate *= 0.7 + 0.5 * smoothstep(0.075, 0.105, p.y);
    c = mix(c, slate, smoothstep(0.002, -0.002, slab));
    if (p.y < 0.034) {
        // Floor boards.
        float plank = fract(p.x * 5.0 / (0.55 + 8.0 * (0.034 - p.y)));
        vec3 wood = vec3(0.2, 0.11, 0.055) * (0.6 + 0.8 * fbm(vec2(p.x * 9.0, p.y * 130.0)));
        c = wood * (0.55 + 0.45 * smoothstep(0.0, 0.03, min(plank, 1.0 - plank)));
    }
    c *= 1.0 - 0.6 * smoothstep(0.06, 0.0, 0.73 - p.y) * step(p.y, 0.73) * step(abs(p.x), 0.66);
    float mantel = box(p, vec2(0.0, 0.765), vec2(0.66, 0.038), 0.008);
    float grain = fbm(vec2(p.x * 5.0 + 2.0 * fbm(p * 6.0), p.y * 80.0));
    vec3 oak = mix(vec3(0.13, 0.065, 0.03), vec3(0.37, 0.2, 0.09), smoothstep(0.3, 0.7, grain));
    oak *= 0.6 + 0.6 * smoothstep(0.727, 0.8, p.y);
    c = mix(c, oak, smoothstep(0.002, -0.002, mantel));
    return vec4(c, 1.0);
}

vec4 moving(vec2 p) {
    float t = u_time;
    vec3 glow = vec3(0.0);
    float inside = smoothstep(0.012, -0.012, opening(p));
    // Flames: noise rising through a shape that is wide at the logs and breaks up above them.
    vec2 q = vec2(p.x * 1.0, p.y - 0.2);
    for (int layer = 0; layer < 2; layer++) {
        float k = float(layer);
        vec2 s = q * vec2(5.2 + 2.0 * k, 3.0 + k) + vec2(k * 19.0, -t * (1.9 + 0.7 * k));
        vec2 warp = vec2(fbm3(s + vec2(0.0, -t * 0.9)), fbm3(s + vec2(5.2, -t * 1.3))) - 0.5;
        float n = fbm(s + 1.7 * warp);
        float x = q.x + 0.13 * warp.x * smoothstep(0.0, 0.45, q.y);
        float width = 0.31 - 0.08 * k;
        float tall = (0.45 - 0.08 * k) * (0.65 + 0.75 * noise(vec2(x * 9.0 + k * 7.0, t * 1.6)));
        float body = (1.0 - pow(abs(x) / width, 2.0)) * (1.0 - max(q.y, 0.0) / tall);
        float heat = clamp(body * 1.08 + (n - 0.51) * 2.8, 0.0, 1.0) * smoothstep(-0.035, 0.035, q.y);
        heat *= step(abs(x), width * 1.25);
        vec3 ramp = mix(vec3(0.55, 0.03, 0.0), vec3(1.0, 0.38, 0.02), smoothstep(0.08, 0.45, heat));
        ramp = mix(ramp, vec3(1.0, 0.68, 0.12), smoothstep(0.5, 0.82, heat));
        ramp = mix(ramp, vec3(1.0, 0.9, 0.55), smoothstep(0.86, 1.0, heat));
        glow += ramp * smoothstep(0.04, 0.5, heat) * (0.95 - 0.35 * k);
    }
    // Embers breathing in the logs and the ash.
    float bed = smoothstep(0.34, 0.05, abs(p.x)) * smoothstep(0.3, 0.2, p.y) * smoothstep(0.1, 0.15, p.y);
    float cracks = smoothstep(0.56, 0.75, fbm(p * vec2(34.0, 55.0)));
    float pulse = 0.55 + 0.9 * noise(p * 14.0 + vec2(0.0, t * 0.8));
    glow += vec3(1.0, 0.33, 0.04) * bed * cracks * pulse * 1.3;
    // Sparks.
    for (int i = 0; i < 22; i++) {
        vec4 r = rnd(vec2(float(i), 71.0));
        float life = fract(t * (0.16 + 0.35 * r.r) + r.g);
        vec2 at = vec2((r.b - 0.5) * 0.4 + 0.09 * (noise(vec2(t * 0.9, float(i) * 3.0)) - 0.5) * life * 3.0,
                       0.28 + life * (0.25 + 0.3 * r.a));
        vec2 d = (p - at) * vec2(1.0, 0.5);
        glow += vec3(1.0, 0.6, 0.2) * (1.0 - life) * exp(-dot(d, d) * 130000.0) * 2.5;
    }
    // Halo around the fire, and a little smoke above it.
    vec2 h = (p - vec2(0.0, 0.32)) * vec2(1.0, 1.25);
    glow += vec3(0.5, 0.17, 0.03) * exp(-dot(h, h) * 14.0) * 0.55 * flicker();
    float smoke = fbm(vec2(p.x * 6.0, p.y * 4.0 - t * 0.55)) * smoothstep(0.42, 0.6, p.y)
        * smoothstep(0.78, 0.55, p.y) * exp(-p.x * p.x * 22.0);
    // Never past a warm white.
    glow = min(glow, vec3(1.0, 0.86, 0.55)) * inside;
    float cover = smoothstep(0.3, 0.75, smoke) * 0.22 * inside;
    return vec4(glow + vec3(0.09, 0.075, 0.07) * cover, clamp(cover + 0.25 * max(glow.r - 0.6, 0.0), 0.0, 1.0));
}

vec3 combine(vec2 p, vec3 base, vec4 m) {
    // The fire lights the room: near and below more than far and above.
    vec2 d = (p - vec2(0.0, 0.3)) * vec2(0.8, 1.1);
    float near = 1.0 / (1.0 + dot(d, d) * 5.5);
    float inside = smoothstep(0.0, -0.02, opening(p));
    vec3 light = vec3(0.09, 0.09, 0.13) + vec3(1.9, 1.05, 0.55) * near * flicker() * mix(0.85, 1.25, inside);
    vec3 c = base * light;
    // Its reflection in the floor.
    if (p.y < 0.034) c += vec3(0.5, 0.18, 0.03) * exp(-p.x * p.x * 9.0) * flicker() * (0.3 + 0.7 * noise(vec2(p.x * 30.0, p.y * 200.0 + u_time * 2.0)));
    c = c * (1.0 - m.a) + m.rgb;
    return min(c, vec3(1.0, 0.93, 0.7));
}
