// glass_lens.hlsl — 内置暗色透镜（棚灯光学）。
// 从 src/render/material_wgsl/glass_lens.wgsl 逐行移植，常量与算法保持一致。
// 棚灯光学移植自 Brooklyn Nicholson 的 Lumen Glass Lens（MIT，见第三方许可）。
//
// 布局复用内置 glass.hlsl 的 GlassParams（b0 U / t0 bg / s0 samp），入口 fs。
// 参数映射（WGSL → HLSL）：
//   frame.body.zw → bounds.zw      frame.body.xy → bounds.xy
//   frame.shape.x (radius*ppp) → extra.x
//   frame.shape.y (open 0..1)  → lightcfg.w（本帧展开进度）
//   frame.notch.z (isNotch)    → notch.z
//   frame.count.y (dock code)  → extra.w（0=top,1=left,2=right）
//   frame.env.x (time)         → meta2.w
//   frame.env.z (ppp)          → params.y
//   param(0) 棚灯动画开关      → meta2.x
//   param(1) 透明反光模式      → meta2.y

#define MAX_CTL 32

cbuffer U : register(b0) {
    float4 bounds;          // xy = top-left (device px), zw = size (device px)
    float4 params;          // x=chroma, y=ppp, z=morph, w=material
    float4 extra;           // x=radius, y=texW, z=texH, w=dock(0=top,1=left,2=right)
    float4 tint;
    float4 quad;
    float4 misc;
    float4 crect[MAX_CTL];
    float4 cprm[MAX_CTL];
    float4 cstyle[MAX_CTL];
    float4 look;
    float4 notch;           // x=flare, y=fh, z=isNotch, w=isDComp
    float4 lightcfg;        // x=高光, y=shadowOnly, z=投影开关, w=展开进度(open)
    float4 meta;
    float4 meta2;           // x=param0(动画), y=param1(透明反光), z=水滴开关, w=time
};

Texture2D<float4> bg : register(t0);
SamplerState samp : register(s0);

struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

VSOut vs(uint id : SV_VertexID) {
    float2 xy[3] = { float2(-1,-1), float2(3,-1), float2(-1,3) };
    float2 uv[3] = { float2(0,0),  float2(2,0),  float2(0,2)  };
    VSOut o;
    o.pos = float4(xy[id], 0.0, 1.0);
    o.uv  = uv[id];
    return o;
}

static const float3 LENS_BASE = float3(16.0, 17.0, 22.0) / 255.0;
static const float3 LENS_PEARL = float3(244.0, 236.0, 230.0) / 255.0;
static const float3 LENS_ICE = float3(172.0, 202.0, 245.0) / 255.0;
static const float LENS_HEIGHT = 600.0;

float3 studio_surface(float2 p, float2 extent, float corner) {
    float2 q = abs(p) - extent * 0.5 + float2(corner, corner);
    float2 outside = max(q, float2(0.0, 0.0));
    float outside_length = length(outside);
    if (outside_length > 0.0) {
        return float3(outside_length - corner, outside / outside_length * sign(p));
    }
    float2 gap = max(-q, float2(0.0, 0.0));
    float span = max(length(gap), 0.0001);
    float2 weight = gap.yx / span;
    float2 slope = weight * weight * weight;
    float2 normal = slope / max(length(slope), 0.0001) * sign(p);
    return float3(-corner - gap.x * gap.y / span, normal);
}

float studio_profile(float depth, float height) {
    float t = clamp(depth / height, 0.0, 1.0);
    return 1.0 - sqrt(t * (2.0 - t));
}

