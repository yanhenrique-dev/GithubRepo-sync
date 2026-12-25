//! Opções de janela e marca vetorial da barra personalizada (titlebar).

use gpui_kit::component::TitleBar;
use gpui_kit::{Bounds, WindowBounds, WindowDecorations, WindowOptions, point, px, size};

/// Marca vetorial da v1 (`#i-mark` do index.html) usada no titlebar custom.
pub const BRAND_MARK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.5 20 7.8v8.4L12 20.5 4 16.2V7.8L12 3.5Z"/><path d="m7.5 12 3 3 6-6"/></svg>"##;

/// Janela com decoracao client-side e TitleBar do GPUI Kit, para a barra
/// personalizada desenhar os controles e o topbar da v1 sem chrome duplicado.
pub fn desktop_window_options() -> WindowOptions {
    let mut options = WindowOptions {
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(960.), px(560.))),
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(80.), px(60.)),
            size: size(px(1280.), px(820.)),
        })),
        app_id: Some("repodeck".into()),
        ..TitleBar::window_options()
    };
    if let Some(titlebar) = &mut options.titlebar {
        titlebar.title = Some("RepoDeck".into());
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::TitleBar;
    use gpui_kit::prelude::*;
    use gpui_kit::{Context, Entity, IntoElement, Render, Window, WindowHandle, div, px, size};

    struct TitleHarness;

    impl Render for TitleHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                TitleBar::new()
                    .h(px(48.))
                    .px(px(24.))
                    .child(div().id("custom-topbar").child("RepoDeck")),
            )
        }
    }

    #[gpui_kit::test]
    fn titlebar_personalizada_renderiza_headless(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::base::Root;
        use gpui_kit::test::TestWindowExt;

        cx.update(gpui_kit::init);
        let mut content: Option<Entity<TitleHarness>> = None;
        let build = |window: &mut Window, cx: &mut Context<Root>| {
            let view = cx.new(|_| TitleHarness);
            content = Some(view.clone());
            Root::new(view, window, cx)
        };
        let handle: WindowHandle<Root> = cx.open_window(size(px(1280.), px(820.)), build);
        cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            assert!(window.find("title-bar").visible());
        })
        .unwrap();
        assert!(content.is_some());
    }

    #[test]
    fn titlebar_personalizada_usa_csd_e_marca_v1() {
        let opts = desktop_window_options();
        assert!(matches!(
            opts.window_decorations,
            Some(WindowDecorations::Client)
        ));
        let titlebar = opts.titlebar.expect("titlebar options");
        assert!(titlebar.appears_transparent);
        assert_eq!(titlebar.title.as_deref(), Some("RepoDeck"));
        assert!(opts.app_owns_titlebar_drag);
        assert_eq!(opts.app_id.as_deref(), Some("repodeck"));
        assert_eq!(opts.window_min_size, Some(size(px(960.), px(560.))));
        assert!(BRAND_MARK_SVG.starts_with(b"<svg"));
        assert!(
            std::str::from_utf8(BRAND_MARK_SVG)
                .unwrap()
                .contains("M12 3.5 20 7.8v8.4L12 20.5 4 16.2V7.8L12 3.5Z")
        );
    }
}
