use desktop_runtime::SessionId;
use gpui::{Context, Render, Window, div, prelude::*};

use crate::editor::AttachmentService;

pub struct MeetingRecords;

impl MeetingRecords {
    pub fn new(
        _runtime: desktop_runtime::RuntimeHandle,
        _attachments: AttachmentService,
        _session: SessionId,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self
    }
}

impl Render for MeetingRecords {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
