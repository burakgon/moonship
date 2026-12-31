// The scene has the same six-word quads, colors and eight-word pictures
// on each desktop. Row zero is the first row of an offscreen texture.
uniform usamplerBuffer words;
uniform int start;
uint at(int i) { return texelFetch(words, start + i).r; }
vec4 rgba(uint c) { return vec4(c & 255u, (c>>8)&255u, (c>>16)&255u, c>>24)/255.; }
vec2 pair16(uint p) { return vec2(p & 65535u, p >> 16); }
// A point of a curve, two signed shorts, in eighths of a pixel.
vec2 eighths(uint p) { return vec2(int(p << 16) >> 16, int(p) >> 16)/8.; }

#ifdef VERTEX
#define VARY out
#else
#define VARY in
uniform sampler2D mono;
uniform sampler2D colorAtlas;
out vec4 fragment;
#endif
#ifdef INK
VARY vec2 local;
flat VARY vec2 sizePx;
flat VARY vec2 atlas;
flat VARY vec4 tint;
flat VARY uint kind;
// Kind 5, a curve with round ends in a box round it: its two ends, what it
// is drawn toward from the one and to the other, and its pen's width. The
// quad after it holds the rest of its points and draws nothing (kind 6).
flat VARY vec4 ends;
flat VARY vec4 pulls;
flat VARY float pen;
#elif defined(IMAGE)
VARY vec2 texel;
flat VARY vec4 limits;
#endif
#ifdef VERTEX
uniform vec2 viewport;
void main() {
    int id = gl_VertexID;
#ifdef GRID
    gl_Position = vec4(vec2((id<<1)&2, id&2)*2.-1.,0.,1.);
#else
    vec2 corner = vec2(id&1,id>>1);
#ifdef INK
    int i = 6*gl_InstanceID;
    sizePx = pair16(at(i+2));
    local = corner*sizePx;
    atlas = pair16(at(i+3));
    tint = rgba(at(i+4));
    kind = at(i+5) & 255u;
    pen = float(at(i+5) >> 8)/8.;
    ends = vec4(0.);
    pulls = vec4(0.);
    if (kind == 5u) {
        ends = vec4(eighths(at(i+3)), eighths(at(i+8)));
        pulls = vec4(eighths(at(i+6)), eighths(at(i+7)));
    }
    vec2 pixel = vec2(int(at(i)),int(at(i+1))) + local;
    if (kind == 6u) { gl_Position = vec4(0.,0.,0.,1.); return; }
#else
    int i = 8*gl_InstanceID;
    vec4 dest = uintBitsToFloat(uvec4(at(i),at(i+1),at(i+2),at(i+3)));
    vec4 src = uintBitsToFloat(uvec4(at(i+4),at(i+5),at(i+6),at(i+7)));
    vec2 pixel = dest.xy + corner * dest.zw;
    limits = vec4(src.xy+0.5,src.xy+src.zw-0.5);
    texel = src.xy + corner*src.zw;
#endif
    gl_Position = vec4(pixel/viewport*2.-1.,0.,1.);
#endif
}
#else
uniform vec2 origin, cell;
uniform int columns;
#ifdef IMAGE
// The picture is a device's screen: so round at its corners, from the top left
// clockwise, in its own pixels.
uniform int device;
uniform vec4 rounds;
// It is mostly drawn much smaller than it is, and moves: four looks into every
// pixel, each at a size between, so that letters neither break nor blur.
vec4 screen() {
    vec2 size = vec2(textureSize(mono,0));
    vec2 across = dFdx(texel), down = dFdy(texel);
    float by = max(max(length(across), length(down)), 1e-3);
    vec3 color;
    if (by < 1.02) {
        color = textureLod(mono, texel/size, 0.).rgb;
    } else {
        float level = max(log2(by) - 1., 0.);
        color = vec3(0.);
        for (int look = 0; look < 4; look++) {
            vec2 off = vec2(look & 1, look >> 1)*0.5 - 0.25;
            vec2 at = clamp(texel + across*off.x + down*off.y, vec2(0.5), size - 0.5);
            color += textureLod(mono, at/size, level).rgb*0.25;
        }
    }
    vec2 half_ = size*0.5;
    vec2 ends = texel.y < half_.y ? rounds.xy : rounds.wz;
    float round_ = texel.x < half_.x ? ends.x : ends.y;
    vec2 d = abs(texel - half_) - (half_ - round_);
    float edge = length(max(d, 0.)) + min(max(d.x, d.y), 0.) - round_;
    float a = round_ > 0. ? clamp(0.5 - edge/by, 0., 1.) : 1.;
    return vec4(color*a, a);
}
#endif
#ifdef INK
// How far a pixel is from a curve: from the nearest of some of its points,
// and from there a few steps to where it is square to the curve.
float off_curve(vec2 p, vec2 a, vec2 b, vec2 c, vec2 d) {
    // The curve as powers of t, seen from the pixel.
    vec2 k3 = d - a + 3.0 * (b - c);
    vec2 k2 = 3.0 * (a - 2.0 * b + c);
    vec2 k1 = 3.0 * (b - a);
    vec2 k0 = a - p;
    float near = 1e9;
    float t = 0.0;
    for (int look = 0; look <= 16; look++) {
        float s = float(look) / 16.0;
        vec2 q = ((k3 * s + k2) * s + k1) * s + k0;
        float far = dot(q, q);
        if (far < near) {
            near = far;
            t = s;
        }
    }
    for (int go = 0; go < 4; go++) {
        vec2 q = ((k3 * t + k2) * t + k1) * t + k0;
        vec2 u = (3.0 * k3 * t + 2.0 * k2) * t + k1;
        vec2 v = 6.0 * k3 * t + 2.0 * k2;
        t = clamp(t - dot(q, u) / max(dot(u, u) + dot(q, v), 1e-3), 0.0, 1.0);
    }
    vec2 q = ((k3 * t + k2) * t + k1) * t + k0;
    return sqrt(min(near, dot(q, q)));
}
#endif
void main() {
#ifdef GRID
    ivec2 pos = ivec2((gl_FragCoord.xy-origin)/cell);
    fragment = rgba(at(pos.y*columns+pos.x));
#elif defined(INK)
    if (kind == 1u) { fragment = texelFetch(colorAtlas,ivec2(atlas+local),0); return; }
    float a = tint.a;
    if (kind == 0u) a *= texelFetch(mono,ivec2(atlas+local),0).r;
    if (kind == 3u) {
        vec2 d = abs(local-sizePx*0.5) - (sizePx*0.5-atlas.x-atlas.y);
        float edge = length(max(d,0.))+min(max(d.x,d.y),0.)-atlas.x;
        a *= atlas.y > 0. ? 1.-smoothstep(-atlas.y,atlas.y,edge) : clamp(0.5-edge,0.,1.);
    }
    if (kind == 4u) {
        vec2 d = abs(local-sizePx*0.5) - (sizePx*0.5-atlas.x);
        float edge = length(max(d,0.))+min(max(d.x,d.y),0.)-atlas.x;
        a *= clamp(0.5-edge,0.,1.) - clamp(0.5-edge-atlas.y,0.,1.);
    }
    if (kind == 5u) a *= clamp(pen*0.5 + 0.5 - off_curve(local, ends.xy, pulls.xy, pulls.zw, ends.zw), 0., 1.);
    fragment = vec4(tint.rgb*a,a);
#else
    fragment = device != 0 ? screen() : texture(mono,clamp(texel,limits.xy,limits.zw)/vec2(textureSize(mono,0)));
#endif
}
#endif
