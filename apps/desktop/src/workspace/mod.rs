pub mod assets;
pub mod catalog_icons;
pub(crate) mod chat_folders;
pub mod edit_review;
mod facehash;
pub mod folder_picker;
pub mod folders;
pub mod folders_view;
mod icon_picker;
mod layout;
mod library;
pub mod mutations;
pub mod navigation;
mod note_lock;
pub mod notes;
mod open_note;
mod page_width;
#[cfg(test)]
mod persistence_tests;
mod picker;
pub mod pins;
pub mod proposals;
pub mod resource_list;
mod search;
mod shell;
mod sidebar;
mod template_text;
pub mod templates;
pub mod templates_view;
pub(crate) mod timeline;
mod undo_delete;

pub use facehash::facehash;
#[cfg(test)]
pub(crate) use library::OpenNote;
pub use open_note::meeting_records::MeetingRecords;
pub(crate) use open_note::{
    NoteEvent, NoteView, SummaryEvent, SummaryJobs, summary_has_content, summary_unwritten,
};
pub(crate) use shell::{
    GoBack, GoForward, KEY_CONTEXT, OpenPicker, ToggleChat, ToggleSidebar, shortcut_hint,
};
pub use shell::{StartupNoteList, WorkspaceAction, WorkspaceView};
pub(crate) use sidebar::nav_item;
