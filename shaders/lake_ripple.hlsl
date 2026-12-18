// lake_ripple.hlsl — 湖面水波（夏季限定）：深青湖水 + 缓慢起伏的波纹与粼粼反光。
// 3 条方向涌浪（振幅缓慢渐强渐弱）+ 2 组扩散波包（周期性鼓起→扩散→消散）+
// 鼠标点击空白处落水的涟漪（最多 4 滴，从点击点扩散并衰减）。高度场与解析梯度驱动
// 抓屏采样偏移（水面倒影随波扭动），再叠水体深青渐变、镜面高光与波峰微光。

#include "skin_common.hlsl"

// 单个环形波包对高度/梯度的贡献（解析导数）。
// rv：像素→波源的方向向量；rr：距离；u = rr - front；k：波数；amp：整体强度。
void ring_wave(float2 rv, float rr, float u, float sigma, float k, float amp,
               inout float h, inout float2 g) {
    float packet = exp(-(u * u) / (sigma * sigma));
    float cs = cos(u * k);
    float sn = sin(u * k);
    h += cs * packet * amp;
    // d/dr [cos(u k) * exp(-u²/σ²)] = -k sin(u k) * packet - 2u/σ² * cos(u k) * packet
    g += (rv / max(rr, 1e-4)) * amp * packet * (-sn * k - cs * (2.0 * u / (sigma * sigma)));
}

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
    float sy = max(size.y / ppp, 1.0);                        // 岛体高度（逻辑点）

    // 高度场 h 与解析梯度 g（导数直接解析求，避免 fwidth 的块状噪声）。
    float h = 0.0;
    float2 g = float2(0.0, 0.0);

    // 三条方向涌浪：各自带慢速包络，有起有伏（渐强渐弱），不再恒定等幅。
    float2 d1 = normalize(float2(1.00, 0.22));
    float k1 = 13.0;
    float a1 = 0.42 * (0.60 + 0.40 * sin(t * 0.47 + 0.3));
    float ph1 = dot(w, d1) * k1 + t * 1.15;
    h += a1 * sin(ph1);
    g += d1 * (a1 * k1 * cos(ph1));

    float2 d2 = normalize(float2(-0.35, 1.00));
    float k2 = 19.0;
    float a2 = 0.22 * (0.55 + 0.45 * sin(t * 0.33 + 2.1));
    float ph2 = dot(w, d2) * k2 - t * 1.55;
    h += a2 * sin(ph2);
    g += d2 * (a2 * k2 * cos(ph2));

    float2 d3 = normalize(float2(0.80, -0.60));
    float k3 = 31.0;
    float a3 = 0.10 * (0.50 + 0.50 * sin(t * 0.61 + 4.4));
    float ph3 = dot(w, d3) * k3 + t * 2.10;
    h += a3 * sin(ph3);
    g += d3 * (a3 * k3 * cos(ph3));

    // 环境涟漪：漂移波源周期性释放一圈波包——落水后快速渐强 → 扩散拉开 → 指数渐弱消散，
    // 不再是永远存在的等幅圆环。两组源周期/相位错开。
    {
        float cyc = 4.6;
        float age = frac(t / cyc + 0.17) * cyc;
        float2 c = float2(0.50 * sin(t * 0.12), 0.26 * sin(t * 0.17 + 1.0));
        float2 rv = w - c;
        float rr = length(rv);
        float front = age * 0.42;
        float sigma = 0.050 + 0.052 * age;
        float env = (1.0 - exp(-age * 4.6)) * exp(-age * 0.82);
        ring_wave(rv, rr, rr - front, sigma, 74.0, 0.24 * env, h, g);
    }
    {
        float cyc = 5.8;
        float age = frac(t / cyc + 0.63) * cyc;
        float2 c = float2(-0.55 * sin(t * 0.09 + 0.7), -0.22 + 0.16 * cos(t * 0.13));
        float2 rv = w - c;
        float rr = length(rv);
        float front = age * 0.38;
        float sigma = 0.048 + 0.048 * age;
        float env = (1.0 - exp(-age * 4.2)) * exp(-age * 0.78);
        ring_wave(rv, rr, rr - front, sigma, 82.0, 0.19 * env, h, g);
    }

    // 鼠标点击空白处落水：最多 4 个槽位（runtime 把 misc/meta/look/tint 复用成
    // [点击点x, 点击点y(局部逻辑点, y 向上), 落下时刻, 强度]）。每个槽位独立扩散与衰减，
    // 主波前向外扩散、波包随时间变宽（色散），并带一个短暂上鼓的落水中心。
    float4 drops[4] = { misc, meta, look, tint };
    for (int di = 0; di < 4; di++) {
        float4 dp = drops[di];
        float age = t - dp.z;
        if (dp.w > 0.001 && age > 0.0 && age < 3.4) {
            float2 cw = dp.xy / sy;
            float2 rv = w - cw;
            float rr = length(rv);
            float front = age * 0.52;
            float sigma = 0.030 + 0.042 * age;
            // 落水瞬间快速渐强，之后能量耗散渐弱（1/(1+age) 让尾波拖得自然）。
            float env = (1.0 - exp(-age * 16.0)) * exp(-age * 1.55) / (1.0 + age * 0.9);
            ring_wave(rv, rr, rr - front, sigma, 92.0, dp.w * 0.85 * env, h, g);
            // 落水中心的小水花：短暂鼓起再回落。
            float splash = exp(-rr * 16.0) * (1.0 - exp(-age * 26.0)) * exp(-age * 5.2);
            h += sin(age * 17.0) * splash * 0.34 * dp.w;
            g += (rv / max(rr, 1e-4)) * splash * 0.34 * dp.w * 16.0 * sin(age * 17.0 + 0.6);
        }
    }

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
