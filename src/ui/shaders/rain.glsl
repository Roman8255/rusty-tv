// A window at night: a wet street out of focus, and water running down the glass.
float skyline(float x) {
    float column = floor(x * 6.0);
    float here = rnd(vec2(column, 3.0)).r, next = rnd(vec2(column + 1.0, 3.0)).r;
    return 0.4 + 0.24 * mix(here, next, smoothstep(0.82, 1.0, fract(x * 6.0))) + 0.02 * noise(vec2(x * 40.0, 2.0));
}

vec3 outside(vec2 p, float blur) {
    vec3 sky = mix(vec3(0.16, 0.17, 0.25), vec3(0.035, 0.05, 0.1), smoothstep(0.35, 1.0, p.y));
    sky += vec3(0.05, 0.05, 0.075) * fbm3(p * 2.0 + vec2(u_time * 0.015, 0.0)) * smoothstep(0.45, 0.8, p.y);
    // Houses, their edges soft and their roofs uneven.
    float roof = skyline(p.x);
    float house = smoothstep(roof + blur, roof - blur, p.y);
    vec3 c = mix(sky, vec3(0.03, 0.032, 0.05) + 0.015 * fbm3(p * 14.0), house);
    // Rows of windows, smeared by the wet glass.
    vec2 pane = p * vec2(30.0, 24.0);
    vec4 room = rnd(floor(pane) + 61.0);
    vec2 in_pane = abs(fract(pane) - 0.5);
    float soft = 0.08 + blur * 9.0;
    float window_ = smoothstep(0.3 + soft, 0.3 - soft, in_pane.x) * smoothstep(0.34 + soft, 0.34 - soft, in_pane.y);
    c += vec3(0.24, 0.16, 0.07) * window_ * step(0.83, room.r) * house * step(0.14, p.y) * (0.35 + 0.5 * room.g);
    // Lit windows and street lamps, as soft discs.
    for (int layer = 0; layer < 2; layer++) {
        float scale = layer == 0 ? 17.0 : 8.0;
        vec2 g = p * scale + float(layer) * 31.0;
        vec2 id = floor(g);
        for (int x = -1; x <= 1; x++) {
            for (int y = -1; y <= 1; y++) {
                vec2 cell = id + vec2(float(x), float(y));
                vec4 r = rnd(cell + 5.0);
                vec2 at = cell + 0.2 + 0.6 * r.rg;
                float height = (at.y - float(layer) * 31.0) / scale;
                if (r.b < (layer == 0 ? 0.68 : 0.8) || height > (layer == 0 ? skyline(at.x / scale - float(layer) * 31.0 / scale) - 0.03 : 0.3) || height < 0.1) continue;
                float radius = (layer == 0 ? 0.11 : 0.24) + blur * scale * 0.5;
                float disc = smoothstep(radius, radius * 0.6, length(g - at));
                vec3 tint = r.a < 0.55 ? vec3(1.0, 0.72, 0.32) : r.a < 0.75 ? vec3(0.55, 0.75, 1.0)
                    : r.a < 0.9 ? vec3(1.0, 0.28, 0.2) : vec3(0.4, 1.0, 0.65);
                float twinkle = 0.85 + 0.15 * sin(u_time * (0.3 + r.g) + r.r * 40.0);
                c += tint * disc * twinkle * (layer == 0 ? 0.55 : 0.8);
            }
        }
    }
    // The wet road mirrors it all in long smears.
    float ripple = noise(vec2(p.x * 9.0, p.y * 90.0 - u_time * 1.4));
    float smear = fbm3(vec2(p.x * 22.0 + ripple, 1.0));
    vec3 road = vec3(0.022, 0.027, 0.045) + mix(vec3(1.0, 0.55, 0.2), vec3(0.3, 0.45, 0.8), noise(vec2(p.x * 5.0, 8.0)))
        * smoothstep(0.5, 0.85, smear) * (0.2 + 0.5 * ripple) * (0.3 + p.y * 3.0);
    c = mix(road, c, smoothstep(0.09, 0.17, p.y));
    return c;
}

float lightning() {
    float beat = mod(u_time, 23.0);
    float a = max(0.0, 1.0 - abs(beat - 14.0) * 8.0);
    float b = max(0.0, 1.0 - abs(beat - 14.3) * 5.0);
    return (a + 0.7 * b) * (0.7 + 0.3 * noise(vec2(u_time * 40.0, 1.0)));
}

