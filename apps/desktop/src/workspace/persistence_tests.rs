use std::sync::Arc;

use desktop_runtime::{CancellationToken, Profile, RuntimeHandle, ServiceError, SessionId};
use futures::executor::block_on;
use serde_json::{Value, json};

use super::{
    folders,
    navigation::Route,
    notes::{self, NoteCommand},
    picker::{self, ENTITIES_QUERY, NOTES_QUERY, load_recent, save_recent},
    pins, search,
    shell::StartupNoteList,
    templates, undo_delete,
};
use crate::product::settings;

#[test]
fn channel_pins_and_recent_notes_live_in_shipping_store_json() {
    use anlg_desktop_identity::store_json::StoreJson;
    block_on(async {
        let (directory, runtime) = start().await;
        let store = Arc::new(StoreJson::at(directory.path().join("store.json")));
        let shipping_pins = json!([
            {"type": "sessions", "id": "note", "state": {"view": null}, "pinned": true},
            {"type": "settings", "state": {"tab": "app"}, "pinned": true},
        ]);
        store
            .set("desktop", "PinnedTabs", json!(shipping_pins.to_string()))
            .unwrap();
        store
            .set("desktop", "RecentlyOpenedSessions", json!(r#"["b","a"]"#))
            .unwrap();

        let (base, routes) = pins::load(&runtime, Some(store.clone()))
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(
            routes,
            vec![
                Route::Session(SessionId("note".into())),
                Route::settings("app")
            ]
        );
        let pinned: Arc<[Route]> = vec![Route::Folders].into();
        pins::save(&runtime, Some(store.clone()), base.clone(), pinned)
            .unwrap()
            .receive()
            .await
            .unwrap();
        let written: Value = serde_json::from_str(
            store
                .get("desktop", "PinnedTabs")
                .unwrap()
                .unwrap()
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(written, json!([{"type": "folders", "pinned": true}]));
        assert!(matches!(
            pins::save(&runtime, Some(store.clone()), base, Arc::from([]))
                .unwrap()
                .receive()
                .await,
            Err(ServiceError::Conflict)
        ));

        let recent = load_recent(&runtime, Some(store.clone()), CancellationToken::new())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(recent, vec![SessionId("b".into()), SessionId("a".into())]);
        save_recent(&runtime, Some(store.clone()), vec![SessionId("c".into())])
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(
            store.get("desktop", "RecentlyOpenedSessions").unwrap(),
            Some(json!(r#"["c"]"#))
        );
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn pins_use_cas_and_malformed_storage_cannot_become_empty_success() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let (base, routes) = pins::load(&runtime, None).unwrap().receive().await.unwrap();
        assert!(routes.is_empty());
        let routes: Arc<[Route]> = vec![Route::Folders, Route::Templates].into();
        pins::save(&runtime, None, base.clone(), routes.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert!(matches!(
            pins::save(&runtime, None, base, Arc::from([]))
                .unwrap()
                .receive()
                .await,
            Err(ServiceError::Conflict)
        ));
        let (_, restored) = pins::load(&runtime, None).unwrap().receive().await.unwrap();
        assert_eq!(restored.as_slice(), routes.as_ref());
        execute(
            &runtime,
            "UPDATE app_settings SET value_json = '{broken' WHERE id = 'gpui_pinned_tabs'",
            vec![],
        )
        .await;
        assert!(pins::load(&runtime, None).unwrap().receive().await.is_err());
        let raw = execute(
            &runtime,
            "SELECT value_json FROM app_settings WHERE id = 'gpui_pinned_tabs'",
            vec![],
        )
        .await;
        assert_eq!(raw[0]["value_json"], "{broken");
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn picker_finds_notes_by_their_participants_names_and_emails() {
    block_on(async {
        let (_directory, runtime) = start().await;
        execute(&runtime, "INSERT INTO sessions(id,title,created_at) VALUES ('call','Weekly sync','2024-01-03'),('guest','Planning','2024-01-02'),('left','Retro','2024-01-01')", vec![]).await;
        execute(&runtime, "INSERT INTO humans(id,name,email) VALUES ('dana','','danak.whitfield@example.com'),('omar','Omar Lindqvist','omar@example.com')", vec![]).await;
        execute(&runtime, "INSERT INTO session_participants(id,session_id,human_id,display_name,email,source,deleted_at) VALUES
            ('p1','call','dana','','','',NULL),
            ('p2','guest','','Mina Castell','mina.castell@example.net','auto',NULL),
            ('p3','left','omar','','','excluded',NULL),
            ('p4','left','','Sam Ortiz','','','deleted')", vec![]).await;
        let notes = execute(&runtime, NOTES_QUERY, vec![])
            .await
            .iter()
            .map(picker::note)
            .collect::<Vec<_>>();
        let titles = |query: &str| {
            search::rows(&notes, &[], query)
                .into_iter()
                .filter_map(|row| match row {
                    search::Row::Note { note, .. } => Some(note.title.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("dana"), ["Weekly sync"]);
        assert_eq!(titles("castell"), ["Planning"]);
        assert!(titles("omar").is_empty());
        assert!(titles("sam").is_empty());
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn picker_entities_include_catalog_folders() {
    block_on(async {
        let (_directory, runtime) = start().await;
        execute(
            &runtime,
            "INSERT INTO folders(id,path,deleted_at) VALUES
            ('f-clients','Clients',NULL),('f-acme','Clients/Acme',NULL),
            ('f-gone','Clients/Gone','2024-01-01'),('f-blank','',NULL),
            ('f-home','Team@Home/Projects/Notes',NULL)",
            vec![],
        )
        .await;
        execute(
            &runtime,
            "INSERT INTO sessions(id,title,folder_path) VALUES ('loose','Retro','Loose')",
            vec![],
        )
        .await;
        let entities = execute(&runtime, ENTITIES_QUERY, vec![])
            .await
            .iter()
            .map(picker::entity)
            .collect::<Vec<_>>();
        assert_eq!(
            entities
                .iter()
                .map(|entity| (entity.kind, &*entity.id, &*entity.label, &*entity.hint))
                .collect::<Vec<_>>(),
            [
                (search::Kind::Folder, "f-clients", "Clients", ""),
                (search::Kind::Folder, "f-acme", "Acme", "Clients"),
                (
                    search::Kind::Folder,
                    "f-home",
                    "Notes",
                    "Team@Home/Projects"
                ),
            ]
        );
        let opens = |query: &str| {
            search::rows_for_locale(&[], &entities, &[], query, "en")
                .iter()
                .filter_map(search::Row::destination)
                .map(|(route, _)| route)
                .collect::<Vec<_>>()
        };
        assert_eq!(opens("acme"), [Route::Folder("f-acme".into())]);
        assert!(opens("loose").is_empty());
        assert_eq!(opens("projects"), [Route::Folder("f-home".into())]);
        runtime.shutdown().await.unwrap();
    });
}

fn opening_runtime(directory: &tempfile::TempDir) -> (RuntimeHandle, std::fs::File) {
    let held =
        std::fs::File::create(directory.path().join("com.hyprnote.staging.running.lock")).unwrap();
    held.try_lock().unwrap();
    let (runtime, _ready) = RuntimeHandle::start_with(
        Profile {
            database: directory.path().join("workspace.sqlite"),
        },
        desktop_runtime::Startup {
            lock_wait: std::time::Duration::from_secs(30),
            ..desktop_runtime::Startup::shipping(
                directory.path().to_path_buf(),
                "com.hyprnote.staging",
            )
        },
    )
    .unwrap();
    (runtime, held)
}

#[test]
fn launch_note_list_waits_for_the_library_to_open() {
    let directory = tempfile::tempdir().unwrap();
    let (runtime, held) = opening_runtime(&directory);
    let list = StartupNoteList::request(&runtime);
    drop(held);
    block_on(async {
        list.0.await.unwrap().unwrap();
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn a_superseded_launch_note_list_is_cancelled() {
    let directory = tempfile::tempdir().unwrap();
    let (runtime, held) = opening_runtime(&directory);
    let list = StartupNoteList::request(&runtime);
    list.1.cancel();
    drop(held);
    block_on(async {
        assert!(matches!(
            list.0.await.unwrap(),
            Err(ServiceError::Cancelled)
        ));
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn launch_note_list_carries_the_row_settings() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let current =
            settings::decode(&settings::read(&runtime).unwrap().receive().await.unwrap()).unwrap();
        for (key, value) in [
            ("use_24_hour_time", json!(true)),
            ("timezone", json!("Asia/Seoul")),
        ] {
            settings::save(&runtime, key.into(), current[key].clone(), value)
                .unwrap()
                .receive()
                .await
                .unwrap();
        }
        let list = StartupNoteList::request(&runtime);
        list.0.await.unwrap().unwrap();
        let timeline = list.2.await.unwrap();
        assert!(timeline.use_24_hour_time);
        assert_eq!(timeline.timezone, Some(chrono_tz::Asia::Seoul));
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn recently_opened_notes_persist_and_malformed_storage_reads_as_empty() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let load = || async {
            load_recent(&runtime, None, CancellationToken::new())
                .unwrap()
                .receive()
                .await
                .unwrap()
        };
        assert!(load().await.is_empty());
        let recent = vec![SessionId("b".into()), SessionId("a".into())];
        save_recent(&runtime, None, recent.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(load().await, recent);
        execute(
            &runtime,
            "UPDATE app_settings SET value_json='{oops' WHERE id='gpui_recent_sessions'",
            vec![],
        )
        .await;
        assert!(load().await.is_empty());
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn note_picker_finds_each_note_body_through_its_session() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let plan = execute(
            &runtime,
            &format!("EXPLAIN QUERY PLAN {NOTES_QUERY}"),
            vec![],
        )
        .await;
        assert!(!plan.is_empty());
        assert!(
            !plan.iter().any(|row| row["detail"]
                .as_str()
                .unwrap()
                .contains("idx_session_documents_kind")),
            "{plan:#?}"
        );
        runtime.shutdown().await.unwrap();
    });
}

async fn execute(runtime: &RuntimeHandle, sql: &str, params: Vec<Value>) -> Vec<Value> {
    let sql = sql.to_owned();
    runtime
        .submit(move |services| async move {
            services
                .executor
                .execute(sql, params)
                .await
                .map_err(|error| ServiceError::Failed(error.to_string().into()))
        })
        .unwrap()
        .receive()
        .await
        .unwrap()
}

async fn start() -> (tempfile::TempDir, RuntimeHandle) {
    let directory = tempfile::tempdir().unwrap();
    let (runtime, ready) = RuntimeHandle::start(Profile {
        database: directory.path().join("workspace.sqlite"),
    })
    .unwrap();
    ready.receive().await.unwrap();
    (directory, runtime)
}

#[test]
fn note_folder_resolution_follows_moved_and_locked_notes_and_rejects_deleted_notes() {
    block_on(async {
        let (directory, runtime) = start().await;
        let session = runtime
            .create_note("Folder reveal".into())
            .unwrap()
            .receive()
            .await
            .unwrap()
            .summary
            .id;
        let path = directory
            .path()
            .join("vault/sessions/Research")
            .join(session.0.as_ref());
        std::fs::create_dir_all(&path).unwrap();
        assert_eq!(
            notes::directory(&runtime, session.clone())
                .unwrap()
                .receive()
                .await
                .unwrap()
                .canonicalize()
                .unwrap(),
            path.canonicalize().unwrap()
        );
        execute(
            &runtime,
            "UPDATE sessions SET locked=1 WHERE id=?",
            vec![json!(session)],
        )
        .await;
        assert!(
            notes::directory(&runtime, session.clone())
                .unwrap()
                .receive()
                .await
                .is_ok()
        );
        execute(
            &runtime,
            "UPDATE sessions SET locked=0,deleted_at='deleted' WHERE id=?",
            vec![json!(session)],
        )
        .await;
        assert!(
            notes::directory(&runtime, session)
                .unwrap()
                .receive()
                .await
                .is_err()
        );
        assert!(path.is_dir());
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn note_folder_resolution_rejects_missing_directories_and_regular_files() {
    block_on(async {
        let (directory, runtime) = start().await;
        let session = runtime
            .create_note("Missing folder".into())
            .unwrap()
            .receive()
            .await
            .unwrap()
            .summary
            .id;
        let path = directory
            .path()
            .join("vault/sessions")
            .join(session.0.as_ref());
        let error = notes::directory(&runtime, session.clone())
            .unwrap()
            .receive()
            .await
            .unwrap_err();
        assert!(error.to_string().contains("Note folder is unavailable"));
        assert!(!path.exists());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not a directory").unwrap();
        let error = notes::directory(&runtime, session)
            .unwrap()
            .receive()
            .await
            .unwrap_err();
        assert!(error.to_string().contains("not a directory"));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "not a directory");
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn folder_material_commands_copy_checksum_and_soft_delete_the_catalog_entry() {
    block_on(async {
        let (directory, runtime) = start().await;
        folders::create(&runtime, "Research".into())
            .unwrap()
            .receive()
            .await
            .unwrap();
        let path = directory.path().join("syllabus.txt");
        std::fs::write(&path, "日本 syllabus").unwrap();
        super::folders::material_command(
            &runtime,
            "Research".into(),
            super::folders::MaterialCommand::Import(path),
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        let materials = super::folders::materials(&runtime, "Research".into())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(materials.len(), 1);
        let rows = execute(&runtime, "SELECT * FROM folder_attachments", vec![]).await;
        assert_eq!(rows[0]["sha256"].as_str().unwrap().len(), 64);
        assert_eq!(rows[0]["relative_path"], "materials/syllabus.txt");
        assert_eq!(
            std::fs::read_to_string(
                directory
                    .path()
                    .join("vault/sessions/Research/materials/syllabus.txt")
            )
            .unwrap(),
            "日本 syllabus"
        );
        super::folders::material_command(
            &runtime,
            "Research".into(),
            super::folders::MaterialCommand::Remove(materials[0].id.clone()),
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        assert!(
            super::folders::materials(&runtime, "Research".into())
                .unwrap()
                .receive()
                .await
                .unwrap()
                .is_empty()
        );
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn selecting_a_template_for_a_note_keeps_its_memo() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let template = templates::create(&runtime)
            .unwrap()
            .receive()
            .await
            .unwrap();
        execute(
            &runtime,
            "INSERT INTO sessions(id,title) VALUES ('imported','Imported')",
            vec![],
        )
        .await;
        execute(&runtime,"INSERT INTO session_documents(id,session_id,body) VALUES ('imported-document','imported','original')",vec![]).await;
        super::notes::select_template(
            &runtime,
            desktop_runtime::SessionId("imported".into()),
            template.clone(),
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        let memo = execute(
            &runtime,
            "SELECT template_id,body FROM session_documents WHERE id='imported-document'",
            vec![],
        )
        .await;
        assert_eq!(memo[0]["template_id"], template.as_ref());
        assert_eq!(memo[0]["body"], "original");
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn folders_and_note_commands_move_nested_paths_and_soft_delete_related_rows() {
    block_on(async {
        let (directory, runtime) = start().await;
        folders::create(&runtime, "Clients/日本".into())
            .unwrap()
            .receive()
            .await
            .unwrap();
        execute(&runtime,"INSERT INTO sessions(id,title,folder_path) VALUES ('one','One','Clients/日本'),('two','Two','Clients/日本/sub')",vec![]).await;
        execute(
            &runtime,
            "INSERT INTO folders(id,path) VALUES ('nested','Clients/日本/sub')",
            vec![],
        )
        .await;
        folders::rename(
            &runtime,
            "Clients/日本".into(),
            "Projects/日本".into(),
            None,
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        let rows = execute(
            &runtime,
            "SELECT folder_path FROM sessions ORDER BY id",
            vec![],
        )
        .await;
        assert_eq!(rows[0]["folder_path"], "Projects/日本");
        assert_eq!(rows[1]["folder_path"], "Projects/日本/sub");
        assert!(
            directory
                .path()
                .join("vault/sessions/Projects/日本")
                .exists()
        );
        notes::dispatch(
            &runtime,
            NoteCommand::Move {
                ids: vec![SessionId("one".into())].into(),
                folder: "".into(),
            },
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        assert_eq!(
            execute(
                &runtime,
                "SELECT folder_path FROM sessions WHERE id='one'",
                vec![]
            )
            .await[0]["folder_path"],
            ""
        );
        execute(&runtime,"INSERT INTO session_documents(id,session_id,body) VALUES ('two','two','{\"type\":\"doc\",\"content\":[]}')",vec![]).await;
        undo_delete::soft_delete(
            &runtime,
            SessionId("two".into()),
            "2026-11-17T00:00:00.000Z".into(),
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        assert!(
            !execute(
                &runtime,
                "SELECT deleted_at FROM session_documents WHERE id='two'",
                vec![]
            )
            .await[0]["deleted_at"]
                .is_null()
        );
        folders::delete(&runtime, "Projects/日本".into(), None)
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert!(
            execute(
                &runtime,
                "SELECT id FROM folders WHERE path LIKE 'Projects/日本%' AND deleted_at IS NULL",
                vec![]
            )
            .await
            .is_empty()
        );
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn undoing_a_delete_restores_only_its_tombstoned_rows() {
    block_on(async {
        let (_directory, runtime) = start().await;
        execute(
            &runtime,
            "INSERT INTO sessions(id,title,event_json) VALUES ('note','Standup','{\"tracking_id\":\"evt-1\"}')",
            vec![],
        )
        .await;
        execute(&runtime, "INSERT INTO session_documents(id,session_id,body,deleted_at) VALUES ('live','note','{}',NULL),('earlier','note','{}','2020-01-01T00:00:00.000Z')", vec![]).await;
        let id = || SessionId("note".into());
        let tombstone: Arc<str> = "2026-11-17T00:00:00.000Z".into();
        let delete = || undo_delete::soft_delete(&runtime, id(), tombstone.clone());
        assert_eq!(
            delete().unwrap().receive().await.unwrap().as_deref(),
            Some("Standup")
        );
        assert_eq!(delete().unwrap().receive().await.unwrap(), None);
        assert!(
            undo_delete::restore(&runtime, id(), "2026-11-16T00:00:00.000Z".into())
                .unwrap()
                .receive()
                .await
                .is_err()
        );
        undo_delete::restore(&runtime, id(), tombstone.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        let rows = execute(
            &runtime,
            "SELECT id, deleted_at FROM session_documents ORDER BY id",
            vec![],
        )
        .await;
        assert_eq!(rows[0]["deleted_at"], "2020-01-01T00:00:00.000Z");
        assert!(rows[1]["deleted_at"].is_null());
        assert_eq!(
            execute(&runtime, "SELECT deleted_at FROM sessions", vec![]).await[0]["deleted_at"],
            Value::Null
        );
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn folder_route_creates_renames_updates_and_deletes_paths() {
    block_on(async {
        let (directory, runtime) = start().await;
        for _ in 0..2 {
            let path = folders::create(&runtime, " Clients ".into())
                .unwrap()
                .receive()
                .await
                .unwrap();
            assert_eq!(path.as_ref(), "Clients");
        }
        assert!(directory.path().join("vault/sessions/Clients").exists());
        execute(
            &runtime,
            "INSERT INTO sessions(id,title,folder_path) VALUES ('note','Kept','Clients/Sub')",
            vec![],
        )
        .await;
        let rows = execute(&runtime, folders::LIBRARY_SQL, vec![]).await;
        assert_eq!(
            folders::decode_library(&rows).paths.as_slice(),
            [Arc::<str>::from("Clients"), Arc::from("Clients/Sub")]
        );
        let renamed = folders::rename(
            &runtime,
            "Clients/Sub".into(),
            "Clients/Renamed".into(),
            None,
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        assert_eq!(renamed.as_ref(), "Clients/Renamed");
        assert_eq!(
            execute(
                &runtime,
                "SELECT folder_path FROM sessions WHERE id='note'",
                vec![]
            )
            .await[0]["folder_path"],
            "Clients/Renamed"
        );
        folders::create(&runtime, "Other".into())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert!(
            folders::rename(&runtime, "Other".into(), "Clients".into(), None)
                .unwrap()
                .receive()
                .await
                .is_err()
        );
        let icon = super::resource_list::Glyph::Emoji("📁".into());
        for update in [
            folders::Update::Instructions("Weekly client calls".into()),
            folders::Update::Icon(icon.clone()),
        ] {
            folders::update(&runtime, "Clients".into(), update)
                .unwrap()
                .receive()
                .await
                .unwrap();
        }
        let row = &execute(
            &runtime,
            "SELECT instructions,icon_json FROM folders WHERE path='Clients' AND deleted_at IS NULL",
            vec![],
        )
        .await[0];
        assert_eq!(row["instructions"], "Weekly client calls");
        assert_eq!(
            super::resource_list::Glyph::folder(row["icon_json"].as_str().unwrap()),
            icon
        );
        folders::delete(&runtime, "Clients".into(), None)
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert!(
            execute(
                &runtime,
                "SELECT id FROM folders WHERE path LIKE 'Clients%' AND deleted_at IS NULL",
                vec![]
            )
            .await
            .is_empty()
        );
        let note = &execute(
            &runtime,
            "SELECT folder_path,deleted_at FROM sessions WHERE id='note'",
            vec![],
        )
        .await[0];
        assert_eq!(note["folder_path"], "");
        assert!(note["deleted_at"].is_null());
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn folder_rename_and_delete_match_paths_literally() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let long_relative = ["a", "b", "c"]
            .into_iter()
            .map(|c| c.repeat(64))
            .collect::<Vec<_>>()
            .join("/");
        let long_path = format!("Q1_2026/{long_relative}");

        execute(
            &runtime,
            "INSERT INTO folders (id, path) VALUES
               ('own', 'Q1_2026'), ('child', 'Q1_2026/Notes'), ('backslash', 'Q1_2026\\Win'),
               ('lookalike', 'Q1-2026/Notes'), ('cased', 'q1_2026/Notes'), ('percent', 'Q1%2026/Notes')",
            vec![],
        )
        .await;
        execute(
            &runtime,
            "INSERT INTO sessions (id, title, folder_path) VALUES
               ('own', 'Own', 'Q1_2026'), ('child', 'Child', 'Q1_2026/Notes'),
               ('backslash', 'Win', 'Q1_2026\\Win'), ('long', 'Long', ?),
               ('lookalike', 'Lookalike', 'Q1-2026/Notes'), ('cased', 'Cased', 'q1_2026/Notes'),
               ('percent', 'Percent', 'Q1%2026/Notes'), ('sibling', 'Sibling', 'Q1_2026_extra/Notes')",
            vec![json!(long_path)],
        )
        .await;
        execute(
            &runtime,
            "INSERT INTO folder_attachments (id, folder_path) VALUES
               ('child', 'Q1_2026/Notes'), ('backslash', 'Q1_2026\\Win'),
               ('lookalike', 'Q1-2026/Notes'), ('cased', 'q1_2026/Notes')",
            vec![],
        )
        .await;

        execute(
            &runtime,
            "INSERT INTO sessions (id, title, folder_path) VALUES ('taken', 'Taken', 'Busy_Target/Sub')",
            vec![],
        )
        .await;
        assert!(
            folders::rename(&runtime, "Q1_2026".into(), "Busy_Target".into(), None)
                .unwrap()
                .receive()
                .await
                .is_err()
        );
        execute(&runtime, "DELETE FROM sessions WHERE id = 'taken'", vec![]).await;

        folders::rename(&runtime, "Q1_2026".into(), "Archive".into(), None)
            .unwrap()
            .receive()
            .await
            .unwrap();

        let pairs = |rows: Vec<Value>, col: &str| {
            rows.into_iter()
                .map(|row| {
                    (
                        row["id"].as_str().unwrap().to_owned(),
                        row[col].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            pairs(
                execute(
                    &runtime,
                    "SELECT id, folder_path FROM sessions ORDER BY id",
                    vec![],
                )
                .await,
                "folder_path"
            ),
            vec![
                ("backslash".into(), "Archive/Win".into()),
                ("cased".into(), "q1_2026/Notes".into()),
                ("child".into(), "Archive/Notes".into()),
                ("long".into(), format!("Archive/{long_relative}")),
                ("lookalike".into(), "Q1-2026/Notes".into()),
                ("own".into(), "Archive".into()),
                ("percent".into(), "Q1%2026/Notes".into()),
                ("sibling".into(), "Q1_2026_extra/Notes".into()),
            ]
        );
        assert_eq!(
            pairs(
                execute(
                    &runtime,
                    "SELECT id, folder_path FROM folder_attachments WHERE deleted_at IS NULL ORDER BY id",
                    vec![],
                )
                .await,
                "folder_path"
            ),
            vec![
                ("backslash".into(), "Archive/Win".into()),
                ("cased".into(), "q1_2026/Notes".into()),
                ("child".into(), "Archive/Notes".into()),
                ("lookalike".into(), "Q1-2026/Notes".into()),
            ]
        );

        execute(
            &runtime,
            "INSERT INTO sessions (id, title, folder_path) VALUES ('win2', 'Win2', 'Archive\\Sub')",
            vec![],
        )
        .await;
        execute(
            &runtime,
            "INSERT INTO folder_attachments (id, folder_path) VALUES ('win2', 'Archive\\Sub')",
            vec![],
        )
        .await;
        folders::delete(&runtime, "Archive".into(), None)
            .unwrap()
            .receive()
            .await
            .unwrap();

        assert_eq!(
            pairs(
                execute(
                    &runtime,
                    "SELECT id, path FROM folders WHERE deleted_at IS NULL ORDER BY id",
                    vec![],
                )
                .await,
                "path"
            ),
            vec![
                ("cased".into(), "q1_2026/Notes".into()),
                ("lookalike".into(), "Q1-2026/Notes".into()),
                ("percent".into(), "Q1%2026/Notes".into()),
            ]
        );
        assert_eq!(
            pairs(
                execute(
                    &runtime,
                    "SELECT id, folder_path FROM sessions ORDER BY id",
                    vec![],
                )
                .await,
                "folder_path"
            ),
            vec![
                ("backslash".into(), "".into()),
                ("cased".into(), "q1_2026/Notes".into()),
                ("child".into(), "".into()),
                ("long".into(), "".into()),
                ("lookalike".into(), "Q1-2026/Notes".into()),
                ("own".into(), "".into()),
                ("percent".into(), "Q1%2026/Notes".into()),
                ("sibling".into(), "Q1_2026_extra/Notes".into()),
                ("win2".into(), "".into()),
            ]
        );
        assert_eq!(
            pairs(
                execute(
                    &runtime,
                    "SELECT id, folder_path FROM folder_attachments WHERE deleted_at IS NULL ORDER BY id",
                    vec![],
                )
                .await,
                "folder_path"
            ),
            vec![
                ("cased".into(), "q1_2026/Notes".into()),
                ("lookalike".into(), "Q1-2026/Notes".into()),
            ]
        );
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn a_folder_rename_that_fails_before_its_transaction_leaves_the_files_in_place() {
    block_on(async {
        let (directory, runtime) = start().await;
        folders::create(&runtime, "Clients".into())
            .unwrap()
            .receive()
            .await
            .unwrap();
        execute(
            &runtime,
            "ALTER TABLE folder_attachments RENAME TO folder_attachments_hidden",
            vec![],
        )
        .await;
        assert!(
            folders::rename(&runtime, "Clients".into(), "Renamed".into(), None)
                .unwrap()
                .receive()
                .await
                .is_err()
        );
        assert!(directory.path().join("vault/sessions/Clients").exists());
        assert!(!directory.path().join("vault/sessions/Renamed").exists());
        runtime.shutdown().await.unwrap();
    });
}

#[test]
fn template_route_writes_keep_stored_json_and_settings_consistent() {
    block_on(async {
        let (_directory, runtime) = start().await;
        let id = templates::create(&runtime)
            .unwrap()
            .receive()
            .await
            .unwrap();
        let library = |rows: Vec<Value>| templates::decode_library(&rows);
        let stored = library(execute(&runtime, templates::LIBRARY_SQL, vec![]).await);
        let created = stored
            .templates
            .iter()
            .find(|template| template.id == id)
            .unwrap();
        assert_eq!(created.title.as_ref(), "New Template");
        assert_eq!(
            created.icon,
            super::resource_list::Glyph::template_default()
        );
        templates::save(
            &runtime,
            id.clone(),
            templates::Changes {
                title: Some("Standup".into()),
                targets: Some(vec!["Engineering".into()]),
                sections: Some(vec![templates::Section {
                    title: "Blockers".into(),
                    description: "{{ notes }}".into(),
                }]),
                ..Default::default()
            },
        )
        .unwrap()
        .receive()
        .await
        .unwrap();
        let row = &execute(
            &runtime,
            "SELECT title,description,targets_json,sections_json FROM templates WHERE id=?",
            vec![json!(id)],
        )
        .await[0];
        assert_eq!(row["title"], "Standup");
        assert_eq!(row["description"], "");
        assert_eq!(row["targets_json"], r#"["Engineering"]"#);
        assert_eq!(
            row["sections_json"],
            r#"[{"title":"Blockers","description":"{{ notes }}"}]"#
        );
        execute(
            &runtime,
            "UPDATE templates SET sections_json='{kept' WHERE id=?",
            vec![json!(id)],
        )
        .await;
        let copy = templates::duplicate(&runtime, id.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        let row = &execute(
            &runtime,
            "SELECT title,pinned,sections_json FROM templates WHERE id=?",
            vec![json!(copy)],
        )
        .await[0];
        assert_eq!(row["title"], "Standup (Copy)");
        assert_eq!(row["sections_json"], "{kept");
        let updated = |runtime: &RuntimeHandle, id: Arc<str>| {
            let runtime = runtime.clone();
            async move {
                execute(
                    &runtime,
                    "SELECT pinned,pin_order,updated_at FROM templates WHERE id=?",
                    vec![json!(id)],
                )
                .await[0]
                    .clone()
            }
        };
        let before = updated(&runtime, copy.clone()).await;
        for target in [id.clone(), copy.clone()] {
            templates::toggle_favorite(&runtime, target)
                .unwrap()
                .receive()
                .await
                .unwrap();
        }
        let after = updated(&runtime, copy.clone()).await;
        assert_eq!(after["pinned"], 1);
        assert_eq!(after["pin_order"], 2);
        assert_eq!(after["updated_at"], before["updated_at"]);
        templates::toggle_favorite(&runtime, copy.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        assert_eq!(updated(&runtime, copy.clone()).await["pin_order"], 0);
        templates::set_default(&runtime, copy.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        let stored = library(execute(&runtime, templates::LIBRARY_SQL, vec![]).await);
        assert_eq!(stored.default_id, copy);
        templates::delete(&runtime, copy.clone())
            .unwrap()
            .receive()
            .await
            .unwrap();
        let stored = library(execute(&runtime, templates::LIBRARY_SQL, vec![]).await);
        assert!(stored.default_id.is_empty());
        assert!(stored.templates.iter().all(|template| template.id != copy));
        runtime.shutdown().await.unwrap();
    });
}