float3 studio_light(float2 p, float2 extent, float angle, float wave, float drift) {
    float x = p.x / extent.x;
    float y = p.y / LENS_HEIGHT;
    float crest = -0.29 + 0.10 * cos(x * 6.0 + 0.82 * wave) + 0.05 * sin(13.0 * x - angle) + 0.019 * drift;
    float foot = 0.265 + 0.11 * sin(6.0 * x + 0.6 * drift) - 0.06 * cos(12.0 * x + angle) + 0.017 * wave;
    float a = y - crest;
    float b = y - foot;
    float left = x + 0.28 - 0.08 * wave;
    float right = x - 0.28 - 0.07 * drift;
    float top = exp(-19.0 * left * left)
        * (0.45 * exp(-a * a * 140.0) + 0.64 * exp(-abs(a - 0.018) * 100.0) + 0.28 * exp(-abs(a + 0.046) * 94.0));
    float bottom = exp(-21.0 * right * right)
        * (0.29 * exp(-b * b * 145.0) + 0.72 * exp(-abs(b) * 87.0) + 0.38 * exp(-abs(b - 0.06) * 100.0));
    float side = abs(x) - (0.412 + 0.025 * sin(5.0 * y + angle));
    float edge = exp(-abs(side) * 112.0) * (0.34 + 0.35 * cos(4.8 * y + 1.2 * wave));
    float veil_y = y + 0.35;
    float veil = 0.035 + 0.052 * exp(-8.0 * veil_y * veil_y);
    return (LENS_PEARL - LENS_BASE) * veil + LENS_PEARL * (top + edge * 0.6) + LENS_ICE * (bottom + edge * 0.4);
}

float studio_highlight(float distance, float aa, float angle, float height, float cutoff, float amount, float taper) {
    float depth = -distance;
    float falloff = lerp(depth < height ? 1.0 : 0.0, 1.0 - clamp(depth / height, 0.0, 1.0), taper);
    float band = clamp(0.5 + depth / aa, 0.0, 1.0) * clamp(0.5 + (height - depth) / aa, 0.0, 1.0);
    float angular = clamp((angle - cutoff) / (1.0 - cutoff), 0.0, 1.0);
    float h = falloff * band * angular;
    return h / (1.0 + (1.0 / amount - 2.0) * (1.0 - h));
}

float3 studio_reflections(float2 uv, float2 size, float phase, float open, float distance, float2 body_normal, float radius_scaled) {
    bool horizontal = size.x >= size.y;
    float2 oriented_size = horizontal ? size : size.yx;
    float aspect = oriented_size.x / oriented_size.y;
    float2 extent = float2(LENS_HEIGHT * lerp(clamp(aspect, 2.35, 5.0), aspect, open), LENS_HEIGHT);
    float scale = LENS_HEIGHT / oriented_size.y;
    float corner = lerp(175.0, clamp(radius_scaled * scale, 0.0, LENS_HEIGHT * 0.5), open);
    float2 p = ((horizontal ? uv : uv.yx) - float2(0.5, 0.5)) * extent;
    float3 surface = studio_surface(p, extent, corner);
    float body_depth = distance * scale;
    float outline_weight = notch.z > 0.5 ? 1.0 : open;
    float edge = outline_weight * (1.0 - smoothstep(12.0, clamp(corner * 0.8, 32.0, 96.0), -body_depth));
    float d = lerp(surface.x, body_depth, edge);
    float2 direction = lerp(surface.yz, horizontal ? body_normal : body_normal.yx, edge);
    float2 normal = direction / max(length(direction), 0.0001);
    float angle = phase - 1.5707963;
    float wave = sin(angle);
    float drift = cos(angle);
    float2 source = p - normal * (190.0 * studio_profile(max(-d, 0.0), 100.0));
    float2 spread = normal.yx * (4.0 * studio_profile(-d - 50.0, 300.0));
    float3 light = float3(0.0, 0.0, 0.0);
    [unroll]
    for (int i = 0; i < 7; i++) {
        float band = 1.0 - float(i) / 3.0;
        float3 weights = float3(max(band, 0.0) * 0.5, (1.0 - abs(band)) / 3.0, max(-band, 0.0) * 0.5);
        light += studio_light(source + spread * band, extent, angle, wave, drift) * weights;
    }
    float aa = max(dot(abs(normal), extent / oriented_size), 0.3);
    float key_angle = -0.68 + 0.56 * wave;
    float2 key = float2(sin(key_angle), -cos(key_angle));
    float key_alignment = dot(normal, key);
    float side_alignment = dot(normal, float2(key.y, -key.x));
    float bevel = studio_highlight(d, aa, side_alignment, 54.0, -0.5, 0.02, 0.75)
        + studio_highlight(d, aa, -side_alignment, 54.0, -0.5, 0.02, 0.75);
    float sharp = studio_highlight(d, aa, key_alignment, 6.0, 0.5, 0.08, 1.0)
        + studio_highlight(d, aa, -key_alignment, 6.0, 0.5, 0.08, 1.0);
    float diffuse = studio_highlight(d, aa, key_alignment, 108.0, -0.5, 0.018, 1.0)
        + studio_highlight(d, aa, -key_alignment, 108.0, -0.5, 0.018, 1.0);
    float3 shaped = light * (1.0 - 0.65 * bevel * (float3(3.0, 3.0, 3.0) - 2.0 * (LENS_BASE + light)))
        + float3(0.65 * sharp + diffuse - sharp * diffuse, 0.65 * sharp + diffuse - sharp * diffuse, 0.65 * sharp + diffuse - sharp * diffuse);
    return shaped * (1.0 - smoothstep(0.0, 24.0, d));
}

