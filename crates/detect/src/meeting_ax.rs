mod analysis;
mod context;
mod node;
mod platform;
mod types;
mod windows;

#[allow(unused_imports)]
use analysis::{
    candidate_chat_target, extract_chat_messages, is_slack_huddle_scope_node,
    is_zoom_chat_scope_node, is_zoom_meeting_scope_node,
};
#[cfg(test)]
use analysis::{
    extract_links, looks_like_time, meeting_chat_direction, meeting_chat_surface_is_visible,
    parse_chat_message, slack_huddle_is_active,
};
#[allow(unused_imports)]
use context::{
    browser_capture_context_id, native_capture_context_id, path_is_ancestor,
    slack_capture_context_id, validated_chat_capture_scope, zoom_capture_context_id,
};
#[cfg(test)]
use node::label_indicates_remote_screen_share;
#[cfg(test)]
use node::node_text;
#[allow(unused_imports)]
use node::{
    is_platform_active_call_control, is_platform_meeting_control, node_has_positive_bounds,
    node_labels, node_needs_bounds, nodes_show_remote_screen_share, searchable_node_text,
    teams_has_active_call_evidence,
};
use platform::is_browser_active_call_control;
#[allow(unused_imports)]
use platform::{
    MEETING_APP_BUNDLES, browser_platform_from_url, browser_title_platform_signals,
    classify_browser_context, classify_bundle, classify_platform, classify_surface,
    is_browser_bundle, select_active_bundle_ids, unique_recognized_meeting_bundle,
};
#[cfg(test)]
use platform::{MeetingAppBundleKind, is_meeting_app_bundle};
#[allow(unused_imports)]
use platform::{running_apps_for_bundle, running_meeting_apps};
#[allow(unused_imports)]
use types::{
    AxAncestor, AxNode, BrowserMeetingRoot, MeetingChatTarget, NativeMeetingRoot, UniqueMatch,
};
pub use types::{
    AxRect, MeetingAccessibilityInspection, MeetingApp, MeetingCapturedChatMessage,
    MeetingChatCaptureResult, MeetingChatDirection, MeetingChatSendResult, MeetingPlatform,
    MeetingSurface,
};

const MAX_TREE_DEPTH: usize = 32;
const MAX_NODES: usize = 4000;
#[allow(dead_code)]
const MAX_MEETING_CHAT_MESSAGE_CHARS: usize = 2_000;

#[cfg(test)]
fn unique_scope_for_count(count: usize) -> UniqueMatch {
    match count {
        0 => UniqueMatch::Missing,
        1 => UniqueMatch::One(0),
        _ => UniqueMatch::Ambiguous,
    }
}

#[cfg(test)]
fn unique_scope_for_search(count: usize, complete: bool) -> UniqueMatch {
    if complete {
        unique_scope_for_count(count)
    } else {
        UniqueMatch::Ambiguous
    }
}

#[cfg(test)]
#[derive(Debug)]
enum BrowserMeetingSnapshot {
    Accept(BrowserMeetingRoot),
    Exclude,
    Unscoped,
}

#[cfg(test)]
fn is_chat_priority_label(label: &str) -> bool {
    let label = label.trim().to_ascii_lowercase();
    label.contains("in-call messages")
        || label.contains("meeting chat")
        || label.contains("send a message")
        || label.contains("type a message")
        || label.contains("type a new message")
        || label.contains("type message here")
        || label.contains("message everyone")
        || label.contains("write a message")
        || label.contains("chat message list")
        || label.contains("chat with everyone")
        || label.contains("huddle chat")
        || label.contains("open chat")
        || label.contains("open the chat panel")
        || label.contains("close the chat panel")
        || label.contains("show chat")
        || label.contains("show/hide thread")
        || label == "chat"
        || label == "leave call"
        || label == "hang up"
        || label == "leave meeting"
        || label == "end meeting"
        || label == "leave huddle"
        || label == "end huddle"
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildWalk {
    Visible,
    Children,
}

#[cfg(test)]
fn select_child_walk(
    children: Option<usize>,
    visible: Option<usize>,
    allow_visible_subset: bool,
) -> Option<ChildWalk> {
    let nonempty = |count: Option<usize>| count.filter(|&count| count > 0);
    let visible = nonempty(visible);
    let children = nonempty(children);

    match (visible, children) {
        (Some(visible_count), Some(children_count))
            if allow_visible_subset && children_count > 64 && visible_count < children_count =>
        {
            Some(ChildWalk::Visible)
        }
        (_, Some(_)) => Some(ChildWalk::Children),
        (Some(_), None) => Some(ChildWalk::Visible),
        (None, None) => None,
    }
}

#[cfg(test)]
fn browser_meeting_root_from_snapshot(
    nodes: Vec<AxNode>,
    complete: bool,
    web_area_url: Option<String>,
    window_title: Option<String>,
    web_area_node: Option<&AxNode>,
) -> BrowserMeetingSnapshot {
    let platform = classify_browser_context(
        web_area_url.as_deref(),
        window_title.as_deref(),
        web_area_node,
        &nodes,
    );
    if platform == MeetingPlatform::Unknown {
        return if !complete
            && browser_window_has_provider_signal(web_area_url.as_deref(), window_title.as_deref())
        {
            BrowserMeetingSnapshot::Unscoped
        } else {
            BrowserMeetingSnapshot::Exclude
        };
    }

    BrowserMeetingSnapshot::Accept(BrowserMeetingRoot {
        platform,
        window_title,
        web_area_url,
        nodes,
    })
}

pub fn inspect_meeting_accessibility() -> Vec<MeetingAccessibilityInspection> {
    windows::inspect_meeting_accessibility()
}

pub fn describe_browser_ax(_pid: i32) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
fn validate_meeting_chat_message(message: &str) -> Result<(), &'static str> {
    if message.trim().is_empty() {
        return Err("meeting chat message must not be empty");
    }

    if message.chars().count() > MAX_MEETING_CHAT_MESSAGE_CHARS {
        return Err("meeting chat message exceeds the 2000 character safety limit");
    }

    Ok(())
}

