// 液态流动 · 岛仔 GPU 材质 v1
// 三团游走的液体透镜 + 行进波 + 指针涟漪，拖动背后桌面产生持续折射与流光。
// 只依赖宿主 prelude：frame / param / rr_sdf / body_sdf / body_sdf_exact / sample_backdrop。

const LD_LUMA : vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

fn ld_blob_grad(p : vec2<f32>, center : vec2<f32>, radius : f32, weight : f32) -> vec2<f32> {
    let d = p - center;
    let q = dot(d, d) / max(radius * radius, 1e-4);
    return d * (-2.0 / max(radius * radius, 1e-4)) * exp(-q) * weight;
}

// 返回归一化坐标下的液体梯度，同时把标量场写进 out_field。
fn ld_flow(p : vec2<f32>, t : f32, amp : f32) -> vec2<f32> {
    let c1 = vec2<f32>(0.28 + 0.17 * sin(t * 0.63), 0.32 + 0.13 * cos(t * 0.51));
    let c2 = vec2<f32>(0.73 + 0.14 * cos(t * 0.47 + 1.7), 0.68 + 0.12 * sin(t * 0.59 + 0.8));
    let c3 = vec2<f32>(0.50 + 0.21 * sin(t * 0.31 + 2.4), 0.80 + 0.10 * cos(t * 0.73 + 1.1));

    var g = vec2<f32>(0.0);
    g += ld_blob_grad(p, c1, 0.26, 1.00);
    g += ld_blob_grad(p, c2, 0.23, 0.85);
    g += ld_blob_grad(p, c3, 0.19, 0.65);

    // 两组交错行进波，避免三团液体过于规则。
    g.x += 0.055 * cos(p.y * 10.0 + t * 1.30 + sin(p.x * 6.0 - t * 0.70));
    g.y += 0.055 * cos(p.x * 8.0  - t * 1.10 + sin(p.y * 7.0 + t * 0.50));
    return g * amp;
}

fn ld_field(p : vec2<f32>, t : f32) -> f32 {
    let c1 = vec2<f32>(0.28 + 0.17 * sin(t * 0.63), 0.32 + 0.13 * cos(t * 0.51));
    let c2 = vec2<f32>(0.73 + 0.14 * cos(t * 0.47 + 1.7), 0.68 + 0.12 * sin(t * 0.59 + 0.8));
    let c3 = vec2<f32>(0.50 + 0.21 * sin(t * 0.31 + 2.4), 0.80 + 0.10 * cos(t * 0.73 + 1.1));
    var v = 0.0;
    v += exp(-dot(p - c1, p - c1) / 0.068);
    v += 0.85 * exp(-dot(p - c2, p - c2) / 0.053);
    v += 0.65 * exp(-dot(p - c3, p - c3) / 0.036);
    v += 0.18 + 0.12 * sin(p.x * 10.0 + p.y * 7.0 + t * 1.6);
    return clamp(v, 0.0, 1.4);
}

// 十字五点采样：红蓝沿法线反向偏移，得到色散与轻微内部模糊。
fn ld_tap(p : vec2<f32>, dispersion : vec2<f32>, blur : f32) -> vec3<f32> {
    var offsets = array<vec2<f32>, 5>(
        vec2<f32>(0.0), vec2<f32>(blur, 0.0), vec2<f32>(-blur, 0.0),
        vec2<f32>(0.0, blur), vec2<f32>(0.0, -blur)
    );
    var col = vec3<f32>(0.0);
    for (var i = 0u; i < 5u; i = i + 1u) {
        let q = p + offsets[i];
        col += vec3<f32>(
            sample_backdrop(q + dispersion).r,
            sample_backdrop(q).g,
            sample_backdrop(q - dispersion).b
        );
    }
    return col / 5.0;
}

struct LDHit {
    index : u32,
    local : vec2<f32>,
    half_size : vec2<f32>,
    radius : f32,
    distance : f32,
};

fn ld_pick(p : vec2<f32>) -> LDHit {
    let count = min(frame.count.x, 16u);
    var hit = LDHit(count, vec2<f32>(0.0), vec2<f32>(1.0), 0.0, 0.0);
    // 宿主按面积从大到小给出控件，较小的玻璃片覆盖较大的底板。
    for (var index = 0u; index < count; index = index + 1u) {
        let ctrl = frame.ctl_shape[index];
        if (ctrl.y < 0.5) { continue; }
        let rect = frame.ctl_rect[index];
        let spring = frame.ctl_spring[index];
        let half_size = max(rect.zw * (0.5 * spring.z) - vec2<f32>(0.5), vec2<f32>(1.0));
        let radius = clamp(ctrl.x * spring.z - 0.5, 0.0, min(half_size.x, half_size.y));
        let local = p - rect.xy - rect.zw * 0.5 - spring.xy;
        let distance = rr_sdf(local, half_size, radius);
        if (distance < 0.0) {
            hit = LDHit(index, local, half_size, radius, distance);
        }
    }
    return hit;
}