// 岛体圆角矩形 SDF（p 与 body_xy 同为顶原点物理像素）。
float island_sdf(float2 p, float2 body_xy, float2 body_zw, float2 half_size, float radius) {
    float2 q = abs(p - body_xy - body_zw * 0.5) - half_size + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0, 0.0))) - radius;
}

// 岛体投影（多层落影）：与 glass.hlsl::layered_shadow 逐行一致，参数对齐 egui 侧
// src/render/shape.rs::shadow_mapped（刘海，带羽化）与 src/core/app/mod.rs::pill_shadow
// （胶囊，4 层实心圆角矩形、无羽化，最外层到 6 逻辑点）。改这里必须同步 glass.hlsl。
float shadow_layer_alpha(float a, float strength) {
    return floor(255.0 * a * strength + 0.001) / 255.0;
}

float layered_shadow(float d, float ppp, float strength, bool feather) {
    float p = max(ppp, 0.01);
    float t = d / p;
    float a1 = shadow_layer_alpha(0.035, strength);
    float a2 = shadow_layer_alpha(0.050, strength);
    float a3 = shadow_layer_alpha(0.070, strength);
    float a4 = shadow_layer_alpha(0.090, strength);
    float c1, c2, c3, c4;
    if (feather) {
        c1 = saturate((6.00 + 9.00 - t) / 9.00);
        c2 = saturate((3.90 + 5.85 - t) / 5.85);
        c3 = saturate((2.10 + 3.15 - t) / 3.15);
        c4 = saturate((0.90 + 1.35 - t) / 1.35);
    } else {
        c1 = saturate((6.00 - t) * p + 0.5);
        c2 = saturate((3.90 - t) * p + 0.5);
        c3 = saturate((2.10 - t) * p + 0.5);
        c4 = saturate((0.90 - t) * p + 0.5);
    }
    float keep = 1.0;
    keep *= 1.0 - a1 * c1;
    keep *= 1.0 - a2 * c2;
    keep *= 1.0 - a3 * c3;
    keep *= 1.0 - a4 * c4;
    return 1.0 - keep;
}

// 阴影强度：与 Rust 侧非玻璃皮肤的 shadow_k 对齐（≈1.2814），展开进度同款 smoothstep。
float shadow_strength(float enable, float open) {
    return enable * smoothstep(0.1, 0.9, saturate(open)) * 1.2814;
}

float3 sample_px(float2 px) {
    uint w, h;
    bg.GetDimensions(w, h);
    float2 screen_px = float2(px.x + quad.y, (extra.z - px.y) + quad.z);
    float2 uv = saturate(screen_px / float2(max(w, 1u), max(h, 1u)));
    if (quad.x > 0.5) uv.y = 1.0 - uv.y;
    return bg.SampleLevel(samp, uv, 0.0).rgb;
}

