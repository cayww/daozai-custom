// fluted_glass.hlsl — 长虹玻璃（竖向圆柱棱纹 + 桌面折射）。
// 布局复用内置 glass.hlsl / glass_lens.hlsl 的 GlassParams（b0 U / t0 bg / s0 samp），入口 fs。
//
// 光学（与 egui 回退版 render/themed_skins.rs::fluted_compose 同一形态，但这里做真折射）：
//   - 每根棱是一段圆柱面（周期 15 逻辑点）：按 x 方向法线偏移抓屏采样位置，
//     背后桌面在每根棱里被真实弯折、左右错位，越靠棱边弯折越强；
//   - 折射采样做 3 点小核平均（轻磨砂扩散），再与乳白底混合，保持浅色玻璃观感；
//   - 迎光高光（棱左侧）+ 背光暗带（棱右侧）+ 顶部略亮底部略沉 + 边缘白色亮线；
//   - 岛体外画与玻璃透镜/液态玻璃同款多层落影（lightcfg.z 开关、lightcfg.w 展开进度）。
//
// 参数通道（与 glass_lens.hlsl 一致）：
//   bounds.xy=顶左(设备px,底原点), bounds.zw=尺寸; params.y=ppp, params.w=material
//   extra.x=圆角(设备px), extra.y/z=画布宽高(设备px), extra.w=dock
//   quad.y/z=抓屏纹理残差; lightcfg.x=高光模式, z=投影开关, w=展开进度
//   notch.x/y=肩部外扩/高度, notch.z=isNotch; meta2.w=时间

#define MAX_CTL 32

cbuffer U : register(b0) {
    float4 bounds;
    float4 params;
    float4 extra;
    float4 tint;
    float4 quad;
    float4 misc;
    float4 crect[MAX_CTL];
    float4 cprm[MAX_CTL];
    float4 cstyle[MAX_CTL];
    float4 look;
    float4 notch;
    float4 lightcfg;
    float4 meta;
    float4 meta2;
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

static const float3 GLASS_MILK = float3(0.925, 0.940, 0.955);
static const float3 GLASS_SHADE = float3(0.630, 0.680, 0.750);
static const float FLUTE_PERIOD = 15.0; // 逻辑点；设备像素 = FLUTE_PERIOD * ppp

// 岛体圆角矩形 SDF（p 与 body_xy 同为顶原点物理像素）——与 glass_lens.hlsl 逐行一致。
float island_sdf(float2 p, float2 body_xy, float2 body_zw, float2 half_size, float radius) {
    float2 q = abs(p - body_xy - body_zw * 0.5) - half_size + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0.0, 0.0))) - radius;
}

// 多层落影：与 glass_lens.hlsl / glass.hlsl 一致（刘海羽化、胶囊实心）。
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

// 抓屏纹理采样：px 为底原点设备像素（与 glass_lens.hlsl 同款残差修正）。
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
    // glass.vs 的 uv 为底原点；翻到顶原点后与 app 发布的 body 矩形同坐标系。
    float2 p_bottom = i.uv * float2(extra.y, extra.z);
    float2 p = float2(p_bottom.x, extra.z - p_bottom.y);
    float2 body_xy = float2(bounds.x, extra.z - bounds.y - bounds.w);
    float2 body_zw = bounds.zw;
    float radius = extra.x;
    float2 half_size = max(body_zw * 0.5, float2(0.0, 0.0));
    float r = max(min(radius, min(half_size.x, half_size.y)), 0.0);
    float distance = island_sdf(p, body_xy, body_zw, half_size, r);

    // 岛体外：只画投影（收起态 w=0 时自然消失）。
    float thresh = 0.65;
    if (distance > thresh) {
        float shadow = layered_shadow(distance, ppp, shadow_strength(lightcfg.z, lightcfg.w), notch.z > 0.5);
        float sh_aa = max(fwidth(distance), 1.0) * 1.4;
        float edge_fade = smoothstep(thresh, thresh + sh_aa, distance);
        return float4(0, 0, 0, saturate(shadow) * edge_fade);
    }

    float2 size = max(body_zw, float2(1.0, 1.0));
    float2 local = p - body_xy;
    float v = saturate(local.y / size.y);

    // 1) 棱纹几何：一根棱是一段圆柱面，沿 x 的法线驱动折射方向。
    float period = FLUTE_PERIOD * ppp;
    float f = frac(local.x / period);       // 0..1 一根棱内
    float xc = f * 2.0 - 1.0;               // -1..1，棱脊中心 xc=0
    float denom = sqrt(max(1.0 - xc * xc, 0.05));
    float slope = clamp(xc / denom, -3.2, 3.2);
    float3 n = normalize(float3(slope, 0.0, 1.0));

    // 2) 真折射：桌面采样点按棱面法线水平偏移（棱边偏移大、棱脊几乎不偏）；
    //    3 点小核做轻磨砂扩散，避免高对比壁纸在棱里出现锯齿状撕裂。
    float depth = 13.0 * ppp;
    float2 displaced = p + float2(-n.x * depth, 0.0);
    float spread = 2.6 * ppp;
    float3 desktop = sample_px(float2(displaced.x, extra.z - displaced.y)) * 0.5
                   + sample_px(float2(displaced.x - spread, extra.z - displaced.y)) * 0.25
                   + sample_px(float2(displaced.x + spread, extra.z - displaced.y)) * 0.25;
    // 乳白磨砂透光率：壁纸越亮透得越少，保证玻璃整体保持浅色、深墨字始终可读。
    float brightness = dot(desktop, float3(0.2126, 0.7152, 0.0722));
    float transmission = 0.40 - 0.16 * smoothstep(0.25, 0.95, brightness);
    float3 glass = lerp(GLASS_MILK, desktop, transmission);

    // 3) 棱纹明暗：迎光高光在 xc≈-0.56、背光暗带在 xc≈+0.44（与 egui 回退版一致）。
    float hd = (xc + 0.56) / 0.20;
    float ld = (xc - 0.44) / 0.32;
    float hi = exp(-hd * hd);
    float lo = exp(-ld * ld);
    glass *= lerp(1.04, 0.95, v);                      // 顶部略亮、底部略沉
    glass = lerp(glass, GLASS_SHADE, lo * 0.42);       // 背光暗带
    glass = lerp(glass, float3(1.0, 1.0, 1.0), hi * 0.46); // 迎光高光

    // 4) 轮廓厚度：外沿白色亮线 + 内侧轻微压暗。
    float edge = 1.0 - smoothstep(0.0, 2.4 * ppp, -distance);
    glass = lerp(glass, float3(1.0, 1.0, 1.0), edge * 0.35);
    float inner = (1.0 - smoothstep(0.0, 7.0 * ppp, -distance)) * (1.0 - edge);
    glass *= 1.0 - 0.06 * inner;

    glass = saturate(glass);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, distance);
    // 预乘 alpha（blend = ONE, INV_SRC_ALPHA）。
    return float4(glass * alpha, alpha);
}
