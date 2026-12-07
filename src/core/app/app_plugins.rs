//! App 的 plugins 相关方法。
use super::*;

impl App {
    /// 无线设备兼容包提供的接收器数据源；未安装插件时用默认空存储。
    /// 把采样到的前台输入状态（大写锁定/输入法/语言等）转给插件只读接口。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn set_plugin_input_state(&mut self, state: crate::input::PluginInputState) {
        self.plugins.set_input_state(state);
    }

    /// 状态总线同步： poll 新状态/移除项，首轮不闪，终态项只弹横幅。
    pub(super) fn sync_status_bus(&mut self) {
        // 通用状态总线：文件里有什么岛上就有什么；同 id 覆写续期，删掉即撤下。
        let (statuses,removed)=self.island_status.poll();
        // 测试里不扫真实用户目录（会读到开发机的 AI 会话，污染布局断言）。
        #[cfg(all(windows,not(test)))] self.refresh_agent_status();
        // poll 每 2 秒才返回一次数据，其余帧返回空；只在真有变化时更新，
        // 否则常驻区会只闪一帧就消失。
        if !statuses.is_empty() || !removed.is_empty() {
            // 启动或清空后的首轮不闪，避免一次排队好几条横幅；之后新增的状态才闪一次。
            let first_fill=self.status_live.is_empty();
            let mut live=Vec::with_capacity(statuses.len());
            for status in statuses {
                if !first_fill && !self.status_live.iter().any(|old|old.key()==status.key()) {
                    self.push_status(status.clone());
                }
                // 终态通知只弹横幅，不占常驻状态区（岛内不再出现完成/取消胶囊）。
                if !status.banner_only { live.push(status); }
            }
            self.status_live=live;
        }
        for key in removed { self.drop_status(&key); }
    }

    /// 胶囊底色按显示顺序轮转：第 1 条淡红、第 2 条淡绿、第 3 条淡蓝。
    /// 只做淡色透明层，深色衬底保证浅色壁纸上白字仍可读。
    pub(super) fn status_chip_tint(index: usize) -> Color32 {
        match index % 3 {
            0 => Color32::from_rgba_unmultiplied(242, 96, 96, 56),
            1 => Color32::from_rgba_unmultiplied(96, 224, 136, 56),
            _ => Color32::from_rgba_unmultiplied(96, 178, 250, 56),
        }
    }

    /// 旧静态判定，仅保留给既有测试；实际布局/渲染走 `status_render_modes()`。
    #[cfg(test)]
    pub(crate) fn status_ring_mode(status: &crate::island_status::Status) -> bool {
        status.progress.is_some()
    }

    /// 状态胶囊的"理想宽度"（内容全展开）。胶囊整体比圆环紧凑，中文按 7.5px/字估。
    pub(super) fn status_preferred_width(status: &crate::island_status::Status) -> f32 {
        // 状态胶囊只显示图标 + 标题/内容，标题已经是具体内容，估宽按 7px/字。
        let chars = status.text.chars().count() as f32;
        // 每条状态都有图标：图标位 10px + 文字左右留白 16px。
        let max = if status.id.starts_with("agent-") { 134.0 } else { 107.0 };
        (chars * 7.0 + 24.0).clamp(40.0, max)
    }

    /// 旧静态宽度：带进度或 MAA 仍返回环宽。仅保留给既有测试与静态调用；
    /// 实际布局/渲染走 `status_render_modes()` 的宽度驱动判定。
    #[cfg(test)]
    pub(super) fn status_item_width(status: &crate::island_status::Status) -> f32 {
        if Self::status_ring_mode(status) { return Self::STATUS_RING_W; }
        Self::status_preferred_width(status)
    }

    /// [daozai-custom] 状态区「想要」的宽度预算（不是最终宽度）：
    /// 这里按保守比例估算形态（胶囊/圆环），实际宽度由 Layout::add_status 在末位槽
    /// clamp 到剩余空间；绘制时用 clamp 后的 layout.widths[slot] 重新判定形态。
    /// 故这里不必精确扣除 pinned，比例估算即可，避免侵入上游布局计算。
    pub(super) fn status_width_budget(&self) -> f32 {
        // 性能栏、额度环等固定槽位会吃掉岛宽，先扣掉再分给状态区。
        let mut taken = 0.0;
        if self.performance_on_bar() {
            taken += self.settings.performance_bar.width(self.live_performance_metrics(),&self.settings.performance_metric_order);
        }
        let base = (self.resident_limit() - taken - 16.0).max(0.0);
        (base * 0.42).max(Self::STATUS_RING_W * 3.0)
    }

    /// 每条状态的最终渲染宽度（宽度驱动形态的核心）：
    /// 默认用胶囊理想宽度；总宽超预算时，按 priority 从低到高把条目降级为 24px 圆环，
    /// 直到放得下。有进度的条目宽度够时也保持胶囊（进度填满胶囊），窄屏才降级圆环。
    /// 没有 id 特例：MAA 也按同一套宽度规则判定。
    /// 返回与列表等宽的数组，true 表示该条降级为圆环。
    pub(super) fn status_render_modes(list: &[crate::island_status::Status], budget: f32) -> (Vec<f32>, Vec<bool>) {
        let shown = list.len().min(3);
        let list = &list[..shown];
        let mut widths: Vec<f32> = list.iter().map(Self::status_preferred_width).collect();
        let mut rings: Vec<bool> = vec![false; shown];
        let gaps = (shown.saturating_sub(1)) as f32 * 6.0;
        // 降级顺序：priority 小的先让位；同优先级从后往前。
        let mut order: Vec<usize> = (0..shown).collect();
        order.sort_by_key(|&i| (list[i].priority, std::cmp::Reverse(i)));
        for i in order {
            if widths.iter().sum::<f32>() + gaps <= budget { break; }
            widths[i] = Self::STATUS_RING_W;
            rings[i] = true;
        }
        (widths, rings)
    }

    /// 渲染用的状态列表：状态总线的条目按 priority 排好后，把 MAA 插到
    /// 同优先级之后 / 低优先级之前，避免它被无条件追加到末尾后被「只取前 3 条」截掉。
    #[cfg(test)]
    pub(super) fn merge_statuses(live: &[crate::island_status::Status], maa: Option<&crate::island_status::Status>) -> Vec<crate::island_status::Status> {
        crate::status::merge(live, maa, &[])
    }

    /// 渲染路径统一从这里取状态：先重建快照，再返回只读切片。
    pub(super) fn statuses_for_render(&mut self) -> &[crate::island_status::Status] {
        self.status_snapshot.rebuild(
            &self.status_live,
            self.maa.status.as_ref(),
            &self.agent_status_live,
        );
        self.status_snapshot.items()
    }

    /// 扫描 AI 会话状态，生成岛胶囊上的常驻条目。由状态总线 poll 每 2 秒驱动一次。
    #[cfg(all(windows, not(test)))]
    pub(super) fn refresh_agent_status(&mut self) {
        use crate::island_status::Status;
        let mut out=Vec::new();
        // 有 hook 的：Claude Code / Codex 的 phase 与等待审批。
        for st in crate::agent_session::read_statuses() {
            let active=st.phase==crate::agent_session::Phase::Running || st.waiting;
            if !active {continue;}
            let app=if st.provider=="claudeCode"{"claude"}else{"codex"};
            out.push(Status{
                id:format!("agent-{}",st.provider),
                text:if st.waiting{crate::t!("appr.awaiting_approval").to_string()}else{crate::t!("appr.running").to_string()},
                detail:st.task_id.clone(), seconds:0.0, progress:None,
                color:if st.waiting{"amber".into()}else{"blue".into()},
                click:if st.waiting{"action:agent-approval".into()}else{String::new()}, priority:2, ttl:0.0, icon:String::new(), app:app.into(), badge:None,
                banner_only:false, paused:false,
            });
        }
        // 只读的：有活跃会话才显示，全空闲就不占位置。
        for st in crate::agent_readonly::statuses() {
            if st.active==0 {continue;}
            use crate::agent_readonly::ReadonlyAgent as Ro;
            let app = match st.agent {
                Ro::WorkBuddy => "workbuddy", Ro::CodeBuddy => "codebuddy",
                Ro::KimiCode => "kimi", Ro::Dsh => "deepseek",
                Ro::Cursor => "cursor", Ro::Hermes => "hermes",
                Ro::Antigravity => "antigravity",
            };
            out.push(Status{
                id:format!("agent-ro-{}",st.agent.label()),
                text:st.title.clone(),
                detail:crate::t!("appr.session_count", n = st.active), seconds:0.0, progress:None,
                color:"green".into(), click:"action:agent-approval".into(), priority:1, ttl:0.0,
                icon:String::new(), app:app.into(), badge:None, banner_only:false, paused:false,
            });
        }
        self.agent_status_live=out;
    }

    /// 状态区总宽：最多 3 条，条间 6px。按预算降级后的实际宽度求和。
    pub(crate) fn status_total_width(&mut self) -> f32 {
        let list = self.statuses_for_render().to_vec();
        let shown = list.len().min(3);
        if shown == 0 { return 0.0; }
        let (widths, _) = Self::status_render_modes(&list, self.status_width_budget());
        widths.iter().sum::<f32>() + (shown.saturating_sub(1)) as f32 * 6.0
    }

    #[cfg(feature="sdk-js")]
    pub(super) fn status_values_blocked(&self, env: &Env) -> bool {
        let exclude=self.settings.exclude_from_capture;
        crate::plugin_status_ui::sensitive_values_blocked(exclude,env)
    }

    #[cfg(all(windows, feature="sdk-js"))]
    pub(super) fn tick_codex_live(&mut self, ctx: &egui::Context, env: &Env) {
        let authorized = self.plugins.codex_live_granted(crate::codex_live_ui::SAMPLE_ID);
        self.codex_live.poll(authorized && !env.screen_locked, ctx);
        let on_page = self.page.checked_sub(PAGE_NAMES.len()).and_then(|index| self.status_pages.get(index))
            .is_some_and(|(id, _)| id == crate::codex_live_ui::SAMPLE_ID);
        if !authorized || !on_page || !self.open || env.screen_locked || env.fullscreen_hidden {
            self.codex_panel.reset();
        }
    }
}
