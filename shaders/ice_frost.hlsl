// ice_frost.hlsl — 冰晶霜花（冬季限定）：冰蓝乳白磨砂玻璃，边缘爬满冰晶裂纹与细碎霜花。
// 多层 Voronoi 裂纹（大晶格 + 细霜花）+ fbm 霜雾，边缘霜重、中心薄；桌面只轻微透出（保持浅色底深墨字可读）。
// 动态（meta2.x=1 时）：霜雾/冷色流缓慢漂移、边缘霜带呼吸、晶脉宽窄与明暗起伏、裂纹冷光带游走、
// 一道柔光斜扫过冰面、圆形闪点明灭、飘雪冰尘缓缓平移。

#include "skin_common.hlsl"

// 二维 Voronoi：返回 (最近距离, 次近距离)，单位与输入 cell 坐标系一致。
float2 voronoi(float2 x) {
    float2 n = floor(x);
    float2 f = frac(x);
    float f1 = 8.0;
    float f2 = 8.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            float2 g = float2((float)i, (float)j);
            float2 o = hash22(n + g);
            float2 r = g + o - f;
            float dd = dot(r, r);
            if (dd < f1) { f2 = f1; f1 = dd; }
            else if (dd < f2) { f2 = dd; }
        }
    }
    return float2(sqrt(f1), sqrt(f2));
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
    float inner_d = max(-d, 0.0);
    float t = meta2.w * meta2.x;                             // 动效关闭时 t=0 → 静止

    // 霜雾：边缘浓、中心薄；fbm 给霜花自然的疏密起伏，并随时间明显漂移。
    float breathe = 0.5 + 0.5 * sin(t * 0.55 + local.x / (110.0 * ppp) + local.y / (160.0 * ppp));
    float frost_drift = 13.0 + 5.5 * breathe;                // 霜带厚度呼吸 ±5.5 逻辑点
    float rim = exp(-inner_d / (frost_drift * ppp));
    float cloud = fbm3(local / (42.0 * ppp) + 7.3 + float2(t * 0.14, -t * 0.09));
    float cloud2 = fbm3(local / (58.0 * ppp) + 2.6 + float2(-t * 0.085, t * 0.12));
    float frost = saturate(rim * 1.08 + 0.18 + 0.34 * cloud);

    // 冰晶裂纹：大晶格（约 46 逻辑点）+ 细霜花（约 13 逻辑点），用随时间漂移的 fbm 做域扭曲。
    float2 warp = float2(
        fbm3(local / (58.0 * ppp) + 1.7 + float2(t * 0.07, 0.0)),
        fbm3(local / (58.0 * ppp) + 9.2 + float2(0.0, -t * 0.06))) - 0.5;
    float2 big = voronoi(local / (46.0 * ppp) + warp * 1.1);
    // 晶脉宽度缓慢呼吸 + 沿线起伏，看起来像冰晶在缓慢生长/呼吸。
    float vein = 0.075 + 0.040 * sin(t * 0.70 + big.x * 6.0 + big.y * 4.0);
    float cracks = 1.0 - smoothstep(0.0, vein, big.y - big.x);
    float2 fine = voronoi(local / (13.0 * ppp) + warp * 2.4);
    float needle_w = 0.24 + 0.08 * sin(t * 0.90 + fine.x * 8.0);
    float needles = 1.0 - smoothstep(0.0, needle_w, fine.y - fine.x);

    // 底板玻璃：沿边缘法线方向轻折射 + 3x3 柔化，保持乳白冰蓝（只透约两成桌面）。
    float2 outward = normalize(local + float2(1e-5, 1e-5));
    float bevel = exp(-inner_d / (9.0 * ppp));
    float3 desk = sample_soft(p + outward * (bevel * 6.0 * ppp), 3.0 * ppp);
    float bright = dot(desk, float3(0.2126, 0.7152, 0.0722));
    float trans = 0.21 - 0.12 * smoothstep(0.30, 0.95, bright);

    float3 iceTop = float3(0.905, 0.950, 0.992);
    float3 iceBot = float3(0.760, 0.860, 0.952);
    float3 col = lerp(iceBot, iceTop, saturate(q.y));
    col = lerp(col, desk, trans);

    // 冷色冰流：一片淡蓝冷雾缓慢流过冰面，给动态一个明显的「流动」底。
    col = lerp(col, float3(0.70, 0.86, 1.0), cloud2 * 0.14);

    // 裂纹与霜花：亮白冰晶线 + 柔和霜雾，越靠边越密越亮；裂纹冷光带缓慢游走（明暗起伏更明显）。
    float gp = t * 0.95 + (local.x * 0.75 - local.y) / (70.0 * ppp);
    float glint = 0.52 + 0.48 * sin(gp) * (0.70 + 0.30 * sin(gp * 0.41 + 1.7));
    float crackAmt = cracks * (0.32 + 0.68 * rim) * glint;
    col = lerp(col, float3(0.985, 0.996, 1.0), saturate(crackAmt) * 0.68);
    float glint_fine = 0.55 + 0.45 * glint;
    col = lerp(col, float3(0.965, 0.985, 1.0), needles * frost * 0.38 * glint_fine);
    col = lerp(col, float3(0.88, 0.94, 0.99), (1.0 - cracks) * frost * 0.16);

    // 柔光斜扫：一道宽高光缓缓划过冰面（像光线在冰晶上移动），每 ~9.5 秒扫过一次。
    float sweep_x = q.x * 0.78 + (1.0 - q.y) * 0.38;
    float sweep_pos = frac(t * 0.105) * 1.9 - 0.35;
    float sweep = exp(-pow((sweep_x - sweep_pos) / 0.15, 2.0));
    col = lerp(col, float3(1.0, 1.0, 1.0), sweep * 0.20);

    // 细碎霜点：每个晶格内取随机中心画一个小圆点并随机相位闪烁。
    // （以前用 floor(local/(4*ppp)) 做整格判定，亮格是 4x4 的实心小方块，已废弃。）
    float2 cell_p = local / (7.5 * ppp) + 3.1;
    float2 cell = floor(cell_p);
    float2 f = frac(cell_p) - 0.5;
    float2 rnd = hash22(cell);
    float2 dot_pos = (rnd - 0.5) * 0.56;
    float dd = length(f - dot_pos);
    float dot_r = lerp(0.070, 0.135, rnd.x);
    float dot_shape = 1.0 - smoothstep(dot_r * 0.30, dot_r, dd);
    float tw = 0.5 + 0.5 * sin(t * (1.05 + rnd.x * 1.65) + rnd.y * 6.2831);
    tw = tw * tw * tw;
    float gate = smoothstep(0.58, 0.90, rnd.y);
    float sp = dot_shape * gate * tw * (0.35 + 0.65 * frost);
    col += float3(0.86, 0.95, 1.0) * sp * 0.80;

    // 飘雪冰尘：整层晶格随风缓慢平移，每个晶格里有一颗小亮点随机闪烁；
    // 位置随时间移动，让「有东西在飘」比单纯的原地闪烁更明显。
    float2 dust_p = local / (10.0 * ppp) + float2(t * 0.22, -t * 0.14) + 5.7;
    float2 dcell = floor(dust_p);
    float2 df = frac(dust_p) - 0.5;
    float2 drnd = hash22(dcell + 17.0);
    float2 dpos = (drnd - 0.5) * 0.52;
    float ddist = length(df - dpos);
    float dr = lerp(0.060, 0.120, drnd.x);
    float dshape = 1.0 - smoothstep(dr * 0.30, dr, ddist);
    float dtw = 0.5 + 0.5 * sin(t * (1.30 + drnd.x * 1.90) + drnd.y * 6.2831);
    dtw = dtw * dtw;
    float dgate = smoothstep(0.32, 0.72, drnd.y) * (0.35 + 0.65 * frost);
    col += float3(0.80, 0.93, 1.0) * dshape * dtw * dgate * 0.85;

    // 上亮下沉 + 顶部柔光带 + 边缘白霜亮线 + 内侧轻压暗。
    col *= lerp(0.945, 1.035, saturate(q.y));
    float sheen = exp(-pow((q.y - 0.84) / 0.12, 2.0)) * 0.55;
    col = lerp(col, float3(1.0, 1.0, 1.0), sheen * 0.22);
    float edge = 1.0 - smoothstep(0.0, 2.0 * ppp, -d);
    col = lerp(col, float3(1.0, 1.0, 1.0), edge * 0.55);
    float inner = (1.0 - smoothstep(0.0, 10.0 * ppp, -d)) * (1.0 - edge);
    col *= 1.0 - 0.11 * inner;

    col = saturate(col);
    float dth = (hash21(p) - 0.5) * (1.7 / 255.0);
    col += float3(dth, dth, dth);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, d);
    return float4(col * alpha, alpha);
}
