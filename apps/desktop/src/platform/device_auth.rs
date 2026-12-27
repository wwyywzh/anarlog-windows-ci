use std::sync::Arc;

use futures::channel::oneshot;

pub const CHANGE_LOCK_SETTINGS: &str = "change lock settings";

pub trait DeviceAuth: Send + Sync {
    fn available(&self) -> bool;
    fn authenticate(&self, reason: &str) -> oneshot::Receiver<bool>;
}

#[derive(Clone)]
pub struct Installed(pub Arc<dyn DeviceAuth>);

impl gpui::Global for Installed {}

pub fn available(cx: &gpui::App) -> bool {
    cx.try_global::<Installed>()
        .is_some_and(|auth| auth.0.available())
}

pub fn authenticate(reason: &str, cx: &gpui::App) -> oneshot::Receiver<bool> {
    match cx.try_global::<Installed>() {
        Some(auth) => {
            let locale = crate::i18n::current_locale(cx);
            auth.0.authenticate(&crate::i18n::t_for(locale, reason))
        }
        None => {
            let (sender, receiver) = oneshot::channel();
            let _ = sender.send(false);
            receiver
        }
    }
}

pub struct NativeDeviceAuth;

impl DeviceAuth for NativeDeviceAuth {
    fn available(&self) -> bool {
        false
    }

    fn authenticate(&self, reason: &str) -> oneshot::Receiver<bool> {
        let _ = reason;
        let (sender, receiver) = oneshot::channel();
        let _ = sender.send(false);
        receiver
    }
}