pub fn send_meeting_chat_message(
    _message: String,
    _mic_active_bundle_ids: Vec<String>,
) -> MeetingChatSendResult {
    MeetingChatSendResult {
        sent: false,
        app: None,
        platform: MeetingPlatform::Unknown,
        surface: MeetingSurface::Unknown,
        input_label: None,
        send_action: None,
        warnings: vec!["meeting chat AX send is unsupported on this platform".to_string()],
    }
}

pub fn capture_meeting_chat_messages(bundle_ids: Vec<String>) -> MeetingChatCaptureResult {
    windows::capture_meeting_chat_messages(bundle_ids)
}

#[cfg(test)]
fn native_meeting_root_from_snapshot(
    platform: &MeetingPlatform,
    window_title: Option<String>,
    nodes: Vec<AxNode>,
) -> Option<NativeMeetingRoot> {
    if *platform == MeetingPlatform::Webex
        && window_title.as_deref().is_some_and(|title| {
            title
                .trim()
                .eq_ignore_ascii_case("Webex multitasking floating window")
        })
    {
        return None;
    }

    native_meeting_window_is_validated(platform, &nodes).then_some(NativeMeetingRoot {
        window_title,
        nodes,
    })
}

#[cfg(test)]
fn native_meeting_window_is_validated(platform: &MeetingPlatform, nodes: &[AxNode]) -> bool {
    match platform {
        MeetingPlatform::Zoom => {
            nodes.iter().any(is_zoom_meeting_scope_node)
                && nodes
                    .iter()
                    .any(|node| is_platform_active_call_control(platform, node))
        }
        MeetingPlatform::Discord => nodes.iter().any(|node| {
            node_labels(node).any(|label| label.trim().eq_ignore_ascii_case("voice connected"))
        }),
        MeetingPlatform::MicrosoftTeams => {
            nodes
                .iter()
                .any(|node| is_platform_active_call_control(platform, node))
                || teams_has_active_call_evidence(nodes)
        }
        MeetingPlatform::Webex => nodes
            .iter()
            .any(|node| is_platform_active_call_control(platform, node)),
        MeetingPlatform::GoogleMeet | MeetingPlatform::Unknown => false,
        MeetingPlatform::Slack => slack_huddle_context(nodes).is_some(),
    }
}

#[cfg(test)]
fn scoped_meeting_is_active(
    platform: &MeetingPlatform,
    nodes: &[AxNode],
    native_scope: bool,
) -> bool {
    if native_scope {
        native_meeting_window_is_validated(platform, nodes)
    } else {
        nodes
            .iter()
            .any(|node| is_platform_active_call_control(platform, node))
    }
}

#[cfg(test)]
fn browser_window_has_provider_signal(url: Option<&str>, title: Option<&str>) -> bool {
    browser_platform_from_url(url).is_some()
        || title.is_some_and(|title| !browser_title_platform_signals(title).is_empty())
}

