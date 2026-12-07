// 岛仔状态桥：把 Chrome 下载事件实时发给本机 Native Messaging 桥（com.daozai.island），
// 桥写 island_status.json，桌面灵动岛常驻区显示进度胶囊。
//
// 进度获取方式说明（关键设计约束）：
// Chrome 官方文档规定 downloads.onChanged 不上报 bytesReceived（每次网络包都变，
// 故意排除）——事件只覆盖状态切换（filename / state / error 等）。所以进度必须
// 主动轮询 chrome.downloads.search：下载活跃期间每 500 ms 查一次 in_progress 列表；
// 另加 30 秒 alarms 心跳兜底（SW 万一被回收，闹钟会唤醒并重启轮询）。
// 长连接懒建：首个下载事件到达时才 connectNative；原生消息端口 + 轮询活动
// 会维持 SW 存活，下载全部结束后轮询自动停止、SW 随之休眠，端口断开——
// 桥侧对断开是幂等的。
//
// 终态只认「本会话见过它进行中」的下载：Chrome 在浏览器启动时会重新校验历史
// 下载记录（exists 等字段会变），从而触发 onChanged；若不加限制，每次开浏览器
// 都会把以前完成 / 取消的下载重新弹一遍。因此 complete / interrupted 必须要求
// seen[id] === "in_progress"（本 SW 会话内确实见过它跑过）才上报。
const HOST = "com.daozai.island";
let port = null;

function send(msg) {
  try {
    if (!port) {
      port = chrome.runtime.connectNative(HOST);
      port.onDisconnect.addListener(() => { port = null; });
    }
    port.postMessage(msg);
  } catch (e) {
    port = null;
  }
}

function baseName(p) {
  return p ? String(p).split(/[\\/]/).pop() : "下载";
}

function browserApp() {
  const ua = navigator.userAgent;
  if (/Edg\//.test(ua)) return "Microsoft Edge";
  if (/Chrome\//.test(ua)) return "Google Chrome";
  if (/Firefox\//.test(ua)) return "Mozilla Firefox";
  return "";
}

// 本会话见过的下载状态：id -> 状态。SW 重启后清空（内存态）。
// 只有见过 in_progress 的下载，其 complete / interrupted 才会上报，
// 以此过滤浏览器启动时重放的历史下载。
const seen = {};
// 下载暂停态：id -> bool。暂停/恢复立即上报，不跟 400ms 进度节流。
const paused = {};

// onChanged 每收到一段数据就触发一次，太密；每个下载至少间隔 400 ms 发一次，
// complete/cancel 无条件立即发。
const lastSent = {};
function throttled(id, msg) {
  const now = Date.now();
  const wait = (lastSent[id] || 0) + 400 - now;
  if (wait <= 0) {
    lastSent[id] = now;
    send(msg);
  } else {
    setTimeout(() => { lastSent[id] = 0; send(msg); }, wait);
  }
}

// 进度消息：岛上按 id 聚合成一条进度环；paused 决定环画成琥珀色（暂停）。
function progressMsg(item, isPaused) {
  return {
    t: "dl", id: item.id, app: browserApp(), name: baseName(item.filename),
    path: item.filename, state: "progress",
    received: item.bytesReceived, total: item.totalBytes || 0,
    paused: !!isPaused,
  };
}

function push(item) {
  if (!item) return;
  const prev = seen[item.id];
  if (item.state === "in_progress") {
    seen[item.id] = "in_progress";
    const isPaused = !!item.paused;
    const progress = progressMsg(item, isPaused);
    if (paused[item.id] !== isPaused) {
      paused[item.id] = isPaused;
      delete lastSent[item.id];
      send(progress);
    } else {
      throttled(item.id, progress);
    }
    ensurePolling();
  } else if (item.state === "complete") {
    // 只上报「本会话从进行中 → 完成」的下载；历史完成项（prev 为空）只记状态不重放。
    if (prev === "in_progress") {
      seen[item.id] = "complete";
      delete lastSent[item.id];
      delete paused[item.id];
      send({
        t: "dl", id: item.id, app: browserApp(), name: baseName(item.filename),
        path: item.filename, state: "complete",
      });
    } else if (prev === undefined) {
      seen[item.id] = "complete";
    }
  } else if (item.state === "interrupted") {
    // 暂停在 Chrome 里不一定还是 in_progress：可能变成 interrupted + canResume（paused 仍为 true）。
    // 以前一律按「取消」上报，结果是环整条消失、也永远看不到琥珀色。这种可恢复的中断就是暂停。
    if (prev === "in_progress" && (item.paused || item.canResume)) {
      seen[item.id] = "in_progress";
      paused[item.id] = true;
      delete lastSent[item.id];
      send(progressMsg(item, true));
      ensurePolling();
      return;
    }
    // 取消 / 中断：同样只认本会话见过进行中的下载。
    if (prev === "in_progress") {
      seen[item.id] = "interrupted";
      delete lastSent[item.id];
      delete paused[item.id];
      send({ t: "dl", id: item.id, app: browserApp(), name: baseName(item.filename), state: "cancel" });
    } else if (prev === undefined) {
      seen[item.id] = "interrupted";
    }
  } else {
    // cancelled / 其他终态：仅更新记录，不再打扰。
    seen[item.id] = item.state;
    delete lastSent[item.id];
    delete paused[item.id];
  }
}

// ==== 进度轮询引擎 ====
let poller = null;
function ensurePolling() {
  if (poller) return;
  poller = setInterval(() => {
    chrome.downloads.search({ state: "in_progress" }, (items) => {
      if (chrome.runtime.lastError) return;
      if (!items || !items.length) {
        clearInterval(poller);
        poller = null;
        return;
      }
      for (const item of items) push(item);
    });
  }, 500);
}

// 30 秒心跳兜底：SW 若被回收，闹钟唤醒后恢复轮询（长下载进度不断流）。
chrome.alarms.create("daozai-dl-heartbeat", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name !== "daozai-dl-heartbeat") return;
  chrome.downloads.search({ state: "in_progress" }, (items) => {
    if (chrome.runtime.lastError) return;
    if (items && items.length) for (const item of items) push(item);
  });
  // 暂停中的下载不会再有进度事件（有的 Chrome 版本还会把它记成 interrupted），
  // 单独捞一次，保证琥珀色的环在长时间暂停里也不会因为 TTL 过期而消失。
  chrome.downloads.search({ paused: true }, (items) => {
    if (chrome.runtime.lastError) return;
    if (items && items.length) for (const item of items) push(item);
  });
});

chrome.downloads.onCreated.addListener(push);
chrome.downloads.onChanged.addListener((delta) => {
  // 只在状态变化时按 id 查一次；push 内部按 seen 判定是否值得上报。
  chrome.downloads.search({ id: delta.id }, (items) => push(items && items[0]));
});
