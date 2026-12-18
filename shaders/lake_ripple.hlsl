// lake_ripple.hlsl — 湖面水波（夏季限定）：深青湖水 + 被风成片吹起的波纹与粼粼反光。
// 风向涌浪（多组不同波长/方向/相速的解析波，叠加成不规则起伏）+ fbm 阵风包络（阵风扫过处
// 涟漪成片增强、间歇变弱，像风吹水面）+ 鼠标点击空白处落水的涟漪（最多 4 滴，从点击点扩散并衰减）。
// 高度场与解析梯度驱动抓屏采样偏移（水面倒影随波扭动，偏移处做 RGB 三点色散），
// 再叠水体深青渐变、镜面高光、波峰亮脊与波峰微光。
// 注意：环境里不再放圆形扩散波包——圆形涟漪只来自点击落水，避免没点的地方也出现涟漪。

#include "skin_common.hlsl"

// 非线性破碎（白沫/白冠）阈值。
// h 是归一化视觉高度（单位=岛体高度），g = ∂h/∂w 是归一化坡度；用视觉垂向尺度 V≈1/12
// 换算成有效表面坡度 s = |g| * V（sin/cos 单波的有效坡度≈ak，深水 Stokes 极限约 0.44）。
// 实测当前风浪有效坡度：p50≈0.22、p90≈0.51、p99≈0.80、最大≈1.24。
// 取 0.70 作为触发坡度（配合波峰高位 + 阵风/细风纹打散）：平均可见白沫约 1%，
// 阵风峰值帧约 2.6% —— 很轻的波峰白沫；若取 0.44 覆盖率会到 5%+，整片发白。
// 点击波包不参与白沫（保持点击涟漪干净），只按风浪场计算。
static const float BREAK_VSCALE = 0.083;
static const float BREAK_SLOPE = 0.70;

// 单个环形波包对高度/梯度的贡献（解析导数），仅用于点击落水。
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

// 三点色散倒影取样：R/G/B 沿波面梯度方向分别向两侧偏移（蓝光折射更强、红光更弱），
// 中间 G 用 3x3 柔化结果，两侧单点取样再与柔化结果混合，避免纯单点采样太噪。
// px：抓屏设备像素位置；along：单位方向；disp：色散像素偏移量；soft：柔化半径。
float3 sample_disp3(float2 px, float2 along, float disp, float soft) {
    float3 base = sample_soft(px, soft);
    float3 side_r = sample_px(px + along * disp);
    float3 side_b = sample_px(px - along * disp);
    return float3(lerp(base.r, side_r.r, 0.78), base.g, lerp(base.b, side_b.b, 0.78));
}

// 沿风向旋转一个小角度，得到相邻/交叉的波向（角度单位弧度）。
float2 wind_rot(float2 wind, float ang) {
    float s = sin(ang);
    float c = cos(ang);
    return normalize(float2(wind.x * c - wind.y * s, wind.x * s + wind.y * c));
}

