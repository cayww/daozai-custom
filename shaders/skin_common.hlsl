// skin_common.hlsl — 独立 HLSL 皮肤（熔岩灯 / 霓虹灯管 / 冰晶霜花 / 湖面水波）共用骨架。
//
// 与内置 glass.hlsl 完全同款的 cbuffer（b0 U）/ 抓屏纹理（t0 bg）/ 采样器（s0 samp），
// 以及同一套岛体 SDF（圆角矩形、刘海 notch、左右停靠旋转）、4 层多层落影、抓屏采样。
// 各皮肤只实现自己的 `fs`；编译入口仍为 /E fs，输出预乘 alpha（blend = ONE / INV_SRC_ALPHA）。

#define MAX_CTL 32

cbuffer U : register(b0) {
    float4 bounds;          // xy = 顶左(设备px, 底原点), zw = 尺寸(设备px)
    float4 params;          // x=chroma, y=ppp, z=morph, w=material
    float4 extra;           // x=radius(设备px), y/z=画布宽高(设备px), w=dock(0=Top,1=Left,2=Right)
    float4 tint;
    float4 quad;            // y/z = 抓屏残差, x = 翻转标志
    float4 misc;
    float4 crect[MAX_CTL];
    float4 cprm[MAX_CTL];
    float4 cstyle[MAX_CTL];
    float4 look;
    float4 notch;           // x=肩部外扩, y=高度, z=isNotch, w=isDComp
    float4 lightcfg;        // x=高光模式, y=shadowOnly, z=投影开关, w=展开进度(0收起..1展开)
    float4 meta;
    float4 meta2;           // x=动画开关(1 开/0 关), w=时间(秒)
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

// 圆角矩形 SDF（local 以岛体中心为原点，half_size 为半宽高，r 为圆角，单位设备像素）。
float rr_sdf(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0, 0.0))) - r;
}

// 刘海 SDF：+b.y 是岛体顶（与 glass.hlsl::notch_sdf 逐行一致）。
float notch_sdf(float2 p, float2 b, float r, float flare, float fh) {
    float t = saturate((b.y - p.y) / max(fh, 1.0));
    float wing = flare * pow(1.0 - t, 2.4);
    float hx = b.x + wing;
    if (p.y < -(b.y - r)) {
        float qx = max(abs(p.x) - (b.x - r), 0.0);
        float qy = -(p.y) - (b.y - r);
        return length(float2(qx, max(qy, 0.0))) - r;
    }
    return max(abs(p.x) - hx, abs(p.y) - b.y);
}

// 岛体 SDF：按停靠方向旋到「贴顶坐标系」再算形状（与 glass.hlsl::island_sdf 一致）。
float island_sdf(float2 local, float2 b, float r) {
    if (extra.w < 0.5) {
        return (notch.z > 0.5) ? notch_sdf(local, b, r, notch.x, notch.y) : rr_sdf(local, b, r);
    }
    float2 q;
    float2 hb = b.yx;
    if (extra.w < 1.5) {
        q = float2(local.y, -local.x);   // Left
    } else {
        q = float2(-local.y, local.x);   // Right
    }
    return (notch.z > 0.5) ? notch_sdf(q, hb, r, notch.x, notch.y) : rr_sdf(q, hb, r);
}

float hash21(float2 p) {
    float2 q = frac(p * float2(0.1031, 0.1030));
    q += dot(q, q.yx + float2(33.33, 33.33));
    return frac((q.x + q.y) * q.x);
}

float2 hash22(float2 p) {
    float n = hash21(p);
    return float2(n, hash21(p + n * 47.13 + 3.17));
}

// 值噪声（双线性）与 3 阶 fbm，供冰晶/水波做纹理起伏。
float vnoise(float2 p) {
    float2 g = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = hash21(g);
    float b = hash21(g + float2(1.0, 0.0));
    float c = hash21(g + float2(0.0, 1.0));
    float d = hash21(g + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float fbm3(float2 p) {
    float sum = 0.0;
    float amp = 0.5;
    for (int i = 0; i < 3; i++) {
        sum += amp * vnoise(p);
        p = p * 2.03 + float2(17.0, 31.0);
        amp *= 0.5;
    }
    return sum;
}

// 多层落影（与 glass.hlsl / glass_lens.hlsl 逐行一致）。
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

float shadow_strength(float enable, float open) {
    return enable * smoothstep(0.1, 0.9, saturate(open)) * 1.2814;
}

// 抓屏纹理采样：px 为底原点设备像素（与 glass.hlsl 同款残差修正）。
float3 sample_px(float2 px) {
    uint w, h;
    bg.GetDimensions(w, h);
    float2 screen_px = float2(px.x + quad.y, (extra.z - px.y) + quad.z);
    float2 uv = saturate(screen_px / float2(max(w, 1u), max(h, 1u)));
    if (quad.x > 0.5) uv.y = 1.0 - uv.y;
    return bg.SampleLevel(samp, uv, 0.0).rgb;
}

// 3x3 小核平均采样（柔化折射/倒影，不依赖额外 mip）。
float3 sample_soft(float2 px, float radius) {
    float3 c = sample_px(px) * 0.4;
    c += sample_px(px + float2(radius, 0.0)) * 0.15;
    c += sample_px(px - float2(radius, 0.0)) * 0.15;
    c += sample_px(px + float2(0.0, radius)) * 0.15;
    c += sample_px(px - float2(0.0, radius)) * 0.15;
    return c;
}

// 岛体外：只画 4 层落影（收起态 open=0 自然消失），预乘 alpha。
float4 island_outside(float distance, float ppp) {
    float shadow = layered_shadow(distance, ppp, shadow_strength(lightcfg.z, lightcfg.w), notch.z > 0.5);
    float sh_aa = max(fwidth(distance), 1.0) * 1.4;
    float edge_fade = smoothstep(0.65, 0.65 + sh_aa, distance);
    return float4(0.0, 0.0, 0.0, saturate(shadow) * edge_fade);
}
