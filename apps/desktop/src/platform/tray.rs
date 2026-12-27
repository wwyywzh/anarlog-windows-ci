use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use desktop_runtime::{Result, ServiceError};

const TRAY_ID: &str = "anlg-tray";

static VISIBLE: AtomicBool = AtomicBool::new(true);

pub fn set_visible(visible: bool) {
    VISIBLE.store(visible, Ordering::Relaxed);
}

type Quit = Box<dyn Fn() + Send>;
type MenuEvents = (
    std::sync::mpsc::Sender<tray_icon::menu::MenuEvent>,
    std::sync::Mutex<std::sync::mpsc::Receiver<tray_icon::menu::MenuEvent>>,
);

static QUIT: std::sync::Mutex<Option<Quit>> = std::sync::Mutex::new(None);
static MENU_EVENTS: std::sync::LazyLock<MenuEvents> = std::sync::LazyLock::new(|| {
    let (sender, receiver) = std::sync::mpsc::channel();
    (sender, std::sync::Mutex::new(receiver))
});

pub fn on_quit(quit: impl Fn() + Send + 'static) {
    *QUIT.lock().unwrap_or_else(|error| error.into_inner()) = Some(Box::new(quit));
}

pub(crate) fn menu_event(event: tray_icon::menu::MenuEvent) {
    if event.id.0 == QUIT_ID
        && let Some(quit) = &*QUIT.lock().unwrap_or_else(|error| error.into_inner())
    {
        quit();
        return;
    }
    let _ = MENU_EVENTS.0.send(event);
}

