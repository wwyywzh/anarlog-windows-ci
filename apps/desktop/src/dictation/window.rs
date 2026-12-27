use gpui::{
    App, Bounds, Pixels, Size, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, point, px,
};

const BAR_BOTTOM_MARGIN: f32 = 72.;

pub fn bottom_center(visible: Bounds<Pixels>, size: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        point(
            visible.center().x - size.width / 2.,
            visible.bottom() - size.height - px(BAR_BOTTOM_MARGIN - super::overlay::SHADOW_BOTTOM),
        ),
        size,
    )
}

pub fn available_width(cx: &App) -> Option<Pixels> {
    match pointer_display(cx).or_else(|| cx.primary_display()) {
        Some(display) => Some(display.visible_bounds().size.width),
        None => cx
            .displays()
            .iter()
            .map(|display| display.visible_bounds().size.width)
            .min(),
    }
}

pub fn options(size: Size<Pixels>, cx: &App) -> WindowOptions {
    let display = pointer_display(cx).or_else(|| cx.primary_display());
    let bounds = match &display {
        Some(display) => bottom_center(display.visible_bounds(), size),
        None => Bounds::centered(None, size, cx),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: display.map(|display| display.id()),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: crate::platform::package::window_app_id(),
        ..Default::default()
    }
}

fn pointer_display(_: &App) -> Option<std::rc::Rc<dyn gpui::PlatformDisplay>> {
    None
}

pub fn keep_focus_elsewhere(window: &Window) {
    crate::platform::windows::configure_floating_panel(window);
}
