// Moonship's shaders: every cell's background in one pass, then every
// glyph, line and cursor as a quad laid over it; and the images programs
// put, under the text or over it.

#include <metal_stdlib>
using namespace metal;

// A screen's place in the target, in pixels.
struct Grid {
    float2 origin;
    float2 cell;
    uint cols;
    uint rows;
};

struct Position {
    float4 position [[position]];
};

// One triangle that covers the whole target; a scissor keeps it to a grid.
vertex Position whole(uint id [[vertex_id]]) {
    float2 p = float2((id << 1) & 2, id & 2);
    return { float4(p * float2(2, -2) + float2(-1, 1), 0, 1) };
}

// Each pixel takes its cell's background, packed as red, green, blue and
// alpha bytes: the bytes come out exactly as they went in.
fragment float4 backgrounds(Position in [[stage_in]],
                            constant Grid &grid [[buffer(0)]],
                            const device uint *colors [[buffer(1)]]) {
    uint2 cell = uint2(max(in.position.xy - grid.origin, 0.0) / grid.cell);
    cell = min(cell, uint2(grid.cols - 1, grid.rows - 1));
    return unpack_unorm4x8_to_float(colors[cell.y * grid.cols + cell.x]);
}

// A glyph from an atlas (kind 0: coverage, 1: color), a solid rectangle
// (kind 2), or a rectangle with corners rounded `atlas.x` pixels, its edges
// smoothed (kind 3), or the edge of one `atlas.y` pixels wide (kind 4),
// at a whole pixel; or a curve with round ends in a box round it (kind 5),
// the rest of whose points are in the quad after it, which draws nothing
// itself (kind 6). The kind is the lowest byte of its word.
struct Quad {
    int2 position;
    ushort2 size;
    ushort2 atlas;
    uint color;
    uint kind;
};

struct Ink {
    float4 position [[position]];
    float2 atlas;
    float4 color;
    uint kind [[flat]];
    // Where in the quad, and its size and corners, for kind 3; and how
    // many pixels its edge fades over, the quad that much bigger each way.
    float2 local;
    float2 size [[flat]];
    float radius [[flat]];
    float soft [[flat]];
    // For kind 5, in the quad: the curve's two ends, and what it is drawn
    // toward from the one and to the other. Its pen's width is `radius`.
    float4 ends [[flat]];
    float4 pulls [[flat]];
};

// A point of a curve, two signed shorts, in eighths of a pixel.
static float2 eighths(ushort2 pair) {
    return float2(as_type<short2>(pair)) / 8.0;
}

vertex Ink place(uint id [[vertex_id]],
                uint instance [[instance_id]],
                constant float2 &viewport [[buffer(0)]],
                const device Quad *quads [[buffer(1)]]) {
    Quad q = quads[instance];
    float2 corner = float2(id & 1, id >> 1);
    float2 pixel = float2(q.position) + corner * float2(q.size);
    uint kind = q.kind & 255;
    Ink out;
    out.position = float4(pixel / viewport * float2(2, -2) + float2(-1, 1), 0, 1);
    out.atlas = float2(q.atlas) + corner * float2(q.size);
    out.color = unpack_unorm4x8_to_float(q.color);
    out.kind = kind;
    out.local = corner * float2(q.size);
    out.size = float2(q.size);
    out.radius = float(q.atlas.x);
    out.soft = float(q.atlas.y);
    out.ends = float4(0.0);
    out.pulls = float4(0.0);
    if (kind == 5) {
        Quad rest = quads[instance + 1];
        out.radius = float(q.kind >> 8) / 8.0;
        out.ends = float4(eighths(q.atlas), eighths(rest.size));
        out.pulls = float4(eighths(as_type<ushort2>(rest.position.x)), eighths(as_type<ushort2>(rest.position.y)));
    } else if (kind == 6) {
        out.position = float4(0.0, 0.0, 0.0, 1.0);
    }
    return out;
}

