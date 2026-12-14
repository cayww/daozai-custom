//! CalDAV 待办（VTODO）只读同步。与日程共用发现/请求基础设施，但查询不带时间窗。
//!
//! 上游 v0.6.76/77 移植；不写回服务器，凭据只经内存传给 DavClient。

use std::collections::HashSet;

use super::{
    agent, calendar_data, discover_collections, ical_lines, report_resource_refs,
    report_status_error, Config, DavClient, Failure,
};

/// 来自 CalDAV 的只读记录。截止时间独立于本机待办提醒。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub title: String,
    pub due: Option<String>,
    pub completed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TaskBatch {
    pub tasks: Vec<Task>,
    pub warning: String,
    /// 本次读取是否有部分失败（用于保留上一次完整结果）。
    pub partial: bool,
}

const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
const QUERY: &str = r#"<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:prop><c:calendar-data/></d:prop>
<c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VTODO"/></c:comp-filter></c:filter>
</c:calendar-query>"#;

pub fn fetch(config: &Config, password: &str) -> Result<TaskBatch, Failure> {
    let agent = agent()?;
    let mut client = DavClient::new(&agent, config, password)?;
    let (collections, discovery) = discover_collections(
        &mut client,
        task_collections,
        crate::t!("calendar.no_task_lists_found"),
    )?;
    let mut tasks = Vec::new();
    let mut seen = HashSet::new();
    let mut first_error = None;
    let mut failed = discovery.failed;
    let mut invalid = 0;
    let mut read = 0;

    for collection in &collections {
        match read_collection(&mut client, collection) {
            Ok((xml, partial)) => {
                read += 1;
                failed += usize::from(partial);
                for data in calendar_data(&xml) {
                    invalid += append_tasks(&data, &mut seen, &mut tasks);
                }
            }
            Err(error) => {
                failed += 1;
                first_error.get_or_insert(error);
            }
        }
    }
    if read == 0 {
        return Err(first_error.unwrap_or_else(|| Failure::text(crate::t!("calendar.no_task_lists_found"))));
    }
    let mut issues = Vec::new();
    if failed > 0 {
        issues.push(crate::t!("calendar.task_reads_failed", n = failed).to_string());
    }
    if invalid > 0 {
        issues.push(crate::t!("calendar.unreadable_tasks", n = invalid).to_string());
    }
    if discovery.limited {
        issues.push(crate::t!("calendar.task_list_limit_reached").to_string());
    }
    let warning = issues.join("；");
    if invalid > 0 && tasks.is_empty() {
        return Err(Failure::text(warning));
    }
    tasks.sort_by(|a, b| {
        a.completed.cmp(&b.completed)
            .then_with(|| a.due.is_none().cmp(&b.due.is_none()))
            .then_with(|| a.due.cmp(&b.due))
    });
    Ok(TaskBatch { tasks, warning, partial: failed > 0 || invalid > 0 || discovery.limited })
}

fn task_collections(xml: &str, base: &str) -> Vec<String> {
    let Ok(doc) = roxmltree::Document::parse(xml) else { return Vec::new(); };
    let Ok(base) = url::Url::parse(base) else { return Vec::new(); };
    doc.root_element()
        .children()
        .filter(|node| node.has_tag_name(("DAV:", "response")))
        .filter_map(|response| {
            let successful_props = response
                .children()
                .filter(|node| node.has_tag_name(("DAV:", "propstat")))
                .filter(|propstat| {
                    propstat
                        .children()
                        .find(|node| node.has_tag_name(("DAV:", "status")))
                        .and_then(|node| node.text())
                        .and_then(|status| status.split_whitespace().nth(1))
                        .is_none_or(|code| code.starts_with('2'))
                })
                .flat_map(|propstat| propstat.children().filter(|node| node.has_tag_name(("DAV:", "prop"))))
                .flat_map(|prop| prop.children());
            let props: Vec<_> = response.children().chain(successful_props).collect();
            let is_calendar = props.iter().any(|node| {
                node.has_tag_name(("DAV:", "resourcetype"))
                    && node.children().any(|kind| kind.has_tag_name((CALDAV, "calendar")))
            });
            let supports_tasks = props
                .iter()
                .find(|node| node.has_tag_name((CALDAV, "supported-calendar-component-set")))
                .is_none_or(|set| {
                    set.children().any(|component| {
                        component.has_tag_name((CALDAV, "comp"))
                            && component.attribute("name").is_some_and(|name| name.eq_ignore_ascii_case("VTODO"))
                    })
                });
            if !is_calendar || !supports_tasks { return None; }
            let href = response.children().find(|node| node.has_tag_name(("DAV:", "href")))?.text()?.trim();
            base.join(href).ok().map(|url| url.to_string())
        })
        .collect()
}