// Drops on the glass: where they are bends the view. Returns the bend, how much is water, and wetness.
vec4 drops(vec2 p, float scale, float speed) {
    vec2 g = p * vec2(scale, scale * 0.32);
    float column = floor(g.x);
    vec4 shift = rnd(vec2(column, scale));
    g.y += u_time * speed * (0.5 + shift.r) * 0.32 + shift.g * 9.0;
    vec2 id = floor(g), f = fract(g);
    vec4 r = rnd(id + vec2(scale * 3.0, 0.0));
    if (r.r < 0.45) return vec4(0.0);
    // It sticks, then slides.
    float life = fract(u_time * speed * (0.25 + 0.4 * r.g) + r.b);
    float y = 0.85 - 0.7 * smoothstep(0.15, 0.95, life);
    float x = 0.5 + (r.a - 0.5) * 0.5 + 0.08 * sin(y * 22.0 + r.g * 9.0);
    vec2 d = vec2((f.x - x), (f.y - y) / 0.32);
    d.y *= 0.8 + 0.3 * smoothstep(-0.1, 0.1, d.y);
    float size = 0.13 + 0.08 * r.b;
    float drop = smoothstep(size, size * 0.65, length(d));
    // The trail it leaves, with beads in it.
    float trail = smoothstep(size * 0.55, size * 0.1, abs(f.x - x)) * step(y, f.y) * smoothstep(1.0, y, f.y);
    vec2 bead = vec2(f.x - x, (fract(f.y * 9.0) - 0.5) / (9.0 * 0.32));
    float beads = smoothstep(size * 0.35, size * 0.15, length(bead)) * trail;
    vec2 bend = d * drop + bead * beads;
    return vec4(bend / scale, max(drop, beads), trail);
}

vec4 still(vec2 p) { return vec4(0.0); }

vec4 moving(vec2 p) {
    vec4 a = drops(p, 9.0, 0.5);
    vec4 b = drops(p + 7.3, 15.0, 0.35);
    vec2 bend = a.xy + b.xy;
    float water = max(a.z, b.z);
    float wet = max(a.w, b.w);
    // Small beads that just sit there, coming and going.
    vec2 g = p * 55.0;
    vec2 id = floor(g);
    vec4 r = rnd(id);
    vec2 d = fract(g) - 0.5 - (r.rg - 0.5) * 0.5;
    float life = fract(u_time * 0.04 + r.a);
    float bead = smoothstep(0.2 * r.b + 0.04, 0.02, length(d)) * step(0.55, r.a) * (1.0 - life) * (1.0 - wet);
    bend += d * bead / 55.0 * 2.0;
    water = max(water, bead);
    // Fogged glass, clear inside drops and where they have just run.
    float blur = mix(0.038, 0.012, max(wet, water));
    vec3 c = outside(p - bend * 5.0 * water, mix(blur, 0.003, water));
    c = mix(c, c * 1.9 + 0.075, water * 0.7);
    // A glint at the lower edge of each drop.
    c += vec3(0.75, 0.85, 1.0) * water * smoothstep(0.0, -0.012, bend.y) * 0.5;
    // Rain falling outside.
    for (int i = 0; i < 2; i++) {
        float k = float(i);
        vec2 s = vec2(p.x * (60.0 + 40.0 * k) + p.y * (7.0 + 3.0 * k), p.y * (3.0 + 2.0 * k) + u_time * (7.0 + 4.0 * k));
        float streak = smoothstep(0.78, 0.98, noise(s)) * (1.0 - water);
        c += vec3(0.25, 0.32, 0.45) * streak * (0.28 - 0.1 * k);
    }
    float flash = lightning();
    c += vec3(0.45, 0.5, 0.7) * flash * (0.25 + 0.75 * smoothstep(0.35, 0.9, p.y));
    return vec4(c, 1.0);
}

vec3 combine(vec2 p, vec3 base, vec4 m) {
    vec3 c = m.rgb;
    // The window frame and sill.
    float half_width = u_aspect * 0.5;
    float frame = min(min(half_width - abs(p.x), 1.0 - p.y), p.y - 0.055) - 0.028;
    frame = min(frame, abs(p.x) - 0.012);
    frame = min(frame, abs(p.y - 0.64) - 0.012);
    if (frame < 0.0) {
        vec3 wood = vec3(0.075, 0.048, 0.033) * (0.6 + 0.8 * fbm(vec2(p.x * 40.0, p.y * 6.0)));
        wood += vec3(0.08, 0.1, 0.16) * smoothstep(-0.012, 0.0, frame) + vec3(0.2) * lightning() * 0.3;
        // Warm light from the room on the sill.
        wood += vec3(0.11, 0.055, 0.015) * smoothstep(0.09, 0.0, p.y) * exp(-p.x * p.x * 1.6);
        c = wood;
    }
    return c * (1.0 - 0.35 * dot(p - vec2(0.0, 0.5), p - vec2(0.0, 0.5)));
}
