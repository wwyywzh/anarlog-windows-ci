pub mod data;
pub mod export;
pub mod models;
pub mod storage;
#[cfg(test)]
mod tests;
mod transcript;
pub mod view;
pub mod whisper;

use std::{path::PathBuf, sync::Arc};

use desktop_runtime::{Result, RuntimeHandle, ServiceError};
use futures::future::BoxFuture;

use super::services::{
    Action, Field, Mutation, Operation, Outcome, Panel, ProductServices, Request, Row, Surface,
};
use crate::platform::permissions::{NativePermissions, Permission, Status};

pub const PERMISSION_ALLOWED: &str = "Allowed";
pub const PERMISSION_NOT_REQUIRED: &str = "Not required";

pub fn failure(error: impl std::fmt::Display) -> ServiceError {
    ServiceError::Failed(error.to_string().into())
}

pub trait HostEffects: Send + Sync {
    fn flush_drafts(&self) -> BoxFuture<'static, Result<()>>;
    fn pause_writers(&self) -> BoxFuture<'static, Result<()>>;
    fn resume_writers(&self) -> BoxFuture<'static, Result<()>>;
    fn relaunch(&self) -> BoxFuture<'static, Result<()>>;
    fn use_model(
        &self,
        model: anlg_local_model::LocalModel,
        endpoint: String,
    ) -> BoxFuture<'static, Result<()>>;
}

#[derive(Clone)]
pub struct LocalServices {
    pub runtime: RuntimeHandle,
    pub host: Arc<dyn HostEffects>,
    pub permissions: NativePermissions,
    pub models: Arc<models::ModelService>,
    pub storage_root: PathBuf,
    pub database_dir: PathBuf,
    pub storage_pointer: Option<PathBuf>,
}

impl ProductServices for LocalServices {
    fn storage_locations(&self) -> Option<super::services::StorageLocations> {
        Some(super::services::StorageLocations {
            data_dir: self.storage_root.clone(),
            database_dir: self.database_dir.clone(),
        })
    }

    fn load(&self, surface: Surface, request: Request) -> BoxFuture<'static, Result<Panel>> {
        let this = self.clone();
        Box::pin(async move {
            this.runtime
                .clone()
                .service(move |services| async move {
                    tokio::select! {
                        biased;
                        _ = services.shutdown_requested.cancelled() => Err(ServiceError::Cancelled),
                        panel = this.load_local(surface, request) => panel,
                    }
                })?
                .receive()
                .await
        })
    }

    fn perform(
        &self,
        surface: Surface,
        request: Request,
        mutation: Mutation,
    ) -> BoxFuture<'static, Result<Outcome>> {
        let this = self.clone();
        Box::pin(async move {
            this.runtime
                .clone()
                .service(
                    move |_| async move { this.perform_local(surface, request, mutation).await },
                )?
                .receive()
                .await
        })
    }
}

