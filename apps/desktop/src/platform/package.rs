use std::path::{Path, PathBuf};

use anlg_desktop_identity::Channel;

pub const VERSION: &str = version(option_env!("APP_VERSION"), env!("CARGO_PKG_VERSION"));

const fn version(release: Option<&'static str>, cargo: &'static str) -> &'static str {
    match release {
        Some(release) if !release.is_empty() => release,
        _ => cargo,
    }
}

pub fn channel() -> Option<Channel> {
    crate::launch::COMPILED_CHANNEL.and_then(Channel::from_name)
}

const SANDBOX_ID: &str = "com.anarlog.gpui.sandbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppIds {
    pub app_user_model_id: &'static str,
    pub window_class: &'static str,
    pub name: &'static str,
}

impl AppIds {
    pub fn current() -> Self {
        Self::of(channel())
    }

    pub fn of(channel: Option<Channel>) -> Self {
        match channel {
            Some(channel) => Self {
                app_user_model_id: channel.identifier(),
                window_class: channel.executable(),
                name: channel.product_name(),
            },
            None => Self {
                app_user_model_id: SANDBOX_ID,
                window_class: SANDBOX_ID,
                name: "Anarlog GPUI",
            },
        }
    }
}

pub fn window_app_id() -> Option<String> {
    Some(AppIds::current().window_class.into())
}

pub fn tray_channel(channel: Option<Channel>) -> &'static str {
    match channel {
        Some(Channel::Stable) => "stable",
        Some(Channel::Staging) => "staging",
        _ => "dev",
    }
}

pub fn report() -> serde_json::Value {
    let exe = std::env::current_exe().ok();
    let resources = exe.as_deref().and_then(Resources::installed);
    serde_json::json!({
        "channel": channel().map(Channel::name),
        "version": VERSION,
        "bundle_type": bundle_type().map(|kind| format!("{kind:?}")),
        "resources": resources.as_ref().map(|resources| &resources.dir),
        "executables": resources.as_ref().map(|resources| &resources.executables),
    })
}

#[used]
static mut BUNDLE_TYPE: &str = "__TAURI_BUNDLE_TYPE_VAR_UNK";

const BUNDLE_TYPE_PREFIX: &str = "__TAURI_BUNDLE_TYPE_VAR_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleType {
    Nsis,
    Msi,
}

pub fn bundle_type() -> Option<BundleType> {
    let marker = unsafe { std::ptr::read_volatile(&raw const BUNDLE_TYPE) };
    bundle_type_of(marker)
}

fn bundle_type_of(marker: &str) -> Option<BundleType> {
    match marker.strip_prefix(BUNDLE_TYPE_PREFIX) {
        Some("NSS") => Some(BundleType::Nsis),
        Some("MSI") => Some(BundleType::Msi),
        _ => None,
    }
}

pub fn launch_executable() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resources {
    dir: PathBuf,
    executables: PathBuf,
}

impl Resources {
    pub fn current() -> Option<Self> {
        if let Some(dir) = std::env::var_os("ANARLOG_NATIVE_RESOURCES") {
            let dir = PathBuf::from(dir);
            return Some(Self {
                executables: dir.clone(),
                dir,
            });
        }
        let exe = std::env::current_exe().ok()?;
        if cfg!(debug_assertions) {
            return Some(Self {
                dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/resources"),
                executables: exe.parent()?.to_owned(),
            });
        }
        Self::installed(&exe)
    }

    pub fn installed(exe: &Path) -> Option<Self> {
        let executables = exe.parent()?.to_owned();
        Some(Self {
            dir: executables.clone(),
            executables,
        })
    }

    pub fn notification_icons(&self) -> PathBuf {
        self.dir.join("notification-icons")
    }

    pub fn executable(&self, name: &str) -> PathBuf {
        self.executables.join(format!("{name}.exe"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_version_comes_from_the_build_environment() {
        assert_eq!(version(Some("1.5.0"), "0.1.0"), "1.5.0");
        assert_eq!(version(Some(""), "0.1.0"), "0.1.0");
        assert_eq!(version(None, "0.1.0"), "0.1.0");
    }

    #[test]
    fn the_bundlers_marker_is_in_the_binary_once_and_reads_as_its_package() {
        let _ = std::hint::black_box(bundle_type());
        let marker = format!("{BUNDLE_TYPE_PREFIX}UNK");
        let binary = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let copies = regex::bytes::Regex::new(&regex::escape(&marker))
            .unwrap()
            .find_iter(&binary)
            .count();
        assert_eq!(copies, 1, "the bundler patches the first copy it finds");

        let patched = |kind: &str| bundle_type_of(&format!("{BUNDLE_TYPE_PREFIX}{kind}"));
        assert_eq!(patched("DEB"), None);
        assert_eq!(patched("APP"), None);
        assert_eq!(patched("NSS"), Some(BundleType::Nsis));
        assert_eq!(patched("MSI"), Some(BundleType::Msi));
        assert_eq!(patched("UNK"), None);
    }
}
