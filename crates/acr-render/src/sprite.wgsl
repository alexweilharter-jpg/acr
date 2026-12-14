// Palette-indexed sprite layers. Each instance draws one decoded GP layer.
//
// Atlas texels are (value, coverage); darkness levels are stored as their alpha. The
// palette lookup happens here so player colours and palette effects stay cheap to change
// at runtime.

struct Globals {
    screen: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var palette: texture_2d<f32>;
@group(1) @binding(0) var page: texture_2d<u32>;

// Must match `LayerKind` in lib.rs.
const KIND_OPAQUE: u32 = 0u;
const KIND_PLAYER: u32 = 1u;
const KIND_TRANSLUCENT: u32 = 2u;
const KIND_SHADOW_LEVELS: u32 = 3u;
const KIND_SHADOW: u32 = 4u;
const PLAYER_RAMP_BASE: u32 = 208u; // 0xD0
// Kind bit of a half transparent instance (`TRANSPARENT` in lib.rs).
const TRANSPARENT: u32 = 256u;
// Kind bit of darkness levels that lighten (`WHITE` in lib.rs): `AGEW_1W.GRD` row r moves a
// colour about r / 62 of the way to white, half as far as `AGEW_1D.GRD` darkens.
const WHITE: u32 = 512u;
// Kind bit of a lightened instance (`BRIGHT` in lib.rs): a selected building blinking.
const BRIGHT: u32 = 1024u;

struct Instance {
    @location(0) dst: vec4<f32>,  // screen px: x, y, w, h
    @location(1) src: vec4<u32>,  // atlas px: x, y, w, h
    @location(2) kind: u32,
    @location(3) param: u32,
    // Depth in the 3D pass (0 otherwise).
    @location(4) depth: f32,
    // Fog of war under the free camera: the share of black (fog_world.rs).
    @location(5) fog: f32,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) src: vec4<u32>,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) @interpolate(flat) param: u32,
    @location(4) @interpolate(flat) fog: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let px = inst.dst.xy + corner * inst.dst.zw;
    var out: VsOut;
    out.pos = vec4<f32>(px.x / globals.screen.x * 2.0 - 1.0, 1.0 - px.y / globals.screen.y * 2.0, inst.depth, 1.0);
    out.local = corner * vec2<f32>(inst.src.zw);
    out.src = inst.src;
    out.kind = inst.kind;
    out.param = inst.param;
    out.fog = inst.fog;
    return out;
}

fn palette_color(index: u32) -> vec3<f32> {
    return textureLoad(palette, vec2<i32>(i32(index & 255u), 0), 0).rgb;
}

// Sharp bilinear: drawn larger or smaller than 1:1 (the window's scale, the zoom), the four
// texels around the pixel are blended only across a band one screen pixel wide at each texel
// edge, so pixels keep their crisp look without the uneven widths and jagged edges of a plain
// nearest lookup at fractional scales. At 1:1 on the texel grid this is the nearest lookup.
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let w = max(fwidth(in.local), vec2<f32>(1e-4, 1e-4));
    let scale = 1.0 / w;
    let p = in.local - vec2<f32>(0.5, 0.5);
    let i = floor(p);
    let f = clamp((fract(p) - vec2<f32>(0.5, 0.5)) * scale + vec2<f32>(0.5, 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let a = layer_color(in, i);
    let b = layer_color(in, i + vec2<f32>(1.0, 0.0));
    let c0 = layer_color(in, i + vec2<f32>(0.0, 1.0));
    let d = layer_color(in, i + vec2<f32>(1.0, 1.0));
    // Blend premultiplied, so transparent texels do not darken the edge.
    let pa = vec4<f32>(a.rgb * a.a, a.a);
    let pb = vec4<f32>(b.rgb * b.a, b.a);
    let pc = vec4<f32>(c0.rgb * c0.a, c0.a);
    let pd = vec4<f32>(d.rgb * d.a, d.a);
    let m = mix(mix(pa, pb, f.x), mix(pc, pd, f.x), f.y);
    if (m.a < 0.02) {
        discard;
    }
    let l = vec4<f32>(m.rgb / m.a, m.a);
    var rgb = l.rgb;
    let k = in.kind & 255u;
    if ((in.kind & BRIGHT) != 0u && k != KIND_SHADOW && k != KIND_SHADOW_LEVELS) {
        rgb = mix(rgb, vec3<f32>(1.0, 1.0, 1.0), 0.22);
    }
    let c = vec4<f32>(rgb * (1.0 - in.fog), l.a);
    if ((in.kind & TRANSPARENT) != 0u) {
        return vec4<f32>(c.rgb, c.a * 0.5);
    }
    return c;
}

// The colour of texel `at` of the layer (clamped to the layer), alpha 0 where it is empty.
fn layer_color(in: VsOut, at: vec2<f32>) -> vec4<f32> {
    let hi = vec2<f32>(in.src.zw) - vec2<f32>(1.0, 1.0);
    let texel = in.src.xy + vec2<u32>(clamp(at, vec2<f32>(0.0), hi));
    let t = textureLoad(page, vec2<i32>(texel), 0);
    if (t.g == 0u) {
        return vec4<f32>(0.0);
    }
    let v = t.r;
    switch in.kind & 255u {
        case KIND_PLAYER: {
            return vec4<f32>(palette_color(PLAYER_RAMP_BASE + 4u * in.param + v), 1.0);
        }
        case KIND_TRANSLUCENT: {
            return vec4<f32>(palette_color(v), f32(in.param) / 255.0);
        }
        case KIND_SHADOW_LEVELS: {
            if ((in.kind & WHITE) != 0u) {
                return vec4<f32>(1.0, 1.0, 1.0, f32(v) / 510.0);
            }
            return vec4<f32>(0.0, 0.0, 0.0, f32(v) / 255.0);
        }
        case KIND_SHADOW: {
            return vec4<f32>(0.0, 0.0, 0.0, f32(in.param) / 255.0);
        }
        default: {
            return vec4<f32>(palette_color(v), 1.0);
        }
    }
}