impl LocalServices {
    async fn load_local(&self, surface: Surface, request: Request) -> Result<Panel> {
        if request.cancel.is_cancelled() {
            return Err(ServiceError::Cancelled);
        }
        let mut rows = Vec::new();
        let mut actions = Vec::new();
        let mut fields = Vec::new();
        let mut permissions_ready = false;
        match surface {
            Surface::Permissions => {
                let permissions = self.permissions.clone();
                let states = tokio::task::spawn_blocking(move || permission_rows(&permissions))
                    .await
                    .map_err(failure)?;
                permissions_ready = states
                    .iter()
                    .all(|(_, _, status)| matches!(status, Status::Granted | Status::NotRequired));
                for (id, title, status) in states {
                    let detail = match status {
                        Status::Granted => PERMISSION_ALLOWED.into(),
                        Status::NotRequired => PERMISSION_NOT_REQUIRED.into(),
                        Status::Denied(error) => error,
                    };
                    rows.push(row(&id, title, &detail));
                    actions.push(operation(
                        &format!("{id}:request"),
                        "Allow access",
                        Action::RequestPermission,
                        Some(&id),
                    ));
                    actions.push(operation(
                        &format!("{id}:settings"),
                        "Open System Settings",
                        Action::OpenPermissionSettings,
                        Some(&id),
                    ));
                }
            }
            Surface::Exports => {
                rows.push(row("formats", "Export meeting", "Export your summary, memo and transcript. Canonical JSON preserves unknown document nodes and original transcript data."));
                fields.extend([
                    field("format", "Format", "pdf"),
                    field("memo", "Include memo", "false"),
                    field("summary", "Include summary", "true"),
                    field("transcript", "Include transcript", "false"),
                ]);
                actions.push(operation("export", "Export", Action::Export, None));
            }
            Surface::Models => {
                let prefs = crate::meeting::config::preferences(&self.runtime).await?;
                let stt_provider = prefs.text("current_stt_provider");
                let stt_model = prefs.text("current_stt_model");
                let llm_provider = prefs.text("current_llm_provider");
                let llm_model = prefs.text("current_llm_model");
                for model in models::ModelService::registry() {
                    let state = self.models.state(model.clone()).await?;
                    if state.unavailable == Some(models::NOT_IN_BUILD) && !state.installed {
                        continue;
                    }
                    let id = model.cli_name();
                    let in_process = matches!(
                        &model,
                        anlg_local_model::LocalModel::Soniqo(_)
                            | anlg_local_model::LocalModel::AppleSpeech(_)
                            | anlg_local_model::LocalModel::Whisper(_)
                    );
                    let selected = match &model {
                        anlg_local_model::LocalModel::Soniqo(_) => {
                            matches!(stt_provider.as_str(), "soniqo" | "anarlog" | "hyprnote")
                                && stt_model == id
                        }
                        anlg_local_model::LocalModel::AppleSpeech(_) => {
                            matches!(
                                stt_provider.as_str(),
                                "apple_speech" | "apple-speech" | "anarlog" | "hyprnote"
                            ) && stt_model == id
                        }
                        anlg_local_model::LocalModel::Whisper(_) => {
                            stt_provider == "local_file" && stt_model == id
                        }
                        anlg_local_model::LocalModel::GgufLlm(_) => {
                            llm_provider == "local" && llm_model == id
                        }
                        _ => false,
                    };
                    let progress = match &state.progress {
                        Some(anlg_model_downloader::DownloadStatus::Downloading(percent)) => {
                            format!(" · Downloading {percent}%")
                        }
                        Some(anlg_model_downloader::DownloadStatus::Failed(error)) => {
                            format!(" · {error}")
                        }
                        _ => String::new(),
                    };
                    rows.push(row(
                        id,
                        &model.display_name(),
                        &format!(
                            "{} · {}{}{}",
                            model.description(),
                            if let Some(reason) = state.unavailable {
                                reason
                            } else if state.installed {
                                "Downloaded"
                            } else {
                                "Not downloaded"
                            },
                            if in_process && state.in_use {
                                " · In use"
                            } else if in_process && state.installed && selected {
                                " · Active"
                            } else if state.running {
                                " · Running"
                            } else {
                                ""
                            },
                            progress
                        ),
                    ));
                    let mut available = Vec::new();
                    if state.running {
                        available.push(("stop", "Stop", Action::StopModel));
                    } else if state.installed {
                        if !in_process || !selected {
                            available.push((
                                if in_process { "use" } else { "start" },
                                if in_process { "Use" } else { "Start" },
                                Action::StartModel,
                            ));
                        }
                        available.push(("delete", "Delete", Action::DeleteModel));
                    } else {
                        available.push(("download", "Download", Action::DownloadModel));
                        if matches!(
                            state.progress,
                            Some(anlg_model_downloader::DownloadStatus::Downloading(_))
                        ) {
                            available.push(("cancel", "Cancel download", Action::CancelDownload));
                        }
                    }
                    for (suffix, label, action) in available {
                        let mut op = operation(&format!("{id}:{suffix}"), label, action, Some(id));
                        if let Some(reason) = state.unavailable
                            && op.action != Action::DeleteModel
                        {
                            op.disabled_reason = Some(reason.into());
                        } else if state.in_use
                            && matches!(
                                op.action,
                                Action::DeleteModel | Action::CancelDownload | Action::StartModel
                            )
                        {
                            op.disabled_reason = Some(
                                "Finish the active recording before changing or deleting this model"
                                    .into(),
                            );
                        }
                        actions.push(op);
                    }
                }
            }
            Surface::Storage => {
                rows.push(row(
                    "storage",
                    "Where your notes and recordings are stored",
                    &self.storage_root.display().to_string(),
                ));
                if self.storage_pointer.is_some() {
                    rows.push(row("safe-copy","Change storage location","Copies and validates your data before switching. Original files remain available for rollback."));
                    actions.push(operation("move", "Change", Action::MoveStorage, None));
                }
            }
        }
        Ok(Panel {
            scope: request.scope,
            status: "".into(),
            rows: rows.into(),
            fields: fields.into(),
            operations: actions.into(),
            permissions_ready,
        })
    }