// How far a pixel is from a curve: from the nearest of some of its points,
// and from there a few steps to where it is square to the curve.
static float off_curve(float2 p, float2 a, float2 b, float2 c, float2 d) {
    // The curve as powers of t, seen from the pixel.
    float2 k3 = d - a + 3.0 * (b - c);
    float2 k2 = 3.0 * (a - 2.0 * b + c);
    float2 k1 = 3.0 * (b - a);
    float2 k0 = a - p;
    float near = 1e9;
    float t = 0.0;
    for (int look = 0; look <= 16; look++) {
        float s = float(look) / 16.0;
        float2 q = ((k3 * s + k2) * s + k1) * s + k0;
        float far = dot(q, q);
        if (far < near) {
            near = far;
            t = s;
        }
    }
    for (int go = 0; go < 4; go++) {
        float2 q = ((k3 * t + k2) * t + k1) * t + k0;
        float2 u = (3.0 * k3 * t + 2.0 * k2) * t + k1;
        float2 v = 6.0 * k3 * t + 2.0 * k2;
        t = clamp(t - dot(q, u) / max(dot(u, u) + dot(q, v), 1e-3), 0.0, 1.0);
    }
    float2 q = ((k3 * t + k2) * t + k1) * t + k0;
    return sqrt(min(near, dot(q, q)));
}

// Premultiplied, laid over what is drawn already.
fragment float4 ink(Ink in [[stage_in]],
                    texture2d<float> mono [[texture(0)]],
                    texture2d<float> color [[texture(1)]]) {
    constexpr sampler nearest(coord::pixel, filter::nearest);
    if (in.kind == 1) {
        return color.sample(nearest, in.atlas);
    }
    float coverage;
    if (in.kind == 3) {
        // How far outside the rounded rectangle, in pixels.
        float2 half_size = in.size * 0.5;
        float2 p = abs(in.local - half_size) - (half_size - in.soft - in.radius);
        float d = length(max(p, 0.0)) + min(max(p.x, p.y), 0.0) - in.radius;
        coverage = in.soft > 0.0 ? 1.0 - smoothstep(-in.soft, in.soft, d) : clamp(0.5 - d, 0.0, 1.0);
    } else if (in.kind == 4) {
        // An edge `soft` pixels wide just inside the rounded rectangle.
        float2 half_size = in.size * 0.5;
        float2 p = abs(in.local - half_size) - (half_size - in.radius);
        float d = length(max(p, 0.0)) + min(max(p.x, p.y), 0.0) - in.radius;
        coverage = clamp(0.5 - d, 0.0, 1.0) - clamp(0.5 - d - in.soft, 0.0, 1.0);
    } else if (in.kind == 5) {
        float d = off_curve(in.local, in.ends.xy, in.pulls.xy, in.pulls.zw, in.ends.zw);
        coverage = clamp(in.radius * 0.5 + 0.5 - d, 0.0, 1.0);
    } else {
        coverage = in.kind == 2 ? 1.0 : mono.sample(nearest, in.atlas).r;
    }
    float alpha = coverage * in.color.a;
    return float4(in.color.rgb * alpha, alpha);
}

// A part of an image, drawn over a rectangle of the target: both in
// pixels, left, top, width and height; the part in the texture's own.
struct Picture {
    float4 dest;
    float4 source;
};

struct Sampled {
    float4 position [[position]];
    float2 texel;
    // Half a texel in from the part's edges: what is sampled never takes
    // in the image around the part.
    float4 bounds [[flat]];
};

vertex Sampled picture(uint id [[vertex_id]],
                       uint instance [[instance_id]],
                       constant float2 &viewport [[buffer(0)]],
                       const device Picture *pictures [[buffer(1)]]) {
    Picture p = pictures[instance];
    float2 corner = float2(id & 1, id >> 1);
    float2 pixel = p.dest.xy + corner * p.dest.zw;
    Sampled out;
    out.position = float4(pixel / viewport * float2(2, -2) + float2(-1, 1), 0, 1);
    out.texel = p.source.xy + corner * p.source.zw;
    out.bounds = float4(p.source.xy + 0.5, p.source.xy + p.source.zw - 0.5);
    return out;
}

// The texture holds its colors premultiplied, laid over what is drawn
// already; scaled smoothly.
fragment float4 image(Sampled in [[stage_in]],
                      texture2d<float> picture [[texture(0)]]) {
    constexpr sampler smooth(coord::pixel, filter::linear, address::clamp_to_edge);
    return picture.sample(smooth, clamp(in.texel, in.bounds.xy, in.bounds.zw));
}