fn read_collection(client: &mut DavClient<'_>, collection: &str) -> Result<(String, bool), Failure> {
    let provider = client.cfg.provider;
    let (mut xml, url) = client.read("REPORT", collection, "1", QUERY)?;
    if calendar_data(&xml).iter().all(|body| body.trim().is_empty()) {
        if let Some(code @ (401 | 403)) = report_status_error(&xml) {
            return Err(Failure::dav_resource(provider, code));
        }
        let refs = report_resource_refs(&xml, &url)?;
        if !refs.is_empty() {
            let body = format!(
                r#"<c:calendar-multiget xmlns:d="DAV:" xmlns:c="{CALDAV}"><d:prop><c:calendar-data/></d:prop>{refs}</c:calendar-multiget>"#
            );
            xml = client.read("REPORT", &url, "1", &body)?.0;
            if calendar_data(&xml).iter().all(|body| body.trim().is_empty()) && report_status_error(&xml).is_none() {
                return Err(Failure::text(crate::t!("calendar.server_returned_no_task_content")));
            }
        }
    }
    let error = report_status_error(&xml);
    if error.is_some() && calendar_data(&xml).iter().all(|body| body.trim().is_empty()) {
        return Err(Failure::dav_resource(provider, error.unwrap()));
    }
    Ok((xml, error.is_some()))
}

fn append_tasks(data: &str, seen: &mut HashSet<(String, String)>, tasks: &mut Vec<Task>) -> usize {
    let lines = ical_lines(data);
    let mut started = false;
    let mut nested = 0usize;
    let mut fields: Vec<(&str, &str, &str)> = Vec::new();
    let mut invalid = 0;
    for line in &lines {
        match line.as_str() {
            "BEGIN:VTODO" => { started = true; nested = 0; fields.clear(); }
            "END:VTODO" if started => {
                started = false;
                let value = |name| fields.iter().find(|(key, _, _)| *key == name).map(|(_, _, value)| *value);
                if value("STATUS") == Some("CANCELLED") { continue; }
                let Some(uid) = value("UID").filter(|uid| !uid.is_empty()) else { invalid += 1; continue; };
                if !seen.insert((uid.to_owned(), value("RECURRENCE-ID").unwrap_or("").to_owned())) { continue; }
                let title = value("SUMMARY")
                    .map(crate::mail::ics_text)
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| crate::t!("calendar.untitled_task").to_owned());
                let due = fields.iter().find(|(key, _, _)| *key == "DUE").and_then(|(_, _, due)| parse_due(due));
                let completed = value("STATUS") == Some("COMPLETED")
                    || value("COMPLETED").is_some()
                    || value("PERCENT-COMPLETE") == Some("100");
                tasks.push(Task { title, due, completed });
            }
            _ if started && line.starts_with("BEGIN:") => nested += 1,
            _ if started && line.starts_with("END:") => nested = nested.saturating_sub(1),
            _ if started && nested == 0 => {
                if let Some((head, value)) = line.split_once(':') {
                    let mut parts = head.split(';');
                    let key = parts.next().unwrap_or("");
                    let _tz = parts.find_map(|part| part.strip_prefix("TZID="));
                    fields.push((key, "", value.trim()));
                }
            }
            _ => {}
        }
    }
    invalid + usize::from(started)
}

fn parse_due(due: &str) -> Option<String> {
    let due = due.trim();
    if due.len() == 8 {
        return chrono::NaiveDate::parse_from_str(due, "%Y%m%d").ok().map(|date| date.to_string());
    }
    let value = due.strip_suffix('Z').unwrap_or(due);
    chrono::NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M"))
        .ok()
        .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caldav_task_collections_ignore_event_only_lists() {
        let xml = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
            <d:response><d:href>/unknown/</d:href><d:propstat><d:prop>
                <d:resourcetype><c:calendar/></d:resourcetype>
            </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
            <d:response><d:href>/events/</d:href><d:propstat><d:prop>
                <d:resourcetype><c:calendar/></d:resourcetype>
                <c:supported-calendar-component-set><c:comp name="VEVENT"/></c:supported-calendar-component-set>
            </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
        </d:multistatus>"#;
        assert_eq!(task_collections(xml, "https://example.invalid/dav/"), ["https://example.invalid/unknown/"]);
    }

    #[test]
    fn caldav_tasks_skip_cancelled_and_parse_due() {
        let data = "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:a\nSUMMARY:待办\nBEGIN:VALARM\nSUMMARY:忽略\nEND:VALARM\nEND:VTODO\nBEGIN:VTODO\nUID:b\nSUMMARY:完成\nDUE;VALUE=DATE:20261211\nSTATUS:COMPLETED\nEND:VTODO\nBEGIN:VTODO\nUID:c\nSUMMARY:取消\nSTATUS:CANCELLED\nEND:VTODO\nEND:VCALENDAR";
        let mut seen = HashSet::new();
        let mut tasks = Vec::new();
        assert_eq!(append_tasks(data, &mut seen, &mut tasks), 0);
        assert_eq!(tasks, [
            Task { title: "待办".into(), due: None, completed: false },
            Task { title: "完成".into(), due: Some("2026-12-11".into()), completed: true },
        ]);
    }
}