    async fn perform_local(
        &self,
        surface: Surface,
        request: Request,
        mutation: Mutation,
    ) -> Result<Outcome> {
        if request.cancel.is_cancelled() {
            return Err(ServiceError::Cancelled);
        }
        let target = mutation.operation.target_id.as_deref().unwrap_or("");
        match (surface, &mutation.operation.action) {
            (Surface::Permissions, Action::RequestPermission | Action::OpenPermissionSettings) => {
                let permission = permission(target)?;
                let native = self.permissions.clone();
                let settings = mutation.operation.action == Action::OpenPermissionSettings;
                tokio::task::spawn_blocking(move || {
                    if settings {
                        return native.open_settings(permission);
                    }
                    match native.request(permission) {
                        Status::Denied(error) => Err(failure(error)),
                        _ => Ok(()),
                    }
                })
                .await
                .map_err(failure)??;
            }
            (Surface::Exports, Action::Export) => {
                self.host.flush_drafts().await?;
                let id = request
                    .scope
                    .session_id
                    .ok_or_else(|| failure("Open a meeting before exporting"))?;
                let options = export::ExportOptions {
                    format: match field_value(&mutation, "format") {
                        "pdf" => export::Format::Pdf,
                        "md" => export::Format::Markdown,
                        "txt" => export::Format::Text,
                        "org" => export::Format::Org,
                        "json" => export::Format::Canonical,
                        _ => return Err(failure("Unknown export format")),
                    },
                    memo: field_value(&mutation, "memo") == "true",
                    summary: field_value(&mutation, "summary") != "false",
                    transcript: field_value(&mutation, "transcript") == "true",
                    summary_id: None,
                };
                let meeting = data::snapshot(&self.runtime, id).await?;
                let file = crate::platform::os::dialog(|| {
                    crate::platform::os::file_dialog()
                        .set_title("Export meeting")
                        .set_file_name(format!(
                            "{}.{}",
                            anlg_meeting_import::safe_file_component(meeting.title()),
                            options.format.extension()
                        ))
                        .add_filter("Export", &[options.format.extension()])
                        .save_file()
                })
                .await
                .ok_or(ServiceError::Cancelled)?;
                if request.cancel.is_cancelled() {
                    return Err(ServiceError::Cancelled);
                }
                tokio::task::spawn_blocking(move || {
                    export::export(&meeting, &options, file.path())
                })
                .await
                .map_err(failure)??;
            }
            (Surface::Models, action) => {
                let model = models::ModelService::resolve(target)?;
                match action {
                    Action::DownloadModel | Action::RetryDownload => {
                        self.models.download(model).await?
                    }
                    Action::CancelDownload => self.models.cancel(model).await?,
                    Action::DeleteModel => self.models.delete(model).await?,
                    Action::StartModel => {
                        self.models.stop_kind(&model).await?;
                        let endpoint = self.models.start(model.clone(), request.cancel).await?;
                        if let Err(error) = self.host.use_model(model.clone(), endpoint).await {
                            self.models.stop_kind(&model).await?;
                            return Err(error);
                        }
                    }
                    Action::StopModel => self.models.stop_kind(&model).await?,
                    _ => return Err(ServiceError::Conflict),
                }
            }
            (Surface::Storage, Action::MoveStorage) => {
                let pointer = self.storage_pointer.clone().ok_or(ServiceError::Conflict)?;
                let target = crate::platform::os::dialog(|| {
                    crate::platform::os::file_dialog()
                        .set_title("Choose empty storage location")
                        .pick_folder()
                })
                .await
                .ok_or(ServiceError::Cancelled)?
                .path()
                .to_owned();
                self.host.flush_drafts().await?;
                self.host.pause_writers().await?;
                let root = self.storage_root.clone();
                let cancel = request.cancel;
                let result = tokio::task::spawn_blocking(move || {
                    let prepared = storage::PreparedMove::prepare(&root, &target, &cancel)?;
                    match prepared.commit(&pointer, &cancel) {
                        Ok(committed) => Ok(committed),
                        Err(error) => {
                            prepared.abort()?;
                            Err(error)
                        }
                    }
                })
                .await
                .map_err(failure)
                .and_then(|result| result);
                let committed = match result {
                    Ok(committed) => committed,
                    Err(error) => {
                        self.host.resume_writers().await?;
                        return Err(error);
                    }
                };
                if let Err(error) = self.host.relaunch().await {
                    tokio::task::spawn_blocking(move || committed.rollback())
                        .await
                        .map_err(failure)??;
                    self.host.resume_writers().await?;
                    return Err(error);
                }
            }
            _ => return Err(ServiceError::Conflict),
        }
        Ok(Outcome::Refresh)
    }
}

