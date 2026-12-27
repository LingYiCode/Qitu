// SPDX-License-Identifier: AGPL-3.0-only
//! An independent read-only still. No window retains a catalog or borrows a gallery texture.
use super::*;
use crate::media::{Job, Limit};
use gpui::WindowHandle;
use qitu_view::{
    decode::{self, Failure},
    organizer::MediaSource,
};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

mod view;

const MAX_WINDOWS: usize = 3;
const EDGE: u32 = 1224; // At most 1,498,176 pixels, including square images.
const TITLE: &str = "栖图 · 参考窗";

#[derive(Default)]
pub(super) struct References {
    slots: Vec<Rc<Slot>>,
    // Serialize reference decodes, including a cancelled job finishing off-thread.
    decoder: Option<Limit>,
}

// A pending open counts against the limit. Only the workspace owns the slot.
// Removing it before GPUI creates the window invalidates the weak reservation.
struct Slot {
    index: usize,
    asset: String,
    handle: Cell<Option<WindowHandle<Reference>>>,
}

enum Reservation {
    New(Weak<Slot>),
    Existing(Option<WindowHandle<Reference>>),
    Full,
}

impl References {
    fn reserve(&mut self, index: usize, asset: &str) -> Reservation {
        if let Some(slot) = self.slots.iter().find(|s| s.asset == asset) {
            return Reservation::Existing(slot.handle.get());
        }
        if self.slots.len() >= MAX_WINDOWS {
            return Reservation::Full;
        }
        let slot = Rc::new(Slot {
            index,
            asset: asset.to_owned(),
            handle: Cell::new(None),
        });
        let pending = Rc::downgrade(&slot);
        self.slots.push(slot);
        Reservation::New(pending)
    }

    pub(super) fn retain_live(&mut self, assets: &[Asset], cx: &mut App) {
        self.slots.retain(|slot| {
            if slot.live(assets) {
                return true;
            }
            slot.close(cx);
            false
        });
    }

    pub(super) fn close_all(&mut self, cx: &mut App) {
        for slot in self.slots.drain(..) {
            slot.close(cx);
        }
    }
}

impl Slot {
    fn live(&self, assets: &[Asset]) -> bool {
        assets
            .get(self.index)
            .is_some_and(|a| a.id == self.asset && a.removed == 0)
    }

    fn close(&self, cx: &mut App) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.update(cx, |s, w, cx| {
                s.release(cx, Some(w));
                w.remove_window();
            });
        }
    }
}

impl Catalog {
    pub(super) fn reference_index(&self, selection: &BTreeSet<usize>) -> Option<usize> {
        if selection.len() != 1 || self.selected_asset(selection)?.removed != 0 {
            return None;
        }
        self.current()
    }
}

impl Viewer {
    pub(super) fn open_reference(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(index) = self.catalog.reference_index(&self.selection) else {
            self.message("请先选择一张未移入回收站的素材。", cx);
            return;
        };
        let asset = self.catalog.asset(index);
        self.references
            .slots
            .retain(|s| s.handle.get().is_none_or(|h| h.read(cx).is_ok()));
        let reservation = match self.references.reserve(index, &asset.id) {
            Reservation::New(reservation) => reservation,
            Reservation::Existing(handle) => {
                if let Some(handle) = handle {
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, w, _| {
                            #[cfg(windows)]
                            crate::platform::activate_reference(w);
                            #[cfg(target_os = "linux")]
                            w.activate_window();
                        });
                    });
                }
                return;
            }
            Reservation::Full => {
                self.message("最多同时打开 3 张参考图，请先关闭一个参考窗。", cx);
                return;
            }
        };

        let item = self.catalog.entry(index);
        let (path, thumb) = item.paths();
        let source = Source {
            path,
            thumb,
            poster: item.thumbnail_only(),
        };
        let title: String = asset
            .entry
            .title
            .chars()
            .filter(|ch| !ch.is_control())
            .take(128)
            .collect();
        let portrait = asset.entry.height > asset.entry.width;
        let limit = self
            .references
            .decoder
            .get_or_insert_with(|| Limit::new(1))
            .clone();
        let options = options(window, portrait, self.references.slots.len() - 1, cx);
        let pending = reservation.clone();
        let background = ImageBackground::selected(&self.prefs);
        let open = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut view = Reference::new(background, window, cx);
                if let Some(slot) = pending.upgrade() {
                    slot.handle.set(Some(WindowHandle::new(
                        Window::window_handle(window).window_id(),
                    )));
                    window.set_window_title(&format!("{TITLE} · {title}"));
                    view.load(source, limit, cx);
                } else {
                    // The owning asset or library disappeared before window creation.
                    window.defer(cx, |w, _| w.remove_window());
                }
                view
            })
        });
        cx.spawn(async move |weak, cx| {
            if let Err(error) = open.await
                && let Some(slot) = reservation.upgrade()
            {
                let _ = weak.update(cx, |s, cx| {
                    s.references.slots.retain(|other| !Rc::ptr_eq(other, &slot));
                    s.message(format!("无法打开参考窗。{error}"), cx);
                });
            }
        })
        .detach();
    }
}

