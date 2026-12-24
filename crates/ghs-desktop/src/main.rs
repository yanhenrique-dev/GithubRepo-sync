//! GithubRepo-sync desktop — frontend nativo em GPUI Kit 1.1.0.
//! M0/M5: esqueleto inicial do app para validar build, janela, tema e componentes.
#![forbid(unsafe_code)]

use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::*;

struct GithubRepoSyncApp {
    version: String,
    clicks: usize,
}

impl Render for GithubRepoSyncApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(Label::new("GithubRepo-sync"))
            .child(Label::new(format!("versão {}", self.version)))
            .child(
                Button::new("hello")
                    .primary()
                    .label(format!("Cliques: {}", self.clicks))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    })),
            )
    }
}

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);
        open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| GithubRepoSyncApp {
                version: env!("CARGO_PKG_VERSION").to_string(),
                clicks: 0,
            })
        })
        .detach_and_log_err(cx);
    });
}
