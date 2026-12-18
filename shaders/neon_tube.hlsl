// neon_tube.hlsl — 霓虹灯管：黑玻璃底 + 沿岛体轮廓的发光霓虹描边（青→品红→紫渐变）+ 泛光。
// 泛光全部在像素着色器里做：细亮的管芯 + 近场辉光 + 宽幅 bloom，外加岛体外一圈预乘辉光。

#include "skin_common.hlsl"

static const float3 NEON_CYAN    = float3(0.10, 0.86, 1.00);
static const float3 NEON_MAGENTA = float3(1.00, 0.20, 0.82);
static const float3 NEON_VIOLET  = float3(0.55, 0.28, 1.00);

float4 fs(VSOut i) : SV_TARGET {
    float ppp = max(params.y, 0.01);
    float2 tex = float2(extra.y, extra.z);
    float2 p = i.uv * tex;                                   // 底原点设备 px
    float2 half_size = max(bounds.zw * 0.5, float2(2.0, 2.0));
    float2 local = p - bounds.xy - bounds.zw * 0.5;
    float radius = max(min(extra.x, min(half_size.x, half_size.y)), 0.0);
    float d = island_sdf(local, half_size, radius);

    float2 size = max(bounds.zw, float2(1.0, 1.0));
    float2 q = local / size + 0.5;                           // 0..1，y 向上
    float t = meta2.w * meta2.x;
    // 霓虹配色随轮廓位置缓慢流动：青 ↔ 品红，再掺一点紫罗兰。
    float m1 = 0.5 + 0.5 * sin(q.x * 3.6 + q.y * 1.8 + t * 0.45);
    float m2 = 0.5 + 0.5 * sin(q.x * 5.4 - q.y * 2.6 + t * 0.30 + 1.7);
    float3 neon = lerp(NEON_CYAN, NEON_MAGENTA, m1);
    neon = lerp(neon, NEON_VIOLET, m2 * 0.45);

    if (d > 0.65) {
        // 岛体外：落影 + 一圈向外扩散的霓虹辉光（预乘 alpha，叠在桌面上）。
        float4 sh = island_outside(d, ppp);
        float ga = exp(-d / (12.0 * ppp)) * 0.34;
        float oa = saturate(sh.a + ga);
        return float4(neon * ga, oa);
    }

    // 黑玻璃底：近黑深蓝 + 轻微上亮下沉 + 轮廓内侧的环境泛光。
    float3 col = float3(0.014, 0.014, 0.030) + float3(0.012, 0.012, 0.032) * saturate(q.y);
    float pulse = 0.86 + 0.14 * sin(t * 1.8 + q.x * 2.0 + q.y * 0.8);
    float ambient = exp(-max(-d, 0.0) / (17.0 * ppp));
    col += neon * ambient * 0.16 * pulse;

    // 主灯管：贴着轮廓内缩 5.5 逻辑点，管芯细亮、近场辉光、宽幅 bloom。
    float td = abs(d + 5.5 * ppp);
    float core = 1.0 - smoothstep(0.55 * ppp, 1.20 * ppp, td);
    float glow = exp(-td / (3.0 * ppp));
    float bloom = exp(-td / (9.5 * ppp));
    col += neon * (glow * 0.55 + bloom * 0.20) * pulse;
    col += lerp(neon, float3(1.0, 1.0, 1.0), 0.78) * core * 1.30 * pulse;

    // 第二圈细灯管：再内缩 12 逻辑点，亮度低一些，做层次。
    float td2 = abs(d + 12.0 * ppp);
    float core2 = 1.0 - smoothstep(0.0, 0.85 * ppp, td2);
    float glow2 = exp(-td2 / (3.6 * ppp));
    col += neon * (glow2 * 0.32 + core2 * 0.42) * 0.62 * pulse;

    // 极细的轮廓亮线压住边缘，避免黑底和桌面之间出现硬切。
    float er = 1.0 - smoothstep(0.0, 1.6 * ppp, -d);
    col = lerp(col, neon * 0.85 + float3(0.15, 0.15, 0.15), er * 0.30);

    col = saturate(col);
    float dth = (hash21(p) - 0.5) * (1.7 / 255.0);
    col += float3(dth, dth, dth);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, d);
    return float4(col * alpha, alpha);
}
