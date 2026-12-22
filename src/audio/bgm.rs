//! BGM sample source: a track's PCM from `thbgm.dat`, published block by
//! block to the mixer.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// One stereo frame of `thbgm.dat`: s16 LE left, right.
pub type Frame = [i16; 2];

/// Frames per publication block: 0.25 s at 44.1 kHz.
pub const BLOCK: usize = 11025;
/// Streaming ring: 16 chunks (4.0 s).
pub const RING_FRAMES: usize = 16 * BLOCK;

/// Publishes `[0, len)` frames; readers never block and see silence until
/// their block is ready.
pub struct Pcm {
    len: usize,
    blocks: Box<[OnceLock<Box<[Frame]>>]>,
    ready: AtomicUsize,
    underrun: AtomicBool,
}

impl Pcm {
    pub fn new(len: usize) -> Arc<Self> {
        Arc::new(Self {
            len,
            blocks: (0..len.div_ceil(BLOCK)).map(|_| OnceLock::new()).collect(),
            ready: AtomicUsize::new(0),
            underrun: AtomicBool::new(false),
        })
    }

    pub fn from_frames(s: &[Frame]) -> Arc<Self> {
        let p = Self::new(s.len());
        let mut w = PcmWriter::new(p.clone());
        w.push(s);
        w.finish();
        p
    }

    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn ready(&self) -> usize {
        self.ready.load(Ordering::Acquire)
    }
    pub fn underrun(&self) -> bool {
        self.underrun.load(Ordering::Relaxed)
    }
    pub fn get(&self, i: usize) -> Frame {
        if let Some(frame) = self
            .blocks
            .get(i / BLOCK)
            .and_then(|b| b.get())
            .and_then(|block| block.get(i % BLOCK))
        {
            *frame
        } else {
            self.underrun.store(true, Ordering::Relaxed);
            [0, 0]
        }
    }
}

type OnBlock = Box<dyn FnMut(&Arc<Pcm>, usize) -> bool + Send>;

pub struct PcmWriter {
    pcm: Arc<Pcm>,
    cur: Vec<Frame>,
    on_block: OnBlock,
}

impl PcmWriter {
    pub fn new(pcm: Arc<Pcm>) -> Self {
        Self::with(pcm, |_, _| true)
    }
    pub fn with(pcm: Arc<Pcm>, mut on_block: impl FnMut(&Arc<Pcm>, usize) -> bool + Send + 'static) -> Self {
        Self {
            pcm,
            cur: Vec::with_capacity(BLOCK),
            on_block: Box::new(move |p, r| on_block(p, r)),
        }
    }
    pub fn missing(&self) -> usize {
        self.pcm.len - self.pcm.ready() - self.cur.len()
    }
    pub fn push(&mut self, mut s: &[Frame]) -> bool {
        while !s.is_empty() && self.missing() > 0 {
            let room = (BLOCK - self.cur.len()).min(self.missing());
            let n = room.min(s.len());
            self.cur.extend_from_slice(&s[..n]);
            s = &s[n..];
            if (self.cur.len() == BLOCK || self.missing() == 0) && !self.publish() {
                return false;
            }
        }
        true
    }
    fn publish(&mut self) -> bool {
        let p = &self.pcm;
        let ready = p.ready();
        let b = std::mem::replace(&mut self.cur, Vec::with_capacity(BLOCK));
        let n = b.len();
        let _ = p.blocks[ready / BLOCK].set(b.into_boxed_slice());
        p.ready.store(ready + n, Ordering::Release);
        (self.on_block)(p, ready + n)
    }
    pub fn finish(&mut self) {
        let m = self.missing();
        if m > 0 {
            log::warn!("bgm: decoded {} frames, padding to {}", self.pcm.len - m, self.pcm.len);
            let z = vec![[0, 0]; m];
            self.push(&z);
        } else if !self.cur.is_empty() {
            self.publish();
        }
    }
}

pub fn pcm_frames(bytes: &[u8]) -> Vec<Frame> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])])
        .collect()
}

/// Read `len_frames` stereo frames starting at byte `offset` from a BGM
/// archive (`thbgm.dat`), publishing them to `w`.
pub fn stream_file(
    path: &Path,
    offset: u64,
    len_frames: usize,
    w: &mut PcmWriter,
) -> std::io::Result<()> {
    let file = std::fs::File::open(path)?;
    let file = Arc::new(Mutex::new(file));
    stream_file_shared(file, offset, len_frames, w)
}

pub fn stream_file_shared(
    file: Arc<Mutex<std::fs::File>>,
    offset: u64,
    len_frames: usize,
    w: &mut PcmWriter,
) -> std::io::Result<()> {
    let mut at = 0usize;
    {
        let mut f = file.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        f.seek(SeekFrom::Start(offset))?;
    }
    while at < len_frames {
        let n = if at == 0 {
            RING_FRAMES
        } else {
            1 << 18
        }
        .min(len_frames - at);
        let mut buf = vec![0u8; n * 4];
        {
            let mut f = file.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            f.read_exact(&mut buf)?;
        }
        if !w.push(&pcm_frames(&buf)) {
            return Ok(());
        }
        at += n;
    }
    w.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_writer_stops_on_callback_and_reports_underrun() {
        let p = Pcm::new(BLOCK + 4);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_for_cb = seen.clone();
        let mut w = PcmWriter::with(p.clone(), move |_, ready| {
            seen_for_cb
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(ready);
            true
        });
        let frames = vec![[7, 8]; BLOCK + 4];
        assert!(w.push(&frames));
        let seen_values = seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(*seen_values, [BLOCK, BLOCK + 4]);
        drop(seen_values);
        assert_eq!(p.get(0), [7, 8]);
        assert_eq!(p.get(BLOCK), [7, 8]);
        assert_eq!(p.get(BLOCK + 3), [7, 8]);
        assert!(!p.underrun());
        // Reading past a partial final block reports underrun instead of
        // indexing outside the published block.
        assert_eq!(p.get(BLOCK + 4), [0, 0]);
        assert!(p.underrun());

        let p2 = Pcm::new(BLOCK * 2);
        let mut w2 = PcmWriter::with(p2.clone(), |_, _| false);
        assert!(!w2.push(&[[1, 1]; BLOCK + 5]));
        assert_eq!(p2.ready(), BLOCK);
    }

    #[test]
    fn pcm_writer_blocks_cut_and_pad() {
        let len = BLOCK + 3;
        let p = Pcm::new(len);
        let mut w = PcmWriter::new(p.clone());
        w.push(&[[5, 5]; 10]);
        w.finish();
        assert_eq!(p.ready(), len);
        assert_eq!((p.get(9), p.get(10), p.get(len - 1)), ([5, 5], [0, 0], [0, 0]));
        assert_eq!(pcm_frames(&[1, 0, 2, 0, 3, 0, 4, 0]), [[1, 2], [3, 4]]);
    }
}
