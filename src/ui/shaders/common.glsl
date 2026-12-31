// Shared by the scenes. PASS 0 paints what never changes, once; PASS 1 what moves, at a lower
// resolution; PASS 2 puts the two together at the size of the screen.
#ifdef GL_ES
precision highp float;
precision highp sampler2D;
#endif
VARYING vec2 v_uv;
uniform sampler2D u_noise;
uniform sampler2D u_still;
uniform sampler2D u_moving;
uniform float u_time;
uniform float u_aspect;
uniform float u_fade;
#define SPARKS 22
uniform vec3 u_sparks[SPARKS];

// Smooth noise from one texture fetch.
float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return TEXTURE(u_noise, (i + f + 0.5) / 256.0).r;
}
vec4 rnd(vec2 cell) {
    return TEXTURE(u_noise, (floor(cell) + 0.5) / 256.0);
}
float fbm(vec2 p) {
    float sum = 0.0, amp = 0.5;
    for (int i = 0; i < 5; i++) {
        sum += amp * noise(p);
        p = mat2(1.6, 1.2, -1.2, 1.6) * p + 17.3;
        amp *= 0.5;
    }
    return sum;
}
float fbm3(vec2 p) {
    return 0.57 * noise(p) + 0.29 * noise(p * 2.03 + 11.7) + 0.14 * noise(p * 4.11 + 5.2);
}
// Distance to a line segment, for logs, branches and rims.
float segment(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0));
}
float box(vec2 p, vec2 centre, vec2 half_size, float r) {
    vec2 d = abs(p - centre) - half_size + r;
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
}
