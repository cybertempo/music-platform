//! Chunks on their way: what has arrived can be played before the rest is there.
//!
//! Waiting for a whole chunk would delay every start and every seek by the time a megabyte
//! takes. A chunk is still written, checked and marked as done only once it is complete.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinHandle};

use crate::asset::{Asset, CacheError};
use crate::fetch::FetchError;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The start of a chunk, as far as it has arrived.
#[derive(Default)]
pub(crate) struct Arrived {
    pieces: Vec<Bytes>,
    len: u64,
}

impl Arrived {
    /// What follows `offset`, up to the end of the piece it is in.
    fn at(&self, mut offset: u64) -> Option<Bytes> {
        if offset >= self.len {
            return None;
        }
        for p in &self.pieces {
            if offset < p.len() as u64 {
                return Some(p.slice(offset as usize..));
            }
            offset -= p.len() as u64;
        }
        None
    }

    /// Whether `bytes`, at `offset`, agrees with what is here.
    fn agrees(&self, mut offset: u64, mut bytes: &[u8]) -> bool {
        while let Some(known) = self.at(offset).filter(|_| !bytes.is_empty()) {
            let n = known.len().min(bytes.len());
            if known[..n] != bytes[..n] {
                return false;
            }
            offset += n as u64;
            bytes = &bytes[n..];
        }
        true
    }
}

/// The chunks of one asset that aren't complete yet.
#[derive(Default)]
pub(crate) struct Live(Mutex<HashMap<usize, watch::Sender<Arrived>>>);

impl Live {
    fn chunk(&self, i: usize) -> watch::Sender<Arrived> {
        lock(&self.0).entry(i).or_default().clone()
    }

    /// Starts receiving chunk `i`. What an earlier try brought stays, because a player may
    /// have it: the new bytes have to agree with it.
    pub(crate) fn receive(&self, i: usize) -> Receiving {
        Receiving {
            chunk: self.chunk(i),
            pos: 0,
            agrees: true,
        }
    }

    /// Chunk `i` is on disk now.
    pub(crate) fn landed(&self, i: usize) {
        lock(&self.0).remove(&i);
    }

    /// The file starts over: nothing that arrived belongs to it any more.
    pub(crate) fn clear(&self) {
        lock(&self.0).clear();
    }
}

/// Passes on the bytes of one chunk as they come.
pub(crate) struct Receiving {
    chunk: watch::Sender<Arrived>,
    pos: u64,
    agrees: bool,
}

impl Receiving {
    /// The chunk is asked for again from its start.
    pub(crate) fn again(&mut self) {
        self.pos = 0;
    }

    /// Whether everything that came agrees with what was passed on before.
    pub(crate) fn agrees(&self) -> bool {
        self.agrees
    }

    pub(crate) fn push(&mut self, piece: Bytes) {
        let known = {
            let have = self.chunk.borrow();
            self.agrees &= have.agrees(self.pos, &piece);
            have.len.saturating_sub(self.pos).min(piece.len() as u64)
        };
        self.pos += piece.len() as u64;
        if self.agrees && known < piece.len() as u64 {
            let new = piece.slice(known as usize..);
            self.chunk.send_modify(|a| {
                a.len += new.len() as u64;
                a.pieces.push(new);
            });
        }
    }
}

/// The transfers started for one proxy handle. They outlive a connection, because players
/// close one and open the next while they find their way in a file. Once the handle is
/// revoked and nobody reads, they stop: they would slow down the song that comes next.
#[derive(Default)]
pub(crate) struct Fills(Mutex<Running>);

#[derive(Default)]
struct Running {
    revoked: bool,
    readers: usize,
    tasks: Vec<AbortHandle>,
}

impl Fills {
    pub(crate) fn revoke(&self) {
        let mut r = lock(&self.0);
        r.revoked = true;
        r.stop_if_unused();
    }