fn options(window: &Window, portrait: bool, offset: usize, cx: &App) -> WindowOptions {
    let display = window.display(cx);
    let display_id = display.as_ref().map(|d| d.id());
    let mut extent = if portrait {
        size(px(352.), px(488.))
    } else {
        size(px(464.), px(356.))
    };
    let bounds = if let Some(display) = display {
        let work = display.visible_bounds();
        extent.width = extent.width.min(work.size.width * 0.94);
        extent.height = extent.height.min(work.size.height * 0.90);
        let inset = px(28. + 32. * offset as f32);
        let x = (work.right() - extent.width - inset).max(work.left());
        let y = (work.top() + inset).min(work.bottom() - extent.height);
        Bounds::new(point(x, y), extent)
    } else {
        Bounds::centered(display_id, extent, cx)
    };
    WindowOptions {
        display_id,
        #[cfg(target_os = "linux")]
        app_id: Some("Qitu".into()),
        #[cfg(target_os = "linux")]
        is_minimizable: cx.compositor_name() != "Wayland",
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(
            px(264.).min(extent.width),
            px(194.).min(extent.height),
        )),
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Source {
    path: PathBuf,
    thumb: Option<PathBuf>,
    poster: bool,
}

impl Source {
    fn picture(
        &self,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(decode::Picture, Option<&'static str>), Failure> {
        if self.poster {
            let path = self.thumb.as_deref().ok_or(Failure::Missing)?;
            return decode::load(path, None, EDGE, cancel).map(|pic| (pic, Some("仅显示缩略图")));
        }
        match decode::load(&self.path, None, EDGE, cancel) {
            Ok(pic) => Ok((pic, None)),
            Err(Failure::Cancelled) => Err(Failure::Cancelled),
            Err(error) => {
                let path = self.thumb.as_deref().ok_or(error)?;
                decode::load(path, None, EDGE, cancel)
                    .map(|pic| (pic, Some("原图无法读取，仅显示缩略图")))
                    .map_err(|fallback| {
                        if fallback == Failure::Cancelled {
                            fallback
                        } else {
                            error
                        }
                    })
            }
        }
    }
}

struct Reference {
    focus: FocusHandle,
    job: Option<Job>,
    image: Load,
    note: Option<&'static str>,
    transform: view::Transform,
    background: ImageBackground,
    drag: Option<Point<Pixels>>,
    #[cfg(windows)]
    pinned: bool,
    #[cfg(windows)]
    pin_error: bool,
}

impl Reference {
    fn new(background: ImageBackground, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Keep the photo surround neutral, as in the main single-image preview.
        appearance(window, true);
        cx.observe_window_appearance(window, |_, w, _| appearance(w, true))
            .detach();
        cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() && s.drag.take().is_some() {
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|s, cx| s.release(cx, None)).detach();
        Self {
            focus,
            job: None,
            image: Load::Pending,
            note: None,
            transform: Default::default(),
            background,
            drag: None,
            #[cfg(windows)]
            pinned: false,
            #[cfg(windows)]
            pin_error: false,
        }
    }

    fn load(&mut self, source: Source, limit: Limit, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |weak, cx| {
            let permit = limit.enter().await;
            let result = executor
                .spawn(async move {
                    let _permit = permit;
                    let (pic, note) = source.picture(&token)?;
                    let (frame, width, height) =
                        crate::frame::Frame::from_picture(pic, false, &token)
                            .ok_or(Failure::Cancelled)?;
                    Ok((Load::Ready(frame, width, height), note))
                })
                .await;
            let _ = weak.update(cx, |s, cx| {
                (s.image, s.note) = result.unwrap_or_else(|err| (Load::Failed(err), None));
                cx.notify();
            });
        });
        self.job = Some(Job::new(cancel, task));
    }

    fn release(&mut self, cx: &mut App, window: Option<&mut Window>) {
        self.job = None;
        if let Load::Ready(image, ..) = std::mem::replace(&mut self.image, Load::Pending) {
            image.release(cx, window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_opens_also_deduplicate_and_obey_the_limit() {
        let mut windows = References::default();
        let Reservation::New(first) = windows.reserve(7, "first") else {
            panic!()
        };
        assert!(matches!(windows.reserve(8, "second"), Reservation::New(_)));
        assert!(matches!(windows.reserve(9, "third"), Reservation::New(_)));
        assert!(matches!(windows.reserve(10, "fourth"), Reservation::Full));
        assert!(matches!(
            windows.reserve(7, "first"),
            Reservation::Existing(None)
        ));
        // Closing the workspace must also invalidate a not-yet-created window,
        // even after the same library and asset are opened again.
        windows.slots.clear();
        assert!(matches!(windows.reserve(7, "first"), Reservation::New(_)));
        assert!(first.upgrade().is_none());
    }

    #[test]
    fn references_require_a_single_live_selection_but_survive_navigation() {
        let (library, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
        let mut catalog = Catalog {
            library: Some(library),
            visible: vec![0, 1],
            ..Default::default()
        };
        let selection = BTreeSet::from([0]);
        assert_eq!(catalog.reference_index(&selection), Some(0));
        assert_eq!(catalog.reference_index(&BTreeSet::new()), None);
        assert_eq!(catalog.reference_index(&BTreeSet::from([0, 1])), None);
        let mut windows = References::default();
        windows.reserve(0, &catalog.asset(0).id);
        let slot = &windows.slots[0];
        catalog.selected = 1;
        assert_eq!(catalog.reference_index(&selection), None);
        assert!(slot.live(&catalog.library().assets));
        catalog
            .library
            .as_mut()
            .unwrap()
            .apply(&[0], Edit::Trash(true))
            .unwrap();
        assert!(!slot.live(&catalog.library().assets));
        catalog.selected = 0;
        assert_eq!(catalog.reference_index(&selection), None);
        assert!(!slot.live(&catalog.library().assets[1..]));
        assert!(!slot.live(&[]));
    }

    #[test]
    fn decoding_is_bounded_and_reports_missing_originals_and_posters() {
        let cancel = Arc::new(AtomicBool::new(false));
        let (library, _dir) = demo::open(&cancel).unwrap();
        let (path, thumb) = library.entry(0).paths();
        let mut source = Source {
            path,
            thumb,
            poster: false,
        };
        let (original, note) = source.picture(&cancel).unwrap();
        assert!(note.is_none());
        assert!(original.bgra.width() * original.bgra.height() <= 1_500_000);
        source.path = library.root.join("missing.jpg");
        let (poster, note) = source.picture(&cancel).unwrap();
        assert!(note.is_some_and(|s| s.contains("原图")));
        assert_eq!(poster.width.max(poster.height), 360);
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(source.picture(&cancel), Err(Failure::Cancelled)));
        cancel.store(false, Ordering::Relaxed);
        source.thumb = None;
        assert!(matches!(source.picture(&cancel), Err(Failure::Missing)));
        // A legacy poster-only item must never fall through to the original.
        source.path = library.entry(0).paths().0;
        source.poster = true;
        assert!(matches!(source.picture(&cancel), Err(Failure::Missing)));
    }
}
