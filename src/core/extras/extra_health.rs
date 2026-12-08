//! App 的 health 相关方法。
use super::*;

impl App {
    pub(crate) fn health_badges(&self) -> Vec<HealthReminder> {
        if !self.settings.notifications || self.fullscreen_hidden || !self.module_on(crate::app::WATER_PAGE) {
            return Vec::new();
        }
        HealthReminder::ALL
            .into_iter()
            .filter(|kind| {
                self.health_pending[*kind as usize]
                    && (match kind {
                        HealthReminder::Water => self.water.remind,
                        HealthReminder::Sit => self.settings.sit_remind,
                    })
                    && (self.open
                        || !self
                            .notice
                            .as_ref()
                            .is_some_and(|a| a.health() == Some(*kind)))
            })
            .collect()
    }
    pub(crate) fn confirm_health_reminder(&mut self, kind: HealthReminder) {
        self.health_pending[kind as usize] = false;
        crate::model::save_health_pending(self.health_pending);
        match kind {
            HealthReminder::Water => self.last_reminder = self.t,
            HealthReminder::Sit => self.sit_start = self.t,
        }
        self.alerts.retain(|a| a.health() != Some(kind));
        if self
            .notice
            .as_ref()
            .is_some_and(|a| a.health() == Some(kind))
        {
            self.notice = None;
        }
        if self
            .hud_notice
            .as_ref()
            .is_some_and(|a| a.health() == Some(kind))
        {
            self.hud_notice = None;
        }
    }
    /// 专注/休息完成提醒是否需要在岛内持续显示直到确认。
    pub(crate) fn focus_completion_visible(&self) -> bool {
        self.open && self.pomo.completion_pending && self.settings.notifications && !self.fullscreen_hidden
    }
    /// 确认专注完成提醒：清掉待处理状态并移除对应提醒。
    pub(crate) fn confirm_focus_completion(&mut self) {
        self.pomo.completion_pending = false;
        let is_focus = |a: &crate::extras::Alert| {
            a.source == crate::extras::AlertSource::Internal && a.page == crate::app::FOCUS_PAGE
        };
        self.alerts.retain(|a| !is_focus(a));
        if self.notice.as_ref().is_some_and(is_focus) { self.notice = None; }
        if self.hud_notice.as_ref().is_some_and(is_focus) { self.hud_notice = None; }
    }
    pub(crate) fn phase_secs(&self, phase: Phase) -> f32 {
        (match phase {
            Phase::Focus => self.settings.focus_minutes,
            Phase::Rest => self.settings.rest_minutes,
        }) as f32
            * 60.0
    }
    /// 已连续久坐的分钟数。
    pub(crate) fn sat_minutes(&self) -> u32 {
        ((self.t - self.sit_start).max(0.0) / 60.0) as u32
    }
    /// 下一次久坐提醒的时刻：从上次确认或起身起算满 sit_minutes。
    pub(crate) fn sit_due(&self) -> f64 {
        self.sit_start + self.settings.sit_minutes as f64 * 60.0
    }
    /// 「起身了」：久坐计时归零。
    pub(crate) fn stood_up(&mut self) {
        self.confirm_health_reminder(HealthReminder::Sit);
        self.pet.react(PetState::Happy);
        self.say(crate::t!("extras.sitting_timer_reset"));
    }
    /// 现在是否在午休免打扰时段内（支持跨午夜；起止相同视为未设置）。
    pub(crate) fn lunch_now(&self, env: &Env) -> bool {
        let (a, b) = (self.settings.lunch_start, self.settings.lunch_end);
        let m = env.hour() as u32 * 60 + env.minute();
        self.settings.lunch_rest
            && a != b
            && if a < b {
                m >= a && m < b
            } else {
                m >= a || m < b
            }
    }
    /// 喝水和久坐提醒此刻能否弹出：在提醒时段内，且不在午休。
    pub(crate) fn remind_window(&self, env: &Env) -> bool {
        self.water_hours(env.hour() as u32) && !self.lunch_now(env)
    }
    pub(crate) fn water_hours(&self, hour: u32) -> bool {
        let (a, b) = (self.settings.water_start, self.settings.water_end);
        if a == b {
            true
        } else if a < b {
            hour >= a && hour < b
        } else {
            hour >= a || hour < b
        }
    }
    pub(crate) fn drink_water(&mut self) {
        let hour = self.current_hour;
        let amount = self.settings.serving_ml;
        let was = self.water.percent();
        let before = self.water.drunk_ml;
        self.water.drink(amount, hour);
        let amount = self.water.drunk_ml.saturating_sub(before);
        self.last_drink = Some((amount, hour));
        self.confirm_health_reminder(HealthReminder::Water);
        self.pet.react(PetState::Satisfied);
        self.say(crate::t!("extras.logged_amount_ml", amount = amount));
        if was < 100.0 && self.water.percent() >= 100.0 {
            self.alert("今日饮水目标达成", crate::t!("extras.good_work"), 2, true);
        }
    }
    pub(super) fn health_time_summary(&self) -> String {
        let s = &self.settings;
        let hours = format!("{:02}:00–{:02}:00", s.water_start, s.water_end);
        if s.lunch_rest {
            format!(
                "{hours} · 午休 {}–{}",
                hhmm(s.lunch_start),
                hhmm(s.lunch_end)
            )
        } else {
            hours
        }
    }
    /// 「提醒时段」二级页：提醒时段起止、午休开关、午休起止（15 分钟一档），喝水和久坐共用。
    pub(super) fn health_time_page(&mut self, c: &Card) {
        let edit_snapshot = self.settings.clone();
        let row_y = |i: usize| 38.0 + i as f32 * 22.0;
        for i in 1..4 {
            c.fill(
                44.0,
                row_y(i) - 2.0,
                326.0,
                1.0,
                0.5,
                Color32::from_rgb(28, 28, 31),
            );
        }
        let y = row_y(0);
        c.text(
            44.0,
            y + 13.0,
            "提醒时段",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        c.text(
            250.0,
            y + 13.0,
            "至",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Center,
        );
        for i in 0..2 {
            let hour = if i == 0 {
                &mut self.settings.water_start
            } else {
                &mut self.settings.water_end
            };
            let value = egui::DragValue::new(hour)
                .range(0..=if i == 0 { 23 } else { 24 })
                .custom_formatter(|v, _| format!("{:02}:00", v as u32))
                .custom_parser(|t| {
                    let t = t.trim();
                    t.strip_suffix(":00")
                        .or_else(|| t.strip_suffix("：00"))
                        .unwrap_or(t)
                        .parse::<u32>()
                        .ok()
                        .map(|v| v as f64)
                });
            let (d, field) = stepper(
                c,
                if i == 0 { 238.0 } else { 370.0 },
                y,
                value,
                &format!("hour-{i}"),
            );
            if field.gained_focus() {
                note_number_edit_focus(c, ("health-number", format!("hour-{i}")), &edit_snapshot);
                self.pending.push(Cmd::Focus);
            }
            self.settings_editing |= field.has_focus();
            if d != 0 {
                let hour = if i == 0 {
                    &mut self.settings.water_start
                } else {
                    &mut self.settings.water_end
                };
                *hour = (*hour as i32 + d).rem_euclid(24) as u32;
            }
        }
        let y = row_y(1);
        c.text(
            44.0,
            y + 13.0,
            "午休不提醒",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        if island_switch(c, 336.0, y - 0.5, self.settings.lunch_rest, "lunch-rest") {
            self.settings.lunch_rest = !self.settings.lunch_rest;
        }
        let y = row_y(2);
        let on = self.settings.lunch_rest;
        let lc = c.faded(if on { 1.0 } else { 0.35 });
        let lc = if on { lc } else { lc.ghost() };
        lc.text(
            44.0,
            y + 13.0,
            "午休时间",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        lc.text(
            250.0,
            y + 13.0,
            "至",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Center,
        );
        for i in 0..2 {
            let minute = if i == 0 {
                &mut self.settings.lunch_start
            } else {
                &mut self.settings.lunch_end
            };
            let value = egui::DragValue::new(minute)
                .range(0..=1439)
                .speed(1.0)
                .custom_formatter(|v, _| hhmm(v as u32))
                .custom_parser(|t| {
                    let (h, m) = t.trim().split_once([':', '：'])?;
                    Some(
                        (h.parse::<u32>().ok()?.min(23) * 60 + m.parse::<u32>().ok()?.min(59))
                            as f64,
                    )
                });
            let (d, field) = stepper(
                &lc,
                if i == 0 { 238.0 } else { 370.0 },
                y,
                value,
                &format!("lunch-{i}"),
            );
            if field.gained_focus() {
                note_number_edit_focus(c, ("health-number", format!("lunch-{i}")), &edit_snapshot);
                self.pending.push(Cmd::Focus);
            }
            self.settings_editing |= field.has_focus();
            if d != 0 {
                let minute = if i == 0 {
                    &mut self.settings.lunch_start
                } else {
                    &mut self.settings.lunch_end
                };
                *minute = (*minute as i32 + d * 15).rem_euclid(1440) as u32;
            }
        }
        c.text(
            44.0,
            row_y(3) + 13.0,
            "喝水和久坐提醒都只在提醒时段内、午休以外弹出",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
    }
}