fn ld_round_normal(p : vec2<f32>, b : vec2<f32>, r : f32) -> vec2<f32> {
    let dx = vec2<f32>(1.0, 0.0);
    let dy = vec2<f32>(0.0, 1.0);
    let gx = rr_sdf(p + dx, b, r) - rr_sdf(p - dx, b, r);
    let gy = rr_sdf(p + dy, b, r) - rr_sdf(p - dy, b, r);
    return normalize(vec2<f32>(gx, gy) + vec2<f32>(1e-6));
}

fn ld_control_glass(p : vec2<f32>, hit : LDHit, flow_px : vec2<f32>, flow : f32, light : vec2<f32>) -> vec4<f32> {
    let local = hit.local;
    let hs = hit.half_size;
    let distance = hit.distance;
    let normal = ld_round_normal(local, hs, hit.radius);
    let short = max(min(hs.x, hs.y), 1.0);
    let band = clamp(short * 1.25, 10.0, 72.0);
    let u = clamp(-distance / band, 0.0, 1.0);
    let k = pow(1.0 - pow(u, 0.30), 2.0);

    let role = u32(frame.ctl_spring[hit.index].w);
    var lens = 1.14;
    switch role {
        case 7u: { lens = 1.06; }
        case 10u: { lens = 1.0 + 0.85 * frame.ctl_shape[hit.index].w; }
        default: {}
    }
    let offset = p - local * (1.0 - 1.0 / lens)
               - normal * k * param(2) * 0.85
               - flow_px * k * 0.35;
    let disp = (normal * k + flow * 0.5) * param(3) * 0.42;
    var col = ld_tap(offset, disp, param(5) * 0.8 + k * 1.0);

    // 控件自身的玻璃感：顶部受光、边缘厚度、白色折射线。
    let top = 1.0 - smoothstep(0.0, max(hs.y * 2.0, 1.0), local.y + hs.y);
    col += vec3<f32>(0.07, 0.09, 0.12) * top * 0.20;
    let bleed = exp(-max(-distance, 0.0) / clamp(short * 0.42, 5.0, 22.0));
    let lobe = pow(max(dot(normal, light), 0.0), 1.6);
    col += vec3<f32>(0.60, 0.84, 0.96) * bleed * (lobe * 0.14 + 0.045);

    let sigma = max(1.5 * 0.42, 0.5);
    let lq = (distance + sigma * 0.65) / sigma;
    let line = exp(-lq * lq) * mix(0.55, 1.0, pow(max(dot(normal, light), 0.0), 1.3));
    col = mix(col, vec3<f32>(1.0), clamp(line * 0.88, 0.0, 1.0));
    let alpha = clamp(1.0 - smoothstep(-1.0, 1.0, distance), 0.0, 1.0);
    return vec4<f32>(col, alpha);
}

