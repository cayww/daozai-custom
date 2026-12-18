// lake_ripple.hlsl — 湖面水波（夏季限定）：深青湖水 + 缓慢起伏的波纹与粼粼反光。
// 3 条方向波 + 2 组扩散涟漪求高度场与解析梯度：梯度驱动抓屏采样偏移（水面倒影随波扭动），
// 再叠水体深青渐变、镜面高光与波峰微光。

#include "skin_common.hlsl"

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
    float2 w = float2((q.x - 0.5) * aspect, q.y - 0.5);
    float t = meta2.w * meta2.x;

    // 高度场 h 与解析梯度 g（导数直接解析求，避免 fwidth 的块状噪声）。
    float h = 0.0;
    float2 g = float2(0.0, 0.0);

    float2 d1 = normalize(float2(1.00, 0.22));
    float k1 = 13.0;
    float ph1 = dot(w, d1) * k1 + t * 1.15;
    h += 0.42 * sin(ph1);
    g += d1 * (0.42 * k1 * cos(ph1));

    float2 d2 = normalize(float2(-0.35, 1.00));
    float k2 = 19.0;
    float ph2 = dot(w, d2) * k2 - t * 1.55;
    h += 0.22 * sin(ph2);
    g += d2 * (0.22 * k2 * cos(ph2));

    float2 d3 = normalize(float2(0.80, -0.60));
    float k3 = 31.0;
    float ph3 = dot(w, d3) * k3 + t * 2.10;
    h += 0.10 * sin(ph3);
    g += d3 * (0.10 * k3 * cos(ph3));

    // 两组缓慢漂移的扩散涟漪环。
    float2 c0 = float2(0.50 * sin(t * 0.12), 0.26 * sin(t * 0.17 + 1.0));
    float2 r0 = w - c0;
    float rr0 = length(r0) + 1e-4;
    float env0 = exp(-rr0 * 2.6);
    float rp0 = rr0 * 34.0 - t * 1.9;
    h += 0.16 * sin(rp0) * env0;
    g += (r0 / rr0) * (0.16 * 34.0 * cos(rp0) * env0);

    float2 c1 = float2(-0.55 * sin(t * 0.09 + 0.7), -0.22 + 0.16 * cos(t * 0.13));
    float2 r1 = w - c1;
    float rr1 = length(r1) + 1e-4;
    float env1 = exp(-rr1 * 2.9);
    float rp1 = rr1 * 41.0 - t * 2.3 + 0.8;
    h += 0.11 * sin(rp1) * env1;
    g += (r1 / rr1) * (0.11 * 41.0 * cos(rp1) * env1);

    // 倒影：沿波面梯度偏移抓屏采样，再轻度 3x3 柔化（水面不是镜面）。
    float3 desk = sample_soft(p + g * (1.15 * ppp), 2.0 * ppp);

    // 水体：深青 → 青 → 亮青，按波高分层；倒影带一点青蓝色偏。
    float depthT = saturate(0.5 + 0.5 * h);
    float3 deep = float3(0.012, 0.072, 0.125);
    float3 mid = float3(0.028, 0.200, 0.290);
    float3 high = float3(0.170, 0.520, 0.640);
    float3 water = lerp(deep, mid, depthT);
    water = lerp(water, high, smoothstep(0.55, 0.95, depthT) * 0.35);
    float3 refl = desk * float3(0.60, 0.78, 0.90);
    float fres = 0.30 + 0.14 * saturate(1.0 - depthT);
    float3 col = lerp(water, refl, fres);

    // 镜面高光（假光源左上偏前）+ 波峰微光。
    float3 lightDir = normalize(float3(-0.35, 0.60, 0.72));
    float3 n = normalize(float3(g * 0.055, 1.0));
    float spec = pow(saturate(dot(n, lightDir)), 42.0);
    col += float3(0.86, 0.96, 1.0) * spec * 0.95;
    float caust = pow(saturate(1.0 - abs(h) * 1.05), 10.0) * 0.22;
    col += float3(0.26, 0.60, 0.66) * caust;

    // 边缘亮线（水沿反光）+ 内侧压暗 + 上亮下沉。
    float edge = 1.0 - smoothstep(0.0, 2.2 * ppp, -d);
    col = lerp(col, float3(0.80, 0.95, 1.0), edge * 0.32);
    float inner = (1.0 - smoothstep(0.0, 10.0 * ppp, -d)) * (1.0 - edge);
    col *= 1.0 - 0.26 * inner;
    col *= lerp(0.86, 1.04, saturate(q.y));

    col = saturate(col);
    float dth = (hash21(p) - 0.5) * (1.7 / 255.0);
    col += float3(dth, dth, dth);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, d);
    return float4(col * alpha, alpha);
}
