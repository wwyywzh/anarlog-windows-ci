use std::fs;

use desktop_runtime::{CancellationToken, LibraryQuery, Profile, RuntimeHandle, ServiceError};
use serde_json::{Value, json};

use super::{
    data,
    export::{self, ExportOptions, Format},
    storage::PreparedMove,
};

async fn runtime(root: &std::path::Path) -> RuntimeHandle {
    let (runtime, ready) = RuntimeHandle::start(Profile {
        database: root.join("library.sqlite"),
    })
    .unwrap();
    ready.receive().await.unwrap();
    runtime
}

#[tokio::test]
async fn canonical_import_preserves_existing_document_ids() {
    let root = tempfile::tempdir().unwrap();
    let runtime = runtime(root.path()).await;
    let mut meeting = data::parse("md", "Imported archive", "Exact note")
        .unwrap()
        .remove(0);
    meeting.documents[0]["id"] = json!("archived-note-id");
    meeting.documents.push(json!({
        "id": "archived-summary-id",
        "session_id": meeting.session["id"],
        "kind": "summary",
        "body_format": "prosemirror_json",
        "body": r#"{"type":"doc","content":[{"type":"paragraph"}]}"#,
    }));
    let parsed = data::parse("json", "Archive", &serde_json::to_string(&meeting).unwrap()).unwrap();
    let ids = data::import_meetings(&runtime, parsed, CancellationToken::new())
        .await
        .unwrap();
    let imported = data::snapshot(&runtime, ids[0].clone()).await.unwrap();
    for original in meeting.documents {
        let restored = imported
            .documents
            .iter()
            .find(|doc| doc["id"] == original["id"])
            .unwrap();
        assert_eq!(restored["session_id"], original["session_id"]);
        assert_eq!(restored["body"], original["body"]);
    }
    runtime.shutdown().await.unwrap();
}

#[tokio::test]
async fn imports_are_atomic_conflict_preserving_and_keep_opaque_documents() {
    let root = tempfile::tempdir().unwrap();
    let runtime = runtime(root.path()).await;
    let mut meeting = data::parse("md", "日本語 😀", "# Hello").unwrap().remove(0);
    let opaque = r#" { "type":"doc", "extra":{"keep":true}, "content":[{"type":"futureNode","attrs":{"value":"😀"}}] } "#;
    meeting.documents[0]["body"] = json!(opaque);
    let ids = data::import_meetings(&runtime, vec![meeting.clone()], CancellationToken::new())
        .await
        .unwrap();
    let restored = data::snapshot(&runtime, ids[0].clone()).await.unwrap();
    assert_eq!(restored.documents[0]["body"], opaque);
    assert!(matches!(
        data::import_meetings(&runtime, vec![meeting], CancellationToken::new()).await,
        Err(ServiceError::Conflict)
    ));
    let mut other = data::parse("md", "New", "not committed").unwrap().remove(0);
    let duplicate = other.clone();
    assert!(
        data::import_meetings(
            &runtime,
            vec![other.clone(), duplicate],
            CancellationToken::new()
        )
        .await
        .is_err()
    );
    other.session["future_column"] = json!("must not be dropped");
    assert!(
        data::import_meetings(&runtime, vec![other], CancellationToken::new())
            .await
            .is_err()
    );
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        data::import_files(&runtime, vec![root.path().join("missing.md")], cancelled).await,
        Err(ServiceError::Cancelled)
    ));
    assert_eq!(
        runtime
            .library(LibraryQuery::default(), CancellationToken::new())
            .unwrap()
            .receive()
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    let path = root.path().join("opaque.json");
    export::export(
        &restored,
        &ExportOptions {
            format: Format::Canonical,
            ..Default::default()
        },
        &path,
    )
    .unwrap();
    let exported: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(exported["documents"][0]["body"], opaque);
    assert!(
        export::content(
            &restored,
            &ExportOptions {
                memo: true,
                ..Default::default()
            },
            &mut Vec::new(),
        )
        .is_err()
    );
    runtime.shutdown().await.unwrap();
}

