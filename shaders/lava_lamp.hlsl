// lava_lamp.hlsl — 熔岩灯：暗红玻璃里几团暖色蜡块缓慢融合、分离。
// 复用 glass.hlsl 的 sdf_union3（梯度感知 smooth-union）把 5 个圆团融成有机蜡块，
// 颜色按「深红边 → 橙 → 亮黄芯」的热度渐变；再加玻璃灯罩高光/边缘亮线与极淡桌面折射。

#include "skin_common.hlsl"

// 梯度感知 smooth-union（与 glass.hlsl::sdf_union3 逐行一致）。
float3 sdf_union3(float3 a, float3 b, float k) {
    float2 ga = normalize(a.yz + float2(1e-6, 1e-6));
    float2 gb = normalize(b.yz + float2(1e-6, 1e-6));
    float kEff = k * saturate(0.5 - 0.5 * dot(ga, gb)) + 1e-4;
    float h = saturate(0.5 + 0.5 * (b.x - a.x) / kEff);
    float d = lerp(b.x, a.x, h) - kEff * h * (1.0 - h);
    float2 g = normalize(lerp(b.yz, a.yz, h) + float2(1e-6, 1e-6));
    return float3(d, g);
}

// 蜡团基元：(距离, 从圆心指向外的梯度方向)。
float3 wax(float2 p, float2 c, float r) {
    float2 v = p - c;
    return float3(length(v) - r, v + float2(1e-6, 1e-6));
}

// 暖色团块场：p 为「高度归一化」坐标（岛体高度 = 1，x 已按宽高比展开，y 向上）。
// 5 个团块走不同频率/相位的慢速李萨如轨迹，时而靠拢融合、时而分开；`ax` 把 x 轨迹按岛体宽窄收放。
float3 blob_field(float2 p, float t, float ax) {
    float a = t * 0.16;
    float3 u = wax(p, float2( 0.62 * ax * sin(a * 0.60 + 0.4),  0.10 * cos(a * 0.75) + 0.08 * sin(a * 1.30)), 0.150);
    u = sdf_union3(u, wax(p, float2( 0.02 * ax + 0.22 * ax * sin(a * 0.50 + 1.1),  0.20 * sin(a * 0.65 + 0.3)), 0.115), 0.130);
    u = sdf_union3(u, wax(p, float2(-0.72 * ax * sin(a * 0.45 + 2.2), -0.16 + 0.10 * cos(a * 0.80 + 1.0)), 0.100), 0.110);
    u = sdf_union3(u, wax(p, float2( 0.36 * ax * sin(a * 0.90 + 0.7), -0.24 + 0.08 * sin(a * 0.70)), 0.075), 0.095);
    u = sdf_union3(u, wax(p, float2(-0.40 * ax * sin(a * 0.70 + 1.7),  0.27 + 0.06 * cos(a * 0.90)), 0.065), 0.085);
    return u;
}

static const float3 LAVA_BG_TOP = float3(0.085, 0.032, 0.060);
static const float3 LAVA_BG_BOT = float3(0.038, 0.014, 0.030);
static const float3 LAVA_DEEP  = float3(0.52, 0.060, 0.095);
static const float3 LAVA_MID   = float3(1.00, 0.340, 0.085);
static const float3 LAVA_HOT   = float3(1.00, 0.800, 0.360);

float4 fs(VSOut i) : SV_TARGET {
    float ppp = max(params.y, 0.01);
    float2 tex = float2(extra.y, extra.z);
    float2 p = i.uv * tex;                                   // 底原点设备 px
    float2 half_size = max(bounds.zw * 0.5, float2(2.0, 2.0));
    float2 local = p - bounds.xy - bounds.zw * 0.5;
    float radius = max(min(extra.x, min(half_size.x, half_size.y)), 0.0);
    float d = island_sdf(local, half_size, radius);

    if (d > 0.65) { return island_outside(d, ppp); }

    float2 size = max(bounds.zw, float2(1.0, 1.0));
    float2 q = local / size + 0.5;                           // 0..1，y 向上
    float aspect = size.x / size.y;
    float ax = clamp(aspect * 0.5, 0.35, 1.55);
    float2 bp = float2((q.x - 0.5) * aspect, q.y - 0.5);
    float t = meta2.w * meta2.x;

    float3 field = blob_field(bp, t, ax);
    float bd = field.x;                                      // <0 在蜡块内
    float2 grad = field.yz;

    // 背景：深红棕渐变 + 蜡块周围的暖色溢光 + 轻微暗角。
    float3 bg = lerp(LAVA_BG_BOT, LAVA_BG_TOP, saturate(q.y));
    float halo = exp(-max(bd, 0.0) * 9.0);
    bg += float3(0.22, 0.070, 0.045) * halo * 0.55;
    float2 vc = q - 0.5;
    bg *= 1.0 - 0.45 * dot(vc, vc);

    // 蜡块本体：热度渐变 + 边缘立体感 + 左上假光源明暗 + 高光点。
    float inside = 1.0 - smoothstep(-0.030, 0.012, bd);
    float core = 1.0 - smoothstep(-0.115, -0.015, bd);
    float3 waxCol = lerp(LAVA_DEEP, LAVA_MID, 1.0 - smoothstep(-0.040, 0.015, bd));
    waxCol = lerp(waxCol, LAVA_HOT, core * 0.80);
    float rim = smoothstep(-0.045, -0.004, bd) * inside;     // 蜡块边缘一圈略深，像有厚度
    waxCol *= 1.0 - 0.32 * rim;
    float lit = saturate(0.5 + 0.62 * dot(grad, normalize(float2(-0.42, 0.68))));
    waxCol *= 0.72 + 0.42 * lit;
    float spec = pow(saturate(dot(grad, normalize(float2(-0.42, 0.68)))), 10.0) * inside;
    waxCol += LAVA_HOT * spec * 0.30;

    float3 col = lerp(bg, waxCol, inside);

    // 玻璃灯罩：整块轻微透出桌面（沿蜡块梯度偏折一点点）+ 顶部柔光带 + 边缘亮线 + 内侧压暗。
    float3 desk = sample_px(p + grad * (4.0 * ppp));
    col = lerp(col, col * 0.86 + desk * 0.14, 0.32);

    float sheen = exp(-pow((q.y - 0.86) / 0.11, 2.0)) * (0.55 + 0.45 * saturate(1.0 - abs(q.x - 0.5) * 1.4));
    col += float3(1.0, 0.80, 0.62) * sheen * 0.085;

    float edge = 1.0 - smoothstep(0.0, 2.2 * ppp, -d);
    col = lerp(col, float3(1.0, 0.86, 0.72), edge * 0.30);
    float inner = (1.0 - smoothstep(0.0, 9.0 * ppp, -d)) * (1.0 - edge);
    col *= 1.0 - 0.30 * inner;

    col = saturate(col);
    float dth = (hash21(p) - 0.5) * (1.7 / 255.0);
    col += float3(dth, dth, dth);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, d);
    return float4(col * alpha, alpha);
}