const QUIT_ID: &str = "anlg_tray_quit";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    StartMeeting,
    Settings,
    Hide,
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayState {
    pub recording: bool,
    pub degraded: bool,
    pub recording_title: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIcon {
    Default,
    Degraded,
    Recording(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrayItem {
    Heading(String),
    Item {
        id: String,
        label: String,
        enabled: bool,
    },
    Check {
        id: String,
        label: String,
        checked: bool,
    },
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrayModel {
    pub items: Vec<TrayItem>,
    pub title: Option<String>,
    pub icon: TrayIcon,
}

const RECORDING_FRAME_MS: f64 = 250.0;

pub fn version_label() -> String {
    use crate::platform::package;
    format!(
        "v{} ({})",
        package::VERSION,
        package::tray_channel(package::channel())
    )
}

fn item(id: &str, label: impl Into<String>, enabled: bool) -> TrayItem {
    TrayItem::Item {
        id: id.into(),
        label: label.into(),
        enabled,
    }
}

impl TrayModel {
    pub fn new(state: &TrayState, now_ms: f64) -> Self {
        Self::new_for_locale(state, now_ms, crate::i18n::active_locale())
    }

    pub fn new_for_locale(state: &TrayState, now_ms: f64, locale: &str) -> Self {
        let tr = |msgid: &str| crate::i18n::t_for(locale, msgid);
        let items = vec![
            item("anlg_tray_open", tr("Open Anarlog"), true),
            item(
                "anlg_tray_start",
                tr("Start a new meeting"),
                !state.recording,
            ),
            item("anlg_tray_settings", tr("Settings"), true),
            TrayItem::Separator,
            item("anlg_tray_version", version_label(), false),
            TrayItem::Separator,
            item("anlg_tray_hide", tr("Hide"), true),
            item("anlg_tray_quit", tr("Quit"), true),
        ];
        let icon = if state.recording && !state.degraded {
            TrayIcon::Recording((now_ms / RECORDING_FRAME_MS) as usize % RECORDING_FRAMES.len())
        } else if state.degraded {
            TrayIcon::Degraded
        } else {
            TrayIcon::Default
        };
        let title = if state.recording {
            state
                .recording_title
                .as_deref()
                .filter(|title| !title.is_empty())
                .map(str::to_owned)
        } else {
            None
        };
        Self { items, title, icon }
    }
}

pub fn action_for(model: &TrayModel, id: &str) -> Option<TrayAction> {
    let enabled = model.items.iter().any(|item| match item {
        TrayItem::Item {
            id: item, enabled, ..
        } => item == id && *enabled,
        TrayItem::Check { id: item, .. } => item == id,
        _ => false,
    });
    if !enabled {
        return None;
    }
    Some(match id {
        "anlg_tray_open" => TrayAction::Open,
        "anlg_tray_start" => TrayAction::StartMeeting,
        "anlg_tray_settings" => TrayAction::Settings,
        "anlg_tray_hide" => TrayAction::Hide,
        QUIT_ID => TrayAction::Quit,
        _ => return None,
    })
}

const RECORDING_FRAMES: [&[u8]; 3] = [
    include_bytes!("../../assets/tray/tray_recording_0.png"),
    include_bytes!("../../assets/tray/tray_recording_1.png"),
    include_bytes!("../../assets/tray/tray_recording_2.png"),
];

fn icon_bytes(icon: TrayIcon) -> &'static [u8] {
    match icon {
        TrayIcon::Default => include_bytes!("../../assets/tray/tray_default.png"),
        TrayIcon::Degraded => include_bytes!("../../assets/tray/tray_degraded.png"),
        TrayIcon::Recording(frame) => RECORDING_FRAMES[frame % RECORDING_FRAMES.len()],
    }
}

fn failure(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::Failed(error.to_string().into())
}

fn native_icon(icon: TrayIcon) -> Result<tray_icon::Icon> {
    let image = image::load_from_memory(icon_bytes(icon))
        .map_err(failure)?
        .into_rgba8();
    let (width, height) = image.dimensions();
    tray_icon::Icon::from_rgba(image.into_raw(), width, height).map_err(failure)
}

enum LiveItem {
    Item(tray_icon::menu::MenuItem),
    Check(tray_icon::menu::CheckMenuItem),
}

struct LiveMenu {
    items: Vec<TrayItem>,
    live: Vec<Option<LiveItem>>,
}

fn same_layout(a: &[TrayItem], b: &[TrayItem]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (TrayItem::Heading(_), TrayItem::Heading(_))
            | (TrayItem::Separator, TrayItem::Separator) => true,
            (TrayItem::Item { id: a, .. }, TrayItem::Item { id: b, .. })
            | (TrayItem::Check { id: a, .. }, TrayItem::Check { id: b, .. }) => a == b,
            _ => false,
        })
}

fn same_row(a: &TrayItem, b: &TrayItem) -> bool {
    match (a, b) {
        (TrayItem::Item { id: a, .. }, TrayItem::Item { id: b, .. })
        | (TrayItem::Check { id: a, .. }, TrayItem::Check { id: b, .. }) => a == b,
        _ => false,
    }
}

impl LiveMenu {
    fn refresh(&mut self, items: &[TrayItem]) -> bool {
        let same = same_layout(&self.items, items);
        for (index, (live, old)) in self.live.iter().zip(&mut self.items).enumerate() {
            let new = if same {
                items.get(index)
            } else {
                items.iter().find(|new| same_row(old, new))
            };
            let Some(new) = new.filter(|new| *new != old) else {
                continue;
            };
            match (live, new) {
                (Some(LiveItem::Item(item)), TrayItem::Heading(label)) => item.set_text(label),
                (Some(LiveItem::Item(item)), TrayItem::Item { label, enabled, .. }) => {
                    item.set_text(label);
                    item.set_enabled(*enabled);
                }
                (Some(LiveItem::Check(item)), TrayItem::Check { label, checked, .. }) => {
                    item.set_text(label);
                    item.set_checked(*checked);
                }
                _ => {}
            }
            *old = new.clone();
        }
        same
    }
}

fn native_menu(items: &[TrayItem]) -> Result<(tray_icon::menu::Menu, LiveMenu)> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    let mut live = Vec::with_capacity(items.len());
    for (index, entry) in items.iter().enumerate() {
        let appended = match entry {
            TrayItem::Heading(label) => {
                let item = MenuItem::with_id(
                    format!("anlg_tray_section_{index}"),
                    label,
                    false,
                    None,
                );
                let appended = menu.append(&item);
                live.push(Some(LiveItem::Item(item)));
                appended
            }
            TrayItem::Item { id, label, enabled } => {
                let item = MenuItem::with_id(id.as_str(), label, *enabled, None);
                let appended = menu.append(&item);
                live.push(Some(LiveItem::Item(item)));
                appended
            }
            TrayItem::Check { id, label, checked } => {
                let item = CheckMenuItem::with_id(id.as_str(), label, true, *checked, None);
                let appended = menu.append(&item);
                live.push(Some(LiveItem::Check(item)));
                appended
            }
            TrayItem::Separator => {
                live.push(None);
                menu.append(&PredefinedMenuItem::separator())
            }
        };
        appended.map_err(failure)?;
    }
    Ok((
        menu,
        LiveMenu {
            items: items.to_vec(),
            live,
        },
    ))
}

pub trait TrayAdapter {
    fn update(&mut self, model: &TrayModel) -> Result<()>;
}

#[derive(Default)]
struct Menus {
    attached: Option<LiveMenu>,
}

thread_local! {
    static MENUS: std::cell::RefCell<Menus> = std::cell::RefCell::new(Menus::default());
}

pub struct NativeTray {
    icon: tray_icon::TrayIcon,
    model: Option<TrayModel>,
    visible: Cell<bool>,
}

impl NativeTray {
    pub fn new() -> Result<Self> {
        Self::build_native()
    }