fn material(i : MaterialIn) -> vec4<f32> {
    let d = body_sdf_exact(i.px);
    let fill = 1.0 - smoothstep(-0.7, 0.8, d);
    if (fill <= 0.001) { return vec4<f32>(0.0); }

    let body_size = max(frame.body.zw, vec2<f32>(1.0));
    let p = (i.px - frame.body.xy) / body_size;
    let t = frame.env.x * param(0);
    let speed = param(0);
    let amp = param(1);

    // 液体梯度 → 采样偏移。blob 用归一化坐标，偏移换算回物理像素。
    let grad = ld_flow(p, t, amp);
    var flow_offset = grad * body_size * 0.20;
    let field = ld_field(p, t);

    // 指针周围的水波，只在指针落在岛体上时出现。
    let cursor = frame.shape.zw;
    let ptr_inside = 1.0 - smoothstep(0.0, 3.0, body_sdf_exact(cursor));
    let ptr_local = (cursor - frame.body.xy) / body_size;
    let pr = p - ptr_local;
    let pd = length(pr * body_size);
    let ripple = sin(pd * 0.16 - frame.env.x * 7.0) * exp(-pd / 38.0)
               * param(6) * ptr_inside;
    flow_offset += normalize(pr + vec2<f32>(1e-4)) * ripple * 4.5;

    // 岛体边缘的法线，用于边缘透镜与折射带。
    let edge = normalize(vec2<f32>(
        body_sdf(i.px + vec2<f32>(1.0, 0.0)) - body_sdf(i.px - vec2<f32>(1.0, 0.0)),
        body_sdf(i.px + vec2<f32>(0.0, 1.0)) - body_sdf(i.px - vec2<f32>(0.0, 1.0))
    ) + vec2<f32>(1e-6));
    let short_side = min(body_size.x, body_size.y);
    let band = clamp(short_side * 0.55, 12.0, 68.0);
    let u = clamp(-d / band, 0.0, 1.0);
    let k = pow(1.0 - pow(u, 0.30), 2.0);
    let light = normalize(vec2<f32>(-0.55, -0.84));

    let refract_px = flow_offset + edge * k * param(2);
    let chroma = (edge * k + normalize(grad * body_size + vec2<f32>(1e-4)) * 0.35) * param(3);
    var col = ld_tap(i.px - refract_px, chroma, param(5) + k * 1.2);

    // 玻璃底色：轻微提亮、压低高光区的过曝，并随背景明暗微调。
    let lum = dot(col, LD_LUMA);
    col *= 1.0 + mix(0.045, -0.030, smoothstep(0.45, 0.90, lum));
    col = col * 0.99 + vec3<f32>(0.006, 0.009, 0.016);
    let surface = mix(0.86, 1.0, frame.motion.y);
    col = mix(col, col * vec3<f32>(0.94, 0.97, 1.05) + vec3<f32>(0.004, 0.006, 0.012), 0.55 * surface);

    // 流动焦散：三团液体交汇处出现蓝紫色流光，速度越快越明显。
    let glow = param(4) * (0.45 + 0.55 * min(speed, 1.0));
    let caustic = pow(clamp(field, 0.0, 1.0), 1.7);
    col += vec3<f32>(0.14, 0.26, 0.42) * caustic * glow * 0.26;
    // 液体交汇处的亮脊，随三团液体移动。
    let ridge_q = (field - 0.52) / 0.13;
    let ridge = exp(-ridge_q * ridge_q);
    col += vec3<f32>(0.34, 0.52, 0.72) * ridge * glow * 0.13;
    // 缓慢扫过的高光带，让静止时也能看到液体在流动。
    let sweep_pos = 0.5 + 0.45 * sin(frame.env.x * 0.35 * max(speed, 0.1));
    let sweep_q = (p.x * 0.75 + p.y * 0.45 - sweep_pos) / 0.16;
    col += vec3<f32>(0.10, 0.17, 0.24) * exp(-sweep_q * sweep_q) * glow * 0.12;
    let irid = vec3<f32>(
        sin(t * 0.70 + p.x * 8.0),
        sin(t * 0.92 + p.y * 9.0 + 2.0),
        sin(t * 0.61 + p.x * 6.0 + 4.0)
    ) * 0.5 + vec3<f32>(0.5);
    col += irid * caustic * glow * 0.014;

    // 顶部镜面受光 + 底部厚度阴影。
    let top = 1.0 - smoothstep(0.0, max(body_size.y * 0.85, 1.0), i.px.y - frame.body.y);
    col += vec3<f32>(0.07, 0.10, 0.14) * top * 0.22;
    col *= 1.0 - 0.10 * smoothstep(0.55, 1.0, p.y);

    // 内圈暗边（厚度）+ 外圈白色折射线。
    let inner = (d + 2.0) / 3.0;
    col *= 1.0 - 0.13 * exp(-inner * inner);
    let outer = (d + 0.55) / 0.85;
    let rim = exp(-outer * outer) * mix(0.55, 1.0, pow(max(dot(edge, light), 0.0), 1.3));
    col = mix(col, vec3<f32>(1.0), clamp(rim * 0.82, 0.0, 1.0));

    var alpha = fill * 0.96;

    // 控件再盖一层独立玻璃片，保留宿主画上去的按钮/文字在更上层。
    let hit = ld_pick(i.px);
    if (hit.index < 16u && hit.distance < 0.0) {
        let glass = ld_control_glass(i.px, hit, flow_offset, clamp(field, 0.0, 0.6), light);
        let a = glass.a * fill;
        col = mix(col, glass.rgb, a);
        alpha = mix(alpha, 0.98 * fill, a);
    }

    // 等流光和控件叠加完再压缩亮部，保留暗部和颜色比例。强度为 0 时保留原色。
    let luma = dot(col, LD_LUMA);
    let highlight = max(luma - 0.22, 0.0);
    let shoulder = 7.0 * clamp(param(7), 0.0, 1.0) * highlight;
    let reduction = highlight * shoulder / (1.0 + shoulder);
    col *= 1.0 - reduction / max(luma, 0.001);

    return vec4<f32>(max(col, vec3<f32>(0.0)) * alpha, alpha);
}
