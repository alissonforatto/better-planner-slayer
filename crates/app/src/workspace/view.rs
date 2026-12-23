use super::*;
use planner_core::i18n::tr;
use planner_core::trf;

impl Workspace {
    pub(super) fn render_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if self.tab == Tab::History {
            return self.history.clone().into_any_element();
        }
        let doc = self.doc.read(cx);
        if let Some(error) = doc.load_error() {
            let p = Palette::of(cx);
            let message = trf!(
                "Não foi possível carregar o plano de {}. {error}",
                "Could not load the plan for {}. {error}",
                doc.date()
            );
            return div()
                .size_full()
                .flex()
                .justify_center()
                .p(px(20.))
                .child(
                    div()
                        .id("load-error")
                        .test_support()
                        .role(gpui_kit::Role::Alert)
                        .aria_label(SharedString::from(message.clone()))
                        .w_full()
                        .max_w(px(720.))
                        .h_auto()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.))
                        .self_start()
                        .p(px(12.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(p.danger.line)
                        .bg(p.danger.soft)
                        .text_color(p.danger.fg)
                        .text_size(px(13.))
                        .child(div().w_full().child(message))
                        .child(
                            text_button("retry-load", None, tr("Tentar de novo", "Retry"), Kind::Secondary, cx)
                                .on_click(cx.listener(|this, _, window, cx| this.retry_load(window, cx))),
                        ),
                )
                .into_any_element();
        }
        match self.tab {
            Tab::Plan => self.plan.clone().into_any_element(),
            Tab::Todo => self
                .todo
                .get_or_insert_with(|| {
                    let workspace = cx.weak_entity();
                    cx.new(|cx| TodoView::new(self.doc.clone(), workspace, window, cx))
                })
                .clone()
                .into_any_element(),
            Tab::Review => self
                .review
                .get_or_insert_with(|| {
                    let workspace = cx.weak_entity();
                    cx.new(|cx| ReviewView::new(self.doc.clone(), workspace, window, cx))
                })
                .clone()
                .into_any_element(),
            Tab::History => unreachable!("handled above"),
        }
    }

    /// Removed items and meetings waiting to be put back.
    pub(super) fn render_toasts(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let p = Palette::of(cx);
        let toasts: Vec<(u64, &'static str)> = self
            .doc
            .read(cx)
            .removals()
            .iter()
            .rev()
            .map(|removal| {
                let text = match removal.removed {
                    planner_core::plan::Removed::Entry { .. } => tr("Item removido", "Item removed"),
                    planner_core::plan::Removed::Meeting { .. } => tr("Reunião removida", "Meeting removed"),
                };
                (removal.seq, text)
            })
            .collect();
        if toasts.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .left(px(16.))
                .bottom(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(toasts.into_iter().map(|(seq, text)| {
                    div()
                        .id(("toast", seq))
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(text)
                        .occlude()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .py(px(6.))
                        .pl(px(12.))
                        .pr(px(6.))
                        .rounded(px(8.))
                        .bg(p.inverse)
                        .text_color(p.inverse_fg)
                        .text_size(px(13.))
                        .shadow_lg()
                        .child(text)
                        .child(
                            text_button(("undo", seq), Some("undo"), tr("Desfazer", "Undo"), Kind::Secondary, cx)
                                .h(px(28.))
                                .px(px(8.))
                                .on_click(cx.listener(move |this, _, _, cx| this.doc.update(cx, |doc, cx| doc.undo(seq, cx)))),
                        )
                })),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        // Copying the plan changes the title at once rather than at the next tick.
        self.update_title(window);
        let top_bar = self.render_top_bar(window, cx);
        let font = Font {
            features: FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])),
            ..gpui_kit::font(p.font)
        };

        let root = div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.workspace_background())
            .text_color(p.fg)
            .font(font)
            .text_size(px(14.))
            .line_height(px(20.))
            .on_action(Self::unless_wizard::<TabPlan>(cx, |this, window, cx| {
                this.select_tab(Tab::Plan, window, cx)
            }))
            .on_action(Self::unless_wizard::<TabTodo>(cx, |this, window, cx| {
                this.select_tab(Tab::Todo, window, cx)
            }))
            .on_action(Self::unless_wizard::<TabReview>(cx, |this, window, cx| {
                this.select_tab(Tab::Review, window, cx)
            }))
            .on_action(Self::unless_wizard::<TabHistory>(cx, |this, window, cx| {
                this.select_tab(Tab::History, window, cx)
            }))
            .on_action(Self::unless_setup::<CopyMessage>(cx, |this, _, cx| this.copy_current(cx)))
            .on_action(Self::unless_wizard::<NewItem>(cx, |this, window, cx| {
                this.select_tab(Tab::Plan, window, cx);
                this.plan.update(cx, |view, cx| view.new_item(window, cx));
            }))
            .on_action(Self::unless_setup::<MoveItemUp>(cx, |this, window, cx| {
                this.move_item(-1, window, cx)
            }))
            .on_action(Self::unless_setup::<MoveItemDown>(cx, |this, window, cx| {
                this.move_item(1, window, cx)
            }))
            .on_action(Self::unless_wizard::<PreviousDay>(cx, |this, window, cx| {
                this.step_day(-1, window, cx)
            }))
            .on_action(Self::unless_wizard::<NextDay>(cx, |this, window, cx| this.step_day(1, window, cx)))
            .on_action(Self::unless_wizard::<GoToday>(cx, |this, window, cx| {
                this.go_to(this.clock.date(), window, cx)
            }))
            .on_action(Self::unless_wizard::<OpenSettings>(cx, |this, window, cx| {
                this.open_setup(window, cx)
            }))
            .on_action(Self::unless_wizard::<SaveNow>(cx, |this, _, cx| this.save_now(cx)))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.can_close(window, cx) {
                    cx.quit();
                }
            }))
            // The root's own Tab handling knows about focus traps; a text field must not swallow the key first.
            .on_action(cx.listener(|_, _: &NextField, window, cx| {
                if let Ok(action) = cx.build_action("root::Tab", None) {
                    window.dispatch_action(action, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &PreviousField, window, cx| {
                if let Ok(action) = cx.build_action("root::TabPrev", None) {
                    window.dispatch_action(action, cx);
                }
            }))
            .child(top_bar);
        let body = div().relative().flex_1().min_h_0().w_full();
        let body = match self.settings_page(cx) {
            Some(page) => body.child(page),
            // Settings with unsaved edits stay off screen; only first-time setup is drawn over a tab.
            None => body.child(self.render_content(window, cx)).children(
                self.setup
                    .as_ref()
                    .filter(|(view, _)| !view.read(cx).is_page())
                    .map(|(view, _)| view.clone()),
            ),
        };
        root.children(self.render_strips(cx)).child(body).children(self.render_toasts(cx))
    }
}
