// SPDX-License-Identifier: AGPL-3.0-only
//! Keep internal drags separate from the platform's external file drops.
use super::*;
use gpui::{RenderImage, Stateful};
use std::cell::Cell;

struct Payload {
    library: PathBuf,
    source: String,
    ids: Vec<usize>,
}

// GPUI registers one value per visible card. Only a drag past the mouse threshold
// takes a snapshot of the selection. Dropping outside a folder just drops the value.
#[derive(Default)]
pub(in crate::app) struct DragAssets(Cell<Option<Box<Payload>>>);

impl DragAssets {
    pub(in crate::app) fn take_ids(&self, viewer: &Viewer) -> Option<Vec<usize>> {
        let payload = self.0.take()?;
        let library = viewer.catalog.library.as_ref()?;
        if viewer.work.is_some() || library.root != payload.library {
            return None;
        }
        let first = *payload.ids.first()?;
        if library.assets.get(first)?.id != payload.source
            || payload
                .ids
                .iter()
                .any(|&id| library.assets.get(id).is_none_or(|item| item.removed != 0))
        {
            return None;
        }
        Some(payload.ids)
    }

    fn start(&self, viewer: &Viewer, id: usize, position: Point<Pixels>) -> DragPreview {
        let mut preview = DragPreview {
            position,
            image: None,
            theme: viewer.theme,
            title: String::new(),
        };
        if viewer.work.is_none()
            && let Some(library) = &viewer.catalog.library
            && let Some(asset) = library.assets.get(id)
            && asset.removed == 0
        {
            let ids = if viewer.selection.contains(&id) {
                viewer.selected_ids()
            } else {
                vec![id]
            };
            preview.title = if ids.len() == 1 {
                asset.entry.title.clone()
            } else {
                format!("{} 项素材", ids.len())
            };
            if let Some(Load::Ready(frame, ..)) = viewer.images.thumbnail(id) {
                preview.image = Some(frame.thumbnail());
            }
            self.0.set(Some(Box::new(Payload {
                library: library.root.clone(),
                source: library.assets[ids[0]].id.clone(),
                ids,
            })));
        }
        preview
    }
}

struct DragPreview {
    position: Point<Pixels>,
    image: Option<Arc<RenderImage>>,
    theme: Theme,
    title: String,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        div()
            .pl(self.position.x + px(12.))
            .pt(self.position.y + px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .w(px(164.))
                    .p(px(6.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(t.edge))
                    .bg(rgb(t.soft))
                    .shadow_md()
                    .font_family(crate::platform::UI_FONT)
                    .text_size(px(13.))
                    .text_color(rgb(t.ink))
                    .when_some(self.image.clone(), |d, frame| {
                        d.child(
                            img(frame)
                                .size(px(36.))
                                .rounded(px(3.))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .when(self.image.is_none(), |d| {
                        d.child(icon("picture", 18., t.muted))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.title.clone()),
                    ),
            )
    }
}

pub(super) fn draggable(card: Stateful<Div>, id: usize, cx: &mut Context<Viewer>) -> Stateful<Div> {
    let viewer = cx.entity();
    card.on_drag(DragAssets::default(), move |drag, position, _, cx| {
        let preview = drag.start(viewer.read(cx), id, position);
        cx.new(|_| preview)
    })
}