    fn build_native() -> Result<Self> {
        let builder = tray_icon::TrayIconBuilder::new()
            .with_id(TRAY_ID)
            .with_tooltip("Anarlog")
            .with_menu_on_left_click(false);
        let icon = native_icon(TrayIcon::Default)?;
        let builder = builder.with_icon(icon);
        let icon = builder.build().map_err(failure)?;
        tray_icon::menu::MenuEvent::set_event_handler(Some(Arc::new(menu_event)));
        Ok(Self {
            icon,
            model: None,
            visible: Cell::new(true),
        })
    }

    pub fn poll(&self) -> Vec<TrayAction> {
        let visible = VISIBLE.load(Ordering::Relaxed);
        if self.visible.get() != visible && self.icon.set_visible(visible).is_ok() {
            self.visible.set(visible);
        }
        let mut actions = Vec::new();
        for event in tray_icon::TrayIconEvent::receiver().try_iter().take(64) {
            if matches!(
                event,
                tray_icon::TrayIconEvent::DoubleClick {
                    button: tray_icon::MouseButton::Left,
                    ..
                }
            ) {
                actions.push(TrayAction::Open);
            }
        }
        let Some(model) = &self.model else {
            return actions;
        };
        actions.extend(
            MENU_EVENTS
                .1
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .try_iter()
                .take(64)
                .filter_map(|event| action_for(model, &event.id.0)),
        );
        actions
    }
}

impl TrayAdapter for NativeTray {
    fn update(&mut self, model: &TrayModel) -> Result<()> {
        let previous = self.model.as_ref();
        if previous.map(|previous| &previous.items) != Some(&model.items) {
            MENUS.with(|menus| -> Result<()> {
                let mut menus = menus.borrow_mut();
                let menus = &mut *menus;
                let current = menus
                    .attached
                    .as_mut()
                    .is_some_and(|live| live.refresh(&model.items));
                if current {
                    return Ok(());
                }
                let (menu, live) = native_menu(&model.items)?;
                self.icon.set_menu(Some(Box::new(menu)));
                menus.attached = Some(live);
                Ok(())
            })?;
        }
        if previous.map(|previous| &previous.title) != Some(&model.title) {
            let tooltip = match model.title.as_deref() {
                Some(title) if !title.is_empty() => format!("Anarlog — {title}"),
                _ => "Anarlog".to_string(),
            };
            let _ = self.icon.set_tooltip(Some(tooltip));
        }
        if previous.map(|previous| previous.icon) != Some(model.icon) {
            let icon = native_icon(model.icon)?;
            let result = self.icon.set_icon(Some(icon));
            result.map_err(failure)?;
        }
        self.model = Some(model.clone());
        Ok(())
    }
}

pub fn pump_native_events() {}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_disables_start_while_recording_and_shows_the_recording_icon() {
        let idle = TrayState::default();
        let model = TrayModel::new(&idle, 0.);
        assert_eq!(model.icon, TrayIcon::Default);
        assert_eq!(
            action_for(&model, "anlg_tray_start"),
            Some(TrayAction::StartMeeting)
        );
        assert_eq!(action_for(&model, "anlg_tray_version"), None);

        let recording = TrayState {
            recording: true,
            ..idle
        };
        let model = TrayModel::new(&recording, 600.);
        assert_eq!(model.icon, TrayIcon::Recording(2));
        assert_eq!(action_for(&model, "anlg_tray_start"), None);
    }

    #[test]
    fn tray_builds_localized_labels_for_locale() {
        let state = TrayState::default();
        let en = TrayModel::new_for_locale(&state, 0., "en");
        let ko = TrayModel::new_for_locale(&state, 0., "ko");
        fn label<'a>(model: &'a TrayModel, target_id: &str) -> Option<&'a str> {
            model.items.iter().find_map(|item| match item {
                TrayItem::Item { id, label, .. } if id == target_id => Some(label.as_str()),
                TrayItem::Check { id, label, .. } if id == target_id => Some(label.as_str()),
                _ => None,
            })
        }
        assert_eq!(label(&en, "anlg_tray_settings"), Some("Settings"));
        assert_eq!(label(&ko, "anlg_tray_settings"), Some("설정"));
        assert_eq!(label(&ko, "anlg_tray_open"), Some("Anarlog 열기"));
        assert_eq!(label(&ko, "anlg_tray_start"), Some("새 회의 시작"));
        assert_eq!(label(&en, "anlg_tray_hide"), Some("Hide"));
        assert_eq!(label(&en, "anlg_tray_quit"), Some("Quit"));
        assert_eq!(action_for(&en, "anlg_tray_hide"), Some(TrayAction::Hide));
        assert_eq!(action_for(&en, "anlg_tray_quit"), Some(TrayAction::Quit));
        assert_eq!(label(&ko, "anlg_tray_hide"), Some("가리기"));
        assert_eq!(label(&ko, "anlg_tray_quit"), Some("종료"));
        assert_ne!(
            label(&ko, "anlg_tray_settings"),
            label(&en, "anlg_tray_settings")
        );
    }


}