#[test]
fn transcript_only_imports_provide_editable_empty_memos() {
    for (extension, content) in [
        ("srt", "1\n00:00:01,000 --> 00:00:02,500\nAda: Hello\n\n"),
        ("vtt", "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nHello\n\n"),
        ("txt", "Hello"),
        ("json", r#"{"transcript":"Hello"}"#),
        ("md", ""),
    ] {
        let meeting = data::parse(extension, "Imported", content)
            .unwrap()
            .remove(0);
        let body = meeting.documents[0]["body"].as_str().unwrap();
        let document = crate::editor::document::Document::parse(body.into()).unwrap();
        let mut editor = crate::editor::model::EditorModel::new(document);
        editor.replace(editor.selection.range(), "Memo 😀").unwrap();
        let saved = editor.document.serialize_for_save().unwrap();
        assert!(saved.contains("Memo 😀"));
        crate::editor::document::Document::parse(saved).unwrap();
    }
}

#[test]
fn transcript_export_ignores_missing_anchors_but_keeps_explicit_assignments() {
    let mut meeting = data::parse("md", "Meeting", "").unwrap().remove(0);
    meeting.humans.push(json!({"id":"h", "name":"Ada"}));
    let hints = json!([
        {"type":"provider_speaker_index", "word_id":"gone", "value":"not valid JSON"},
        {"type":"user_speaker_assignment", "word_id":"gone", "value":{"human_id":"other"}},
        {"type":"provider_speaker_index", "word_id":"w", "value":{"speaker_index":3}},
        {"type":"user_speaker_assignment", "word_id":"gone", "value":{"human_id":"h","channel":1,"speaker_index":3}}
    ]);
    meeting.transcripts = vec![json!({
        "words_json": json!([{"id":"w","text":"Hello","channel":1,"start_ms":0,"end_ms":200}]).to_string(),
        "speaker_hints_json": hints.to_string()
    })];
    let items = super::transcript::render(&meeting).unwrap();
    assert_eq!(items[0].speaker.as_deref(), Some("Ada"));
    assert_eq!(items[0].text, "Hello");
    meeting.transcripts[0]["speaker_hints_json"] = json!(r#"[{"type":"unknown"}]"#);
    assert!(super::transcript::render(&meeting).is_err());
}

#[test]
fn source_formats_preserve_unicode_speakers_timing_and_original_fields() {
    for extension in ["srt", "vtt"] {
        let text = if extension == "srt" {
            "1\n00:00:01,000 --> 00:00:02,500\nAda: こんにちは 😀\n\n"
        } else {
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n<v Ada>こんにちは 😀</v>\n\n"
        };
        let meeting = data::parse(extension, "Captions", text).unwrap().remove(0);
        let words: Value =
            serde_json::from_str(meeting.transcripts[0]["words_json"].as_str().unwrap()).unwrap();
        assert_eq!(words[0]["start_ms"], 1000);
        assert_eq!(words[0]["end_ms"], 2500);
        assert_eq!(words[0]["speaker"], "Ada");
        let output = export::content(
            &meeting,
            &ExportOptions {
                transcript: true,
                ..Default::default()
            },
            &mut Vec::new(),
        )
        .unwrap();
        let items = output.transcript.unwrap().items;
        assert_eq!(items[0].speaker.as_deref(), Some("Ada"));
        assert!(items[0].text.contains("こんにちは 😀"));
    }
    let meeting = data::parse(
        "csv",
        "CSV",
        "title,notes,custom\n\"日本語 😀\",\"memo, with comma\",preserve\n",
    )
    .unwrap()
    .remove(0);
    let original: Value =
        serde_json::from_str(meeting.session["metadata_json"].as_str().unwrap()).unwrap();
    assert_eq!(original["import_original"]["custom"], "preserve");
    assert_eq!(meeting.title(), "日本語 😀");
}

#[test]
fn all_shipping_export_formats_write_real_output() {
    let root = tempfile::tempdir().unwrap();
    let meeting = data::parse(
        "md",
        "Unicode 😀",
        "# Heading\n\n**Memo** and 日本語.\n\n- One\n- Two",
    )
    .unwrap()
    .remove(0);
    for format in [
        Format::Text,
        Format::Markdown,
        Format::Org,
        Format::Pdf,
        Format::Canonical,
    ] {
        let path = root.path().join(format!("export.{}", format.extension()));
        export::export(
            &meeting,
            &ExportOptions {
                format,
                memo: true,
                ..Default::default()
            },
            &path,
        )
        .unwrap();
        let bytes = fs::read(path).unwrap();
        assert!(!bytes.is_empty());
        if format == Format::Pdf {
            assert!(bytes.starts_with(b"%PDF"));
        } else {
            assert!(String::from_utf8(bytes).unwrap().contains("日本語"));
        }
    }
}

#[test]
fn exports_show_attached_file_names_literally_without_their_location() {
    fn code_text(node: &Value) -> Vec<String> {
        let marked = node["marks"][0]["type"] == "code";
        let own = marked.then(|| node["text"].as_str().unwrap().to_owned());
        let children = node["content"].as_array().into_iter().flatten();
        own.into_iter()
            .chain(children.flat_map(code_text))
            .collect()
    }

    let root = tempfile::tempdir().unwrap();
    let mut meeting = data::parse("md", "Files", "").unwrap().remove(0);
    let file = |name: &str| {
        json!({"type":"fileAttachment","attrs":{
            "attachmentId":"private-id", "name":name, "mimeType":"application/pdf", "size":42,
            "src":"https://files.invalid/private-link", "path":"/home/private-user/private-link"
        }})
    };
    let text = |text: &str| json!({"type":"paragraph","content":[{"type":"text","text":text}]});
    let names = [
        "budget_v2_final.pdf",
        "# plan.pdf",
        "1. **a** [b](c) `d` ~e= f -- 预算.pdf",
        "x\u{FDD0}y_v2_.pdf",
        "- plan.docx",
    ];
    let noncharacters = "\u{FDD0} plain text \u{FDEF}";
    meeting.documents[0]["body_format"] = json!("prosemirror_json");
    meeting.documents[0]["body"] = json!(
        json!({"type":"doc","content":[
            text("Before"),
            file(names[0]),
            file(names[1]),
            file(names[2]),
            text(noncharacters),
            file(names[3]),
            {"type":"bulletList","content":[
                {"type":"listItem","content":[text("Item"), file("C:\\private-user\\- plan.docx")]}
            ]},
            file(""),
            text("After")
        ]})
        .to_string()
    );
    for format in [Format::Text, Format::Markdown, Format::Org, Format::Pdf] {
        let path = root.path().join(format!("files.{}", format.extension()));
        let options = ExportOptions {
            format,
            memo: true,
            ..Default::default()
        };
        export::export(&meeting, &options, &path).unwrap();
        let output = if format == Format::Pdf {
            export::content(&meeting, &options, &mut Vec::new())
                .unwrap()
                .memo_md
                .unwrap()
        } else {
            fs::read_to_string(path).unwrap()
        };
        let lines: Vec<_> = output.lines().map(str::trim).collect();
        for shown in ["Before", noncharacters, "Attachment", "After"] {
            assert!(lines.contains(&shown), "{format:?}: {output}");
        }
        match format {
            Format::Text => assert!(names.iter().all(|name| lines.contains(name)), "{output}"),
            Format::Org => {
                for name in names {
                    assert!(lines.contains(&format!(": {name}").as_str()), "{output}");
                }
            }
            _ => {
                let rendered = anlg_tiptap::md_to_tiptap_json(&output).unwrap();
                assert_eq!(code_text(&rendered), names, "{format:?}: {output}");
            }
        }
        assert!(!output.contains("private"), "{format:?}: {output}");
    }
}

#[test]
fn storage_move_checks_containment_tampering_and_rolls_back_pointer() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let target = root.path().join("target");
    fs::create_dir_all(source.join("empty")).unwrap();
    fs::write(source.join("database"), b"sqlite fixture").unwrap();
    let cancel = CancellationToken::new();
    assert!(PreparedMove::prepare(&source, &source.join("child"), &cancel).is_err());
    let prepared = PreparedMove::prepare(&source, &target, &cancel).unwrap();
    fs::write(source.join("database"), b"changed after prepare").unwrap();
    assert!(matches!(
        prepared.commit(&root.path().join("pointer.json"), &cancel),
        Err(ServiceError::Conflict)
    ));
    prepared.abort().unwrap();
    let prepared = PreparedMove::prepare(&source, &target, &cancel).unwrap();
    let pointer = root.path().join("pointer.json");
    fs::write(&pointer, "\"old\"").unwrap();
    let committed = prepared.commit(&pointer, &cancel).unwrap();
    assert_eq!(
        fs::read(target.join("database")).unwrap(),
        b"changed after prepare"
    );
    assert!(source.join("database").exists());
    assert!(target.join("empty").is_dir());
    committed.rollback().unwrap();
    assert_eq!(fs::read_to_string(&pointer).unwrap(), "\"old\"");
    assert!(PreparedMove::prepare(&source, &target, &cancel).is_err());
    cancel.cancel();
    assert!(matches!(
        PreparedMove::prepare(&source, &root.path().join("cancelled"), &cancel),
        Err(ServiceError::Cancelled)
    ));
}