    fn add(&self, task: AbortHandle) {
        let mut r = lock(&self.0);
        r.tasks.retain(|t| !t.is_finished());
        r.tasks.push(task);
    }
}

impl Running {
    fn stop_if_unused(&mut self) {
        if self.revoked && self.readers == 0 {
            self.tasks.drain(..).for_each(|t| t.abort());
        }
    }
}

/// Reads part of an asset from start to end, each piece as soon as it is there.
pub(crate) struct Reader {
    asset: Arc<Asset>,
    fills: Arc<Fills>,
    pos: u64,
    stop: u64,
    /// The version of the file the bytes so far came from.
    epoch: Option<u64>,
    filling: Option<(usize, JoinHandle<Result<(), CacheError>>)>,
    /// The chunk that was asked for again because the connection broke. Once each.
    retried: Option<usize>,
}

impl Reader {
    /// Bytes `pos..stop`.
    pub(crate) fn new(asset: Arc<Asset>, fills: Arc<Fills>, pos: u64, stop: u64) -> Self {
        lock(&fills.0).readers += 1;
        Self {
            asset,
            fills,
            pos,
            stop,
            epoch: None,
            filling: None,
            retried: None,
        }
    }

    /// The next piece, or `None` at the end. After an error there is nothing more.
    pub(crate) async fn next(&mut self) -> Option<Result<Bytes, CacheError>> {
        if self.pos >= self.stop {
            return None;
        }
        let piece = self.piece().await;
        match &piece {
            Ok(b) => self.pos += b.len() as u64,
            Err(_) => self.stop = self.pos,
        }
        Some(piece)
    }

    async fn piece(&mut self) -> Result<Bytes, CacheError> {
        loop {
            let chunk = self.asset.config().chunk_bytes;
            let i = (self.pos / chunk) as usize;
            let start = i as u64 * chunk;
            let len = (start + chunk).min(self.stop) - self.pos;
            if self.on_disk(i).await? {
                let bytes = self.asset.read(self.pos, len).await?;
                // It may have become another file meanwhile.
                self.on_disk(i).await?;
                return Ok(bytes);
            }
            let end = (start + chunk).min(self.asset.len().await);
            let mut arrived = self.asset.live().chunk(i).subscribe();
            if self.filling.as_ref().is_none_or(|(at, _)| *at != i) {
                let asset = self.asset.clone();
                let task = tokio::spawn(async move { asset.ensure_chunk(i).await });
                self.fills.add(task.abort_handle());
                self.filling = Some((i, task));
            }
            let Some((_, task)) = self.filling.as_mut() else {
                continue;
            };
            loop {
                // The end of a chunk waits until the whole of it was checked and stored.
                let piece = arrived.borrow_and_update().at(self.pos - start);
                if let Some(mut b) = piece.filter(|b| self.pos + (b.len() as u64) < end) {
                    b.truncate(len as usize);
                    return Ok(b);
                }
                tokio::select! {
                    done = &mut *task => {
                        self.filling = None;
                        match done.map_err(std::io::Error::other)? {
                            Err(CacheError::Fetch(FetchError::Network(e)))
                                if self.retried != Some(i) =>
                            {
                                tracing::debug!(chunk = i, error = %e, "asking for it again");
                                self.retried = Some(i);
                            }
                            done => done?,
                        }
                        break; // On disk, or asked for again.
                    }
                    Ok(()) = arrived.changed() => {}
                }
            }
        }
    }

    /// Whether chunk `i` is complete. Fails once the file isn't the one this began with, so
    /// two files are never joined.
    async fn on_disk(&mut self, i: usize) -> Result<bool, CacheError> {
        let (epoch, done) = self.asset.version(i).await;
        if *self.epoch.get_or_insert(epoch) != epoch {
            return Err(CacheError::IdentityChanged);
        }
        Ok(done)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let mut r = lock(&self.fills.0);
        r.readers -= 1;
        r.stop_if_unused();
    }
}
