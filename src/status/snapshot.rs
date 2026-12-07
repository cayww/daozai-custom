use crate::island_status::Status;

/// 每帧渲染只读的状态列表。生产者只写 `status_live` / `maa_status` /
/// `agent_status_live`，渲染路径只读这里，避免多个调用点各自合并。
#[derive(Default)]
pub(crate) struct Snapshot {
    items: Vec<Status>,
}

impl Snapshot {
    pub(crate) fn items(&self) -> &[Status] {
        &self.items
    }

    pub(crate) fn rebuild(&mut self, live: &[Status], maa: Option<&Status>, agents: &[Status]) {
        self.items = merge(live, maa, agents);
    }
}

/// 状态总线条目按 priority 排好；MAA 插到同优先级之后、低优先级之前，
/// AI 会话状态再插到低优先级之前但不挤掉下载/MAA，最多两条。
pub(crate) fn merge(live: &[Status], maa: Option<&Status>, agents: &[Status]) -> Vec<Status> {
    let mut list = live.to_vec();
    if let Some(extra) = maa {
        let at = list.iter().position(|s| s.priority < extra.priority).unwrap_or(list.len());
        list.insert(at, extra.clone());
    }
    for extra in agents.iter().take(2) {
        let at = list.iter().position(|s| s.priority < extra.priority).unwrap_or(list.len());
        list.insert(at, extra.clone());
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(id: &str, priority: i32) -> Status {
        Status {
            id: id.into(), text: id.into(), detail: String::new(), seconds: 0.0, progress: None,
            color: "blue".into(), click: String::new(), priority, ttl: 0.0, icon: String::new(), app: String::new(),
            badge: None, banner_only: false, paused: false,
        }
    }

    #[test]
    fn snapshot_preserves_priority_insertion_order() {
        let live = [status("high", 5), status("low", 0)];
        let maa = status("maa", 5);
        let agents = [status("agent-1", 2), status("agent-2", 5), status("agent-3", 2)];
        let merged = merge(&live, Some(&maa), &agents);
        let ids: Vec<_> = merged.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["high", "maa", "agent-2", "agent-1", "low"]);
    }

    #[test]
    fn snapshot_only_takes_two_agents() {
        let agents = [status("a1", 1), status("a2", 1), status("a3", 1)];
        let merged = merge(&[], None, &agents);
        let ids: Vec<_> = merged.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2"]);
    }
}
