mod windows;

pub use windows::*;

const SELF_APP_NAMES: &[&str] = &[
    "anarlog",
    "anarlog dev",
    "anarlog staging",
    "anarlog nightly",
    "hyprnote",
    "hyprnote staging",
    "hyprnote nightly",
    "char",
    "char staging",
    "char nightly",
];

fn is_self_app(app: &InstalledApp) -> bool {
    let id = app.id.trim().to_ascii_lowercase();
    let name = app.name.trim().to_ascii_lowercase();

    SELF_APP_NAMES.contains(&id.as_str()) || SELF_APP_NAMES.contains(&name.as_str())
}

pub fn mic_app_id(id: &str) -> &str {
    if id.eq_ignore_ascii_case("com.microsoft.teams2.modulehost") {
        crate::meeting_automation::NativeMeetingApp::Teams.bundle_id()
    } else {
        id
    }
}

pub fn list_mic_using_apps() -> Result<Vec<InstalledApp>, crate::Error> {
    let apps = windows::list_mic_using_apps()?;
    Ok(apps.into_iter().filter(|app| !is_self_app(app)).collect())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> InstalledApp {
        InstalledApp {
            id: id.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn is_self_app_matches_only_anarlog_identities() {
        for (id, name, expected) in [
            ("anarlog", "Anarlog", true),
            ("anarlog", "anarlog", true),
            ("hyprnote", "Hyprnote Staging", true),
            ("char", "Char Nightly", true),
            ("windows:hkcu:anarlog", "Anarlog", true),
            ("teams", "Microsoft Teams", false),
            ("chrome", "Google Chrome", false),
            ("charity", "Charity", false),
            ("character", "Character Animator", false),
        ] {
            assert_eq!(
                is_self_app(&app(id, name)),
                expected,
                "is_self_app({id:?}, {name:?})"
            );
        }
    }
}
