// SPDX-License-Identifier: AGPL-3.0-only
//! Keep the folder being managed identifiable through the confirmation step.
use super::*;
use gpui::{Role, ScrollStrategy, SharedString, UniformListScrollHandle, uniform_list};
use std::ops::Range;

#[cfg(test)]
mod tests;

pub(in crate::app) struct FolderTarget {
    session: u64,
    id: SharedString,
    address: quick::FolderAddress,
    scroll: Option<UniformListScrollHandle>,
}

impl FolderTarget {
    pub(super) fn new(catalog: &Catalog, index: usize, removing: bool) -> Self {
        let address = quick::FolderAddress::new(catalog, index);
        let depth = address.trail.len();
        let expand = depth > 4 || depth > 1 && address.label.full.encode_utf16().count() > 50;
        let scroll = (removing && expand).then(|| {
            let scroll = UniformListScrollHandle::new();
            scroll.scroll_to_item(address.reveal, ScrollStrategy::Center);
            scroll
        });
        Self {
            session: catalog.session,
            id: catalog.library().folders[index].id.clone().into(),
            address,
            scroll,
        }
    }

    pub(super) fn context(&self) -> SharedString {
        self.address.label.full.clone()
    }

    pub(super) fn nested_hint(&self) -> bool {
        self.address.label.hint.is_some()
    }

    pub(super) fn expanded(&self) -> bool {
        self.scroll.is_some()
    }

    pub(super) fn scroll(&self) -> Option<ScrollHandle> {
        Some(self.scroll.as_ref()?.0.borrow().base_handle.clone())
    }

    pub(super) fn identity(&self) -> (u64, SharedString) {
        (self.session, self.id.clone())
    }

    pub(super) fn heading(&self, t: Theme) -> Div {
        let label = &self.address.label;
        div().child(
            div()
                .id("managed-folder")
                .role(Role::Label)
                .aria_value(self.context())
                .tooltip(shell::tip(t, self.context()))
                .px(px(9.))
                .py(px(6.))
                .text_size(px(12.))
                .text_color(rgb(t.muted))
                .child(div().truncate().child(label.name.clone()))
                .when_some(label.hint.clone(), |d, hint| {
                    d.child(
                        div()
                            .text_color(rgb(t.ink))
                            .truncate()
                            .child(format!("第 {} 层 · {hint}", self.address.trail.len())),
                    )
                }),
        )
    }

    pub(super) fn confirm(&self, t: Theme, cx: &mut Context<Viewer>) -> Div {
        let label = &self.address.label;
        let title = div()
            .id("delete-folder-path")
            .role(Role::Label)
            .aria_value(self.context())
            .tooltip(shell::tip(t, self.context()))
            .font_weight(FontWeight::SEMIBOLD);
        let Some(scroll) = &self.scroll else {
            return div().child(title.child(self.context()));
        };
        let depth = self.address.trail.len();
        let mut help = format!("共 {depth} 层");
        if let Some(n) = self.address.ordinal {
            help.push_str(&format!(" · 同名第 {n} 项"));
        }
        if depth > 4 {
            help.push_str("    ↑ ↓ 或滚轮核对路径");
        }
        let list = uniform_list(
            "delete-folder-levels",
            depth,
            cx.processor(move |s, range: Range<usize>, _, _| {
                let Some(target) = s.popup.as_ref().and_then(|p| p.folder_target.as_deref()) else {
                    return Vec::new();
                };
                let address = &target.address;
                let folders = &s.catalog.library().folders;
                range
                    .map(|i| {
                        let name = &folders[address.trail[i]].name;
                        let full = format!("第 {} 层 · {name}", i + 1);
                        div()
                            .id(("folder-level", i))
                            .role(Role::Label)
                            .aria_value(full.clone())
                            .tooltip(shell::tip(t, full))
                            .w_full()
                            .min_w_0()
                            .h(px(SHORTCUT_ROW))
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(px(4.))
                            .when(i == address.reveal, |d| {
                                d.bg(rgb(t.active)).text_color(rgb(t.accent))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(47.))
                                    .text_color(rgb(t.muted))
                                    .child((i + 1).to_string()),
                            )
                            .child(div().min_w_0().flex_1().truncate().child(name.clone()))
                    })
                    .collect()
            }),
        );
        div()
            .child(title.truncate().child(label.name.clone()))
            .child(
                div()
                    .my(px(4.))
                    .text_color(rgb(t.muted))
                    .text_size(px(12.))
                    .child(help),
            )
            .child(
                div()
                    .w_full()
                    .h(px(depth.min(4) as f32 * SHORTCUT_ROW))
                    .flex()
                    .flex_col()
                    .text_size(px(12.))
                    .child(tag_list::rows(t, scroll, list)),
            )
    }
}

pub(super) fn same_folder(
    catalog: &Catalog,
    folder: FolderRef,
    expected: Option<&(u64, SharedString)>,
) -> bool {
    match folder {
        FolderRef::Smart(_) => expected.is_none(),
        FolderRef::Folder(index) => expected.is_some_and(|(session, id)| {
            catalog.session == *session
                && catalog
                    .library
                    .as_ref()
                    .and_then(|lib| lib.folders.get(index))
                    .is_some_and(|f| f.id == id.as_str())
        }),
    }
}
