// SPDX-License-Identifier: AGPL-3.0-only
//! One request in flight. A paused player holds no queued playback work.
use crate::{frame::Frame, media::Limit};
use async_channel::{Receiver, Sender, bounded};
use qitu_view::decode::{Failure, GifStream};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub(super) struct GifFrame {
    pub(super) image: Arc<Frame>,
    pub(super) delay: Duration,
    pub(super) number: usize,
    pub(super) width: u32,
    pub(super) height: u32,
}

pub(super) struct GifWorker {
    request: Sender<()>,
    frames: Receiver<Result<Option<GifFrame>, Failure>>,
    cancel: Arc<AtomicBool>,
    pending: bool,
    ended: bool,
}

impl GifWorker {
    pub(super) async fn start(path: PathBuf, limit: Limit) -> Result<Self, Failure> {
        let permit = limit.enter().await;
        let (opened, ready) = bounded(1);
        let (request, commands) = bounded(1);
        let (results, frames) = bounded(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = Self {
            request,
            frames,
            cancel: cancel.clone(),
            pending: false,
            ended: false,
        };
        // image::Frames is not Send. Keep it on its own thread and hold the
        // playback permit until a cancelled decode has really stopped.
        thread::Builder::new()
            .name("qitu-gif".into())
            .spawn(move || {
                let _permit = permit;
                let mut stream = match GifStream::open(&path, &cancel) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = opened.try_send(Err(error));
                        return;
                    }
                };
                if opened.try_send(Ok(())).is_err() {
                    return;
                }
                let mut number = 0;
                while commands.recv_blocking().is_ok() {
                    let next = stream.next_frame().and_then(|next| {
                        let Some((picture, delay)) = next else {
                            return Ok(None);
                        };
                        let image =
                            Frame::new(picture.bgra, true, &cancel).ok_or(Failure::Cancelled)?;
                        number += 1;
                        Ok(Some(GifFrame {
                            image,
                            delay,
                            number,
                            width: picture.width,
                            height: picture.height,
                        }))
                    });
                    let end = !matches!(next, Ok(Some(_)));
                    if results.try_send(next).is_err() || end {
                        break;
                    }
                }
            })
            .map_err(|_| Failure::TooLarge)?;
        ready.recv().await.map_err(|_| Failure::Corrupt)??;
        Ok(worker)
    }

    pub(super) async fn next(&mut self) -> Result<Option<GifFrame>, Failure> {
        if self.ended {
            return Ok(None);
        }
        // If a wait is interrupted, the next call receives that same frame.
        if !self.pending {
            self.request.try_send(()).map_err(|_| Failure::Corrupt)?;
            self.pending = true;
        }
        let result = self.frames.recv().await.map_err(|_| Failure::Corrupt)?;
        self.pending = false;
        self.ended = !matches!(result, Ok(Some(_)));
        result
    }
}

impl Drop for GifWorker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.request.close();
        self.frames.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Delay, Rgba, RgbaImage, codecs::gif::GifEncoder};
    use std::{fs, sync::mpsc};

    #[test]
    fn paused_worker_resumes_in_order_and_releases_the_permit_on_close() {
        let path = std::env::temp_dir().join(format!("qitu-{}.gif", uuid::Uuid::new_v4()));
        {
            let mut gif = GifEncoder::new(fs::File::create_new(&path).unwrap());
            for red in [23, 87] {
                let pixels = RgbaImage::from_pixel(2, 1, Rgba([red, 12, 34, 255]));
                gif.encode_frame(image::Frame::from_parts(
                    pixels,
                    0,
                    0,
                    Delay::from_numer_denom_ms(60, 1),
                ))
                .unwrap();
            }
        }
        let limit = Limit::new(1);
        let mut player = gpui::block_on(GifWorker::start(path.clone(), limit.clone())).unwrap();
        assert!(player.frames.is_empty());
        for (number, red) in [(1, 23), (2, 87)] {
            let frame = gpui::block_on(player.next()).unwrap().unwrap();
            assert_eq!((frame.width, frame.height, frame.number), (2, 1, number));
            assert_eq!(frame.delay, Duration::from_millis(60));
            assert_eq!(
                &frame.image.thumbnail().as_bytes(0).unwrap()[..4],
                &[34, 12, red, 255]
            );
            assert!(player.frames.is_empty());
        }
        assert!(gpui::block_on(player.next()).unwrap().is_none());
        assert!(gpui::block_on(player.next()).unwrap().is_none());

        // Drop in the middle of a pass with the decoder asleep on a request.
        let mut paused = gpui::block_on(GifWorker::start(path.clone(), limit.clone())).unwrap();
        assert!(gpui::block_on(paused.next()).unwrap().is_some());
        let cancelled = paused.cancel.clone();
        let commands = paused.request.clone();
        drop(paused);
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(commands.is_closed());
        let (done, wait) = mpsc::channel();
        thread::spawn(move || {
            let _permit = gpui::block_on(limit.enter());
            let _ = done.send(());
        });
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        fs::remove_file(path).unwrap();
    }
}