#[cfg(test)]
fn unique_matching_index<'a>(
    nodes: impl Iterator<Item = (usize, &'a AxNode)>,
    predicate: impl Fn(&AxNode) -> bool,
) -> UniqueMatch {
    let mut found = None;
    for (index, node) in nodes {
        if !predicate(node) {
            continue;
        }
        if found.is_some() {
            return UniqueMatch::Ambiguous;
        }
        found = Some(index);
    }

    found.map_or(UniqueMatch::Missing, UniqueMatch::One)
}

#[cfg(test)]
fn inspection_label(node: &AxNode) -> Option<String> {
    node.title
        .clone()
        .or_else(|| node.placeholder.clone())
        .or_else(|| node.description.clone())
}

fn slack_huddle_context(nodes: &[AxNode]) -> Option<(String, String)> {
    let has_leave_control = nodes.iter().any(is_enabled_slack_leave_control);
    if !has_leave_control {
        return None;
    }

    if let Some(context) = nodes.iter().find_map(|node| {
        node_labels(node).find_map(|label| {
            slack_huddle_channel_from_label(label).map(|channel| (label.to_string(), channel))
        })
    }) {
        return Some(context);
    }

    None
}

fn slack_huddle_channel_from_label(label: &str) -> Option<String> {
    const PREFIX: &str = "huddle in ";

    let label = label.trim();
    let lower = label.to_ascii_lowercase();
    let start = lower.find(PREFIX)? + PREFIX.len();
    let mut channel = label[start..].trim();

    for suffix in [" (private channel)", " - slack", " | slack", " — slack"] {
        if channel.to_ascii_lowercase().ends_with(suffix) {
            channel = channel[..channel.len() - suffix.len()].trim_end();
            break;
        }
    }

    (!channel.is_empty()).then_some(channel.to_string())
}

fn is_enabled_slack_leave_control(node: &AxNode) -> bool {
    matches!(node.role.as_deref(), Some("AXButton") | Some("AXMenuItem"))
        && node.enabled != Some(false)
        && node_labels(node).any(|label| label.trim().eq_ignore_ascii_case("leave huddle"))
}

fn is_slack_huddle_composer(node: &AxNode, channel: &str) -> bool {
    let expected = format!("message to {channel}");
    matches!(
        node.role.as_deref(),
        Some("AXTextArea") | Some("AXTextField")
    ) && node.enabled != Some(false)
        && node.settable_value
        && node_labels(node).any(|label| label.trim().eq_ignore_ascii_case(&expected))
}

#[cfg(test)]
fn slack_thread_container_path<'a>(
    ancestors: &'a [AxAncestor],
    channel: &str,
) -> Option<&'a [usize]> {
    ancestors.iter().rev().find_map(|ancestor| {
        ancestor
            .labels
            .iter()
            .find(|label| is_slack_thread_container_label(label, channel))
            .map(|_| ancestor.path.as_slice())
    })
}

fn is_slack_thread_container_label(label: &str, channel: &str) -> bool {
    let label = label.trim().to_ascii_lowercase();
    let expected = format!("thread in {}", channel.trim()).to_ascii_lowercase();
    label == expected || label.starts_with(&format!("{expected} ("))
}

#[cfg(test)]
fn is_slack_huddle_composer_in_thread(
    node: &AxNode,
    ancestors: &[AxAncestor],
    channel: &str,
) -> bool {
    is_slack_huddle_composer(node, channel)
        && slack_thread_container_path(ancestors, channel).is_some()
}

#[cfg(test)]
fn is_slack_send_now_in_thread(
    node: &AxNode,
    ancestors: &[AxAncestor],
    channel: &str,
    thread_path: &[usize],
) -> bool {
    is_slack_send_now_button(node)
        && slack_thread_container_path(ancestors, channel) == Some(thread_path)
}

#[cfg(test)]
fn is_slack_thread_control(node: &AxNode) -> bool {
    matches!(node.role.as_deref(), Some("AXButton") | Some("AXMenuItem"))
        && node.enabled != Some(false)
        && node_labels(node).any(|label| label.trim().eq_ignore_ascii_case("show/hide thread"))
}

#[cfg(test)]
fn is_slack_send_now_button(node: &AxNode) -> bool {
    matches!(node.role.as_deref(), Some("AXButton") | Some("AXMenuItem"))
        && node.enabled != Some(false)
        && node_labels(node).any(|label| label.trim().eq_ignore_ascii_case("send now"))
}

#[cfg(test)]
fn has_nonempty_draft(node: &AxNode) -> bool {
    node.value
        .as_ref()
        .is_some_and(|value| !value.trim().is_empty())
}

#[cfg(test)]
fn chat_input_is_owned(current_value: &str, injected_message: &str) -> bool {
    current_value == injected_message
}

#[cfg(test)]
mod tests;