// 方向波：amp * sin(dot(w,dir)*k - c*k*t + phase0)，解析梯度 = dir * amp * k * cos(...)。
void dir_wave(float2 w, float2 dir, float k, float c, float amp, float phase0, float t,
              inout float h, inout float2 g) {
    float ph = dot(w, dir) * k - t * c * k + phase0;
    float s = sin(ph);
    float co = cos(ph);
    h += amp * s;
    g += dir * (amp * k * co);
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

    // 风：主风向（略向右上），阵风（gale）是沿风向成片移动的 fbm 团块，扫过处局部涟漪增强。
    float2 wind = normalize(float2(0.94, 0.34));
    float2 gp = float2(w.x * 1.55 - t * 0.17, w.y * 2.45 - t * 0.07);
    float gust = fbm3(gp * 1.25 + 2.6);                       // 成片阵风，范围约 0.2..0.8
    float gust2 = fbm3(gp * 2.85 + 11.3);                     // 细碎风纹
    float gale = smoothstep(0.30, 0.72, gust);                // 0..1 阵风强度
    float gain = 0.42 + 0.95 * gale;                          // 阵风区波幅约 3 倍于平静区
    float chop = 0.55 + 0.45 * gust2;

    // 多组不同波长/方向的波叠加成不规则水面（不再是三条整齐正弦）：
    // 主涌浪保持一点底噪，短波主要在阵风区被吹起（猫爪风，cat's paw）。
    dir_wave(w, wind_rot(wind, 0.00), 10.5, 0.30, 0.34 * (0.62 + 0.38 * gust), 0.0, t, h, g);
    dir_wave(w, wind_rot(wind, 0.22), 14.0, 0.38, 0.23 * gain, 1.7, t, h, g);
    dir_wave(w, wind_rot(wind, -0.20), 19.0, 0.48, 0.14 * gain, 4.1, t, h, g);
    dir_wave(w, wind_rot(wind, 0.48), 27.0, 0.66, 0.085 * gain * chop, 2.9, t, h, g);
    dir_wave(w, wind_rot(wind, 0.06), 37.0, 0.86, 0.052 * gain * chop, 5.3, t, h, g);
    dir_wave(w, wind_rot(wind, -0.42), 51.0, 1.08, 0.032 * gain * (0.5 + 0.5 * gust2), 0.8, t, h, g);
    // 一条横风交叉浪，打破纯单向的平行感。
    dir_wave(w, wind_rot(wind, 1.35), 16.0, 0.40, 0.055 * (0.55 + 0.45 * gust), 2.2, t, h, g);

    // 非线性破碎（很轻的波峰白沫）：只按风浪场判定——有效坡度超过阈值、位于波峰中高段、
    // 且处在阵风/细风纹里，避免平静处与整条浪脊均匀发白。
    float steep_wind = length(g) * BREAK_VSCALE;
    float crest_wind = smoothstep(0.12, 0.38, h) * (1.0 - smoothstep(0.50, 0.85, h));
    float break_over = smoothstep(BREAK_SLOPE * 0.85, BREAK_SLOPE * 1.15, steep_wind);
    float foam = break_over * crest_wind * (0.60 + 0.40 * gale) * (0.55 + 0.45 * chop);

    // 鼠标点击空白处落水：最多 4 个槽位（runtime 把 misc/meta/look/tint 复用成
    // [点击点x, 点击点y(局部逻辑点, y 向上), 落下时刻, 强度]）。
    // 按线性波叠加：点击只是往原有风浪上再加一个向外扩散的径向波包 + 落点凹坑，
    // 不去「压平」风浪、也不需要让风浪再恢复——
    //   · 与风浪同相的地方叠加变高（带着一起动）；
    //   · 与风浪反相的地方自然抵消（浪脊被点击波谷切断/打散）；
    //   · 风浪本身照常继续传播；点击波包随时间扩散并耗散，能量自然减少。
    // 点击幅度大于风浪时以点击波纹为主，较小时只是轻微扰动，纯由叠加关系决定。
    float hd = 0.0;
    float2 gd = float2(0.0, 0.0);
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
            ring_wave(rv, rr, rr - front, sigma, 92.0, dp.w * 1.05 * env, hd, gd);
            // 落点凹坑：负向位移为主 + 衰减振荡（先压下去再回弹成水花），
            // 凹坑与原本风浪反相处同样会加深局部抵消。
            float pit = exp(-rr * 18.0) * (1.0 - exp(-age * 30.0)) * exp(-age * 4.6);
            float pitAmp = dp.w * pit;
            hd += (0.26 * sin(age * 19.0) - 0.62) * pitAmp;
            gd += (rv / max(rr, 1e-4)) * pitAmp * 18.0 * (0.62 - 0.26 * sin(age * 19.0));
        }
    }
    // 线性叠加：风浪照常行进，点击波包叠加其上形成局部加强/抵消，不再人为压制后「恢复」。
    h += hd;
    g += gd;

    // 倒影：沿波面梯度偏移抓屏采样，偏移处做 RGB 三点色散（波面倾斜越大色散越明显），
    // G 通道保留 3x3 柔化（水面不是镜面）。
    float2 refr = g * (1.15 * ppp);
    float glen = length(g);
    float2 along = glen > 1e-4 ? (g / glen) : float2(0.0, 0.0);
    float disp = 1.8 * ppp * saturate(glen * 0.22);
    float3 desk = sample_disp3(p + refr, along, disp, 2.0 * ppp);

    // 水体：深青 → 青 → 亮青，按波高分层；倒影带一点青蓝色偏；阵风区略提亮。
    float depthT = saturate(0.5 + 0.5 * h);
    float3 deep = float3(0.012, 0.072, 0.125);
    float3 mid = float3(0.028, 0.200, 0.290);
    float3 high = float3(0.170, 0.520, 0.640);
    float3 water = lerp(deep, mid, depthT);
    water = lerp(water, high, smoothstep(0.55, 0.95, depthT) * 0.35 + gale * 0.08);
    float3 refl = desk * float3(0.60, 0.78, 0.90);
    float fres = 0.30 + 0.14 * saturate(1.0 - depthT);
    float3 col = lerp(water, refl, fres);

    // 镜面高光（假光源左上偏前）+ 波峰微光。
    float3 lightDir = normalize(float3(-0.35, 0.60, 0.72));
    float3 n = normalize(float3(g * 0.055, 1.0));
    float spec = pow(saturate(dot(n, lightDir)), 42.0);
    col += float3(0.86, 0.96, 1.0) * spec * 0.95;
    // 波峰亮脊：波面抬升到中高段的窄带提亮（浪尖形成一道偏冷的水光，阵风区更明显；
    // 点击涟漪的波峰也会被带亮）。只取中段，不整片发白。
    float crest = smoothstep(0.10, 0.38, h) * (1.0 - smoothstep(0.38, 0.78, h));
    col += float3(0.30, 0.54, 0.70) * crest * (0.30 + 0.26 * gale) * (0.55 + 0.45 * chop);
    float caust = pow(saturate(1.0 - abs(h) * 1.05), 10.0) * 0.22;
    col += float3(0.26, 0.60, 0.66) * caust;

    // 边缘亮线（水沿反光）+ 内侧压暗 + 上亮下沉。
    float edge = 1.0 - smoothstep(0.0, 2.2 * ppp, -d);
    col = lerp(col, float3(0.80, 0.95, 1.0), edge * 0.32);
    float inner = (1.0 - smoothstep(0.0, 10.0 * ppp, -d)) * (1.0 - edge);
    col *= 1.0 - 0.26 * inner;
    col *= lerp(0.86, 1.04, saturate(q.y));

    // 白沫：在高亮和边缘处理之后混入，用高频 fbm 打散成细碎喷沫（只占波峰极陡的一小撮）。
    float foam_tex = fbm3(local / (5.0 * ppp) + float2(t * 0.45, -t * 0.30) + 19.0);
    float foam_mask = saturate(foam * (0.55 + 0.75 * foam_tex));
    col = lerp(col, float3(0.88, 0.96, 1.0), foam_mask * 0.72);

    // 调试通道（runtime 由环境变量 DAOZAI_LAKE_DEBUG 写入 meta2.y）：
    // 0=正常；1=有效坡度灰度（0..0.8 映射 0..1）；2=白沫 mask（白=触发，用于截图量覆盖率）。
    if (meta2.y > 0.5) {
        float dbg = (meta2.y > 1.5) ? saturate(foam * 2.0) : saturate(steep_wind / 0.8);
        col = float3(dbg, dbg, dbg);
    }

    col = saturate(col);
    float dth = (hash21(p) - 0.5) * (1.7 / 255.0);
    col += float3(dth, dth, dth);
    float alpha = 1.0 - smoothstep(-0.65, 0.65, d);
    return float4(col * alpha, alpha);
}