fn field_value<'a>(mutation: &'a Mutation, key: &str) -> &'a str {
    mutation
        .fields
        .iter()
        .find(|(id, _)| id.as_ref() == key)
        .map(|(_, value)| value.as_ref())
        .unwrap_or("")
}

pub fn operation(id: &str, label: &str, action: Action, target: Option<&str>) -> Operation {
    let confirmation = action.requires_confirmation().then(|| {
        format!("{label}? This changes your local installation or stored settings.").into()
    });
    Operation {
        id: id.into(),
        label: label.into(),
        action,
        target_id: target.map(Into::into),
        disabled_reason: None,
        confirmation,
    }
}

fn row(id: &str, title: &str, detail: &str) -> Row {
    Row {
        id: id.into(),
        title: title.into(),
        detail: detail.into(),
    }
}
fn field(id: &str, label: &str, value: &str) -> Field {
    Field {
        id: id.into(),
        label: label.into(),
        value: value.into(),
    }
}

fn permission(id: &str) -> Result<Permission> {
    match id {
        "microphone" => Ok(Permission::Microphone),
        "system_audio" => Ok(Permission::SystemAudio),
        "accessibility" => Ok(Permission::Accessibility),
        _ => Err(ServiceError::Conflict),
    }
}

fn permission_rows(permissions: &NativePermissions) -> Vec<(String, &'static str, Status)> {
    [
        ("microphone", "Microphone", Permission::Microphone),
        ("system_audio", "System audio", Permission::SystemAudio),
        ("accessibility", "Accessibility", Permission::Accessibility),
    ]
    .into_iter()
    .map(|(id, title, permission)| (id.into(), title, permissions.check(permission)))
    .collect()
}