float4 fs(VSOut i) : SV_TARGET {
    float ppp = max(params.y, 0.01);
    // 内置 glass.vs 的 uv 是底原点；WGSL 透镜材质用 daozai_vs（顶原点）。
    // 这里把 p 与 body 都翻到顶原点，和 glass_lens.wgsl 的坐标系完全一致。
    // extra.x 是圆角半径，extra.y/z 才是纹理宽高（内置 glass.hlsl 用 float2(extra.y, extra.z)）。
    float2 p_bottom = i.uv * float2(extra.y, extra.z);
    float2 p = float2(p_bottom.x, extra.z - p_bottom.y);
    float2 body_xy = float2(bounds.x, extra.z - bounds.y - bounds.w);
    float2 body_zw = bounds.zw;
    float radius = extra.x;
    // WGSL body_sdf_exact：inset=0, minimum=0（不是普通 body_sdf 的 3px/2px）。
    float2 half_size = max(body_zw * 0.5, float2(0.0, 0.0));
    float r = max(min(radius, min(half_size.x, half_size.y)), 0.0);
    float distance = island_sdf(p, body_xy, body_zw, half_size, r);
    // 岛体外：画投影（与液态玻璃同款 4 层多层落影，受 lightcfg.z 开关与 lightcfg.w 展开进度控制）。
    // 收起态展开进度=0 → 无投影；展开态渐入。
    float thresh = 0.65;
    if (distance > thresh) {
        float shadow = layered_shadow(distance, ppp, shadow_strength(lightcfg.z, lightcfg.w), notch.z > 0.5);
        float sh_aa = max(fwidth(distance), 1.0) * 1.4;
        float edge_fade = smoothstep(thresh, thresh + sh_aa, distance);
        return float4(0, 0, 0, saturate(shadow) * edge_fade);
    }

    float2 size = max(body_zw, float2(1.0, 1.0));
    float short_side = min(size.x, size.y) / ppp;
    float2 local = p - body_xy;
    float2 uv = local / size;
    float time = meta2.w;
    float phase = time * (6.2831853 / 7.0) * meta2.x;
    float open = smoothstep(0.0, 1.0, lightcfg.w);

    float bevel_strength = 1.0;
    if (notch.z > 0.5 && open > 0.0) {
        float4 distances = float4(local.y, local.x, size.x - local.x, size.y - local.y);
        float seam_distance = distances[(uint)extra.w];
        float fade_width = min(34.0, short_side * 0.22) * ppp;
        bevel_strength = lerp(1.0, smoothstep(0.0, fade_width, seam_distance), open);
    }

    float2 step_x = float2(1.0, 0.0);
    float2 step_y = float2(0.0, 1.0);
    float2 gradient = float2(
        island_sdf(p + step_x, body_xy, body_zw, half_size, r) - island_sdf(p - step_x, body_xy, body_zw, half_size, r),
        island_sdf(p + step_y, body_xy, body_zw, half_size, r) - island_sdf(p - step_y, body_xy, body_zw, half_size, r)
    );
    float2 normal = gradient / max(length(gradient), 0.0001);

    float axis = size.x >= size.y ? uv.y : uv.x;
    float strip = 1.0 - smoothstep(5.0, 9.0, short_side);
    float offset = (axis - (0.5 + 0.34 * sin(phase))) / 0.17;
    float trail = (0.10 + 0.70 * exp(-offset * offset))
        * smoothstep(0.0, 0.12, axis) * (1.0 - smoothstep(0.88, 1.0, axis));
    float3 stripe_light = lerp(LENS_PEARL, LENS_ICE, axis) * trail;
    float3 light = stripe_light;
    if (strip < 1.0) {
        float3 reflection = studio_reflections(uv, size, phase, open, distance, normal, radius)
            * (lerp(1.0, 0.88, open) * bevel_strength);
        light = lerp(reflection / (float3(1.0, 1.0, 1.0) - LENS_BASE), stripe_light, strip);
    }
    light = saturate(light);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, distance);

    if (meta2.y > 0.5) {
        return float4(light * alpha, max(light.r, max(light.g, light.b)) * alpha);
    }

    float refraction_width = min(18.0, short_side * 0.27) * ppp;
    float refraction = lerp(1.0, smoothstep(0.0, refraction_width, -distance), open);
    float band = clamp(short_side * 0.40, 5.0, 34.0);
    float bevel = pow(clamp(1.0 + distance / (band * ppp), 0.0, 1.0), 1.65);
    float bend = band * 0.46 * ppp;
    float2 centered = uv - float2(0.5, 0.5);
    float magnify = 0.14 - 0.06 * min(dot(centered, centered) * 2.0, 1.0);
    float2 displacement = centered * size * magnify + normal * (bevel * bend * bevel_strength);
    // sample_px 期望底原点坐标：位移在顶原点算出，翻回底原点再采样。
    float2 displaced_top = p - displacement * refraction;
    float2 displaced_bottom = float2(displaced_top.x, extra.z - displaced_top.y);
    float3 desktop = sample_px(displaced_bottom);
    float brightness = dot(desktop, float3(0.2126, 0.7152, 0.0722));
    float transmission = 0.60 - 0.24 * smoothstep(0.28, 1.0, brightness);
    float3 base = lerp(LENS_BASE, desktop, transmission);
    float3 color = base + light * (float3(1.0, 1.0, 1.0) - base);
    return float4(color * alpha, alpha);
}
