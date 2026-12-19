// The scene has the same six-word quads, colors and eight-word pictures
// on each desktop. Row zero is the first row of an offscreen texture.
uniform usamplerBuffer words;
uniform int start;
uint at(int i) { return texelFetch(words, start + i).r; }
vec4 rgba(uint c) { return vec4(c & 255u, (c>>8)&255u, (c>>16)&255u, c>>24)/255.; }
vec2 pair16(uint p) { return vec2(p & 65535u, p >> 16); }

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
    kind = at(i+5);
    vec2 pixel = vec2(int(at(i)),int(at(i+1))) + local;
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
    fragment = vec4(tint.rgb*a,a);
#else
    fragment = texture(mono,clamp(texel,limits.xy,limits.zw)/vec2(textureSize(mono,0)));
#endif
}
#endif
