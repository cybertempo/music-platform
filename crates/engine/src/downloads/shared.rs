//! Changes to files in a folder that others can write to.
//!
//! The rules:
//! * Nothing is ever overwritten. A new file is made with `create_new` and written through
//!   that same handle.
//! * A path proves nothing: between any check and any change another file can be there. To
//!   delete or replace a file it is first moved aside, to a new random name and without
//!   replacing. Then the moved file is checked. If it is the app's, it goes. If not, it
//!   is put back without replacing; where that can't be done it stays beside it.
//! * When unsure, the file stays.
//! * What is about to happen is written down first ([`Job`]). A job is forgotten only when
//!   it is settled: a folder that can't be read now is asked again later.

use std::fs::File;
use std::io::{Error as IoError, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use music_core::{Error, Result, Track, TrackId};
use same_file::Handle;
use serde::{Deserialize, Serialize};

use super::{Placed, Stamp, TEMP_PREFIX, extension, random_hex, temp_name};
use crate::{Engine, lock};

const JOBS_KEY: &str = "downloads.jobs";
/// Songs with the same name in one folder: "Name", "Name (2)", ...
const MAX_SAME_NAME: usize = 50;

/// A change to a file that others can reach, about to happen. For tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStep {
    /// A new file is made here.
    Create,
    /// It exists, still empty, and is filled now.
    Write,
    /// The file here is moved aside.
    MoveAside,
    /// The file moved aside is looked at.
    Check,
    /// The file moved aside, proven to be the app's, is deleted.
    Delete,
    /// The file moved aside goes back here.
    PutBack,
}

pub(super) type Watcher = std::sync::Arc<dyn Fn(FileStep, &Path) + Send + Sync>;

/// What is at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    Ours,
    NotOurs,
    /// The folder is there and the file isn't.
    Gone,
    /// It can't be read now. Not the same as gone or different.
    Unsure,
}

/// What shows that a file is the app's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) enum Proof {
    /// It has this audio.
    Audio([u8; 32]),
    /// It is the beginning of this file in private storage: a copy that was cut off.
    StartOf(PathBuf),
}

impl Proof {
    pub(super) fn look(&self, path: &Path) -> Look {
        // A link is never something the app made.
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => {}
            Ok(_) => return Look::NotOurs,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let folder = path.parent().is_some_and(Path::is_dir);
                return if folder { Look::Gone } else { Look::Unsure };
            }
            Err(_) => return Look::Unsure,
        }
        let same = match self {
            Self::Audio(audio) => music_songfile::fingerprint(path)
                .map(|f| f == *audio)
                .map_err(|_| ()),
            Self::StartOf(whole) => starts(whole, path).map_err(|_| ()),
        };
        match same {
            Ok(true) => Look::Ours,
            Ok(false) => Look::NotOurs,
            Err(()) => Look::Unsure,
        }
    }

    fn needs(&self, work: &Path) -> bool {
        matches!(self, Self::StartOf(w) if w == work)
    }
}

/// Whether `part` is the beginning of `whole`. An empty file shows nothing, so it isn't.
fn starts(whole: &Path, part: &Path) -> std::io::Result<bool> {
    let mut whole = match File::open(whole) {
        Ok(f) => f,
        // Private storage is always there: without the original nothing can be shown.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let mut part = File::open(part)?;
    let (mut a, mut b) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    let mut any = false;
    loop {
        let n = part.read(&mut a)?;
        if n == 0 {
            return Ok(any);
        }
        any = true;
        match whole.read_exact(&mut b[..n]) {
            Ok(()) if a[..n] == b[..n] => {}
            Ok(()) => return Ok(false),
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false),
            Err(e) => return Err(e),
        }
    }
}

/// Written down before anything happens, so an interruption never leaves a file nobody
/// knows, and never loses a song or someone else's file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Job {
    id: String,
    does: Does,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum Does {
    /// `work` (private) is copied to `to`.
    Publish {
        to: PathBuf,
        work: PathBuf,
        track: Box<Track>,
        audio: [u8; 32],
        /// The audio format, for a new save. `None`: a saved song gets a new file.
        save: Option<String>,
    },
    /// The song at `path` is moved to `aside` while its new version is published.
    Replace {
        id: TrackId,
        path: PathBuf,
        aside: PathBuf,
        audio: [u8; 32],
    },
    /// The file at `path` is moved to `aside` and deleted there.
    Delete {
        path: PathBuf,
        aside: PathBuf,
        proof: Proof,
    },
}

/// A file in the app's private storage. Deleted when dropped.
pub(super) struct Work {
    path: PathBuf,
    keep: bool,
}

impl Work {
    pub(super) fn new(dir: &Path, ext: &str) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(temp_name(ext)?);
        // Only what was made here is ever cleaned up here.
        File::create_new(&path)?;
        Ok(Self { path, keep: false })
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        // Like a killed app: `clean_up` takes it.
        if !self.keep && !std::thread::panicking() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// What became of a file that should go.
#[derive(Debug, PartialEq)]
pub(super) enum Taken {
    /// There is no such file any more.
    Gone,
    /// It isn't the app's, and stays.
    NotOurs,
    /// It is here, and couldn't be read or deleted now.
    Later(PathBuf),
}

/// Where a new file goes.
pub(super) struct Place<'a> {
    pub dir: &'a Path,
    pub name: &'a str,
}

/// The song a new file is for.
pub(super) struct Song<'a> {
    pub track: &'a Track,
    pub audio: [u8; 32],
    pub save: Option<String>,
}

impl Engine {
    /// Calls `f` just before every change to a file others can reach.
    #[doc(hidden)]
    pub fn watch_download_files(&self, f: impl Fn(FileStep, &Path) + Send + Sync + 'static) {
        *lock(&self.inner.downloads.watcher) = Some(std::sync::Arc::new(f));
    }

    /// Behaves like a system that can't promise not to replace a file when renaming.
    #[doc(hidden)]
    pub fn without_strict_renames(&self) {
        self.inner.downloads.no_strict.store(true, SeqCst);
    }

    fn rename_new(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if self.inner.downloads.no_strict.load(SeqCst) {
            return Err(ErrorKind::Unsupported.into());
        }
        music_songfile::rename_new(from, to)
    }

    fn step(&self, step: FileStep, path: &Path) {
        let watcher = lock(&self.inner.downloads.watcher).clone();
        if let Some(f) = watcher {
            f(step, path);
        }
    }

    // ---- the journal --------------------------------------------------------------

    /// Jobs not settled yet. A record that can't be understood touches no file.
    pub(super) fn jobs(&self) -> Vec<Job> {
        let jobs = self.inner.library.setting(JOBS_KEY);
        jobs.ok().flatten().unwrap_or_default()
    }

    fn write_jobs(&self, jobs: &[Job]) -> Result<()> {
        self.inner.library.set_setting(JOBS_KEY, &jobs)
    }

    fn open_job(&self, does: Does) -> Result<String> {
        let id = random_hex()?;
        let mut jobs = self.jobs();
        jobs.push(Job {
            id: id.clone(),
            does,
        });
        self.write_jobs(&jobs)?;
        Ok(id)
    }

    pub(super) fn close_job(&self, id: &str) -> Result<()> {
        let mut jobs = self.jobs();
        jobs.retain(|j| j.id != id);
        self.write_jobs(&jobs)
    }

    /// Whether an open job or a file to delete still needs `work` to recognise a copy.
    pub(super) fn needs_work(&self, work: &Path) -> bool {
        let leftover = |l: &super::Leftover| l.proof.as_ref().is_some_and(|p| p.needs(work));
        self.jobs().iter().any(|j| match &j.does {
            Does::Publish { work: w, .. } => w == work,
            Does::Delete { proof, .. } => proof.needs(work),
            Does::Replace { .. } => false,
        }) || self.leftovers().iter().any(leftover)
    }

    /// For a job that failed: keeps `work` if it is still needed.
    pub(super) fn drop_work(&self, mut work: Work) {
        work.keep = self.needs_work(work.path());
    }

    // ---- new files ----------------------------------------------------------------

    /// Copies `work` into a folder as `name.ext`, or `name (2).ext` when that is taken.
    /// The job stays open until the caller has written the new place down. The outer error
    /// is the library's, the inner one the folder's.
    ///
    /// If the app is killed meanwhile, a file that is only partly written has the song's
    /// name until the next start.
    pub(super) fn place(
        &self,
        work: &Path,
        at: &Place<'_>,
        song: &Song<'_>,
    ) -> Result<std::io::Result<(Placed, String)>> {
        if let Err(e) = std::fs::create_dir_all(at.dir) {
            return Ok(Err(e));
        }
        let ext = extension(work);
        let names = (1..=MAX_SAME_NAME).map(|n| match n {
            1 => at.dir.join(format!("{}.{ext}", at.name)),
            n => at.dir.join(format!("{} ({n}).{ext}", at.name)),
        });
        let mut last = IoError::from(ErrorKind::AlreadyExists);
        for to in names {
            if std::fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            let job = self.open_job(Does::Publish {
                to: to.clone(),
                work: work.to_owned(),
                track: Box::new(song.track.clone()),
                audio: song.audio,
                save: song.save.clone(),
            })?;
            match self.write_new(work, &to) {
                Ok(stamp) => {
                    let audio = song.audio;
                    let path = to;
                    return Ok(Ok((Placed { path, audio, stamp }, job)));
                }
                Err(e) => {
                    self.close_job(&job)?;
                    if e.kind() == ErrorKind::StorageFull {
                        return Ok(Err(e));
                    }
                    // Someone was faster. Or, after a reinstall, Android hides files the
                    // old install made but still refuses their names. Try the next one.
                    last = e;
                }
            }
        }
        Ok(Err(last))
    }

    /// Makes `to` with what is in `work`. Fails if anything is at `to`.
    fn write_new(&self, work: &Path, to: &Path) -> std::io::Result<Stamp> {
        self.step(FileStep::Create, to);
        // If this fails, whatever is at `to` isn't ours: nothing to clean up.
        let mut out = File::create_new(to)?;
        let made = Handle::from_file(out.try_clone()?)?;
        self.step(FileStep::Write, to);
        let done = File::open(work).and_then(|mut from| {
            let copied = std::io::copy(&mut from, &mut out)?;
            if copied != from.metadata()?.len() {
                return Err(IoError::other("the copy came out short"));
            }
            out.sync_all()
        });
        drop(out);
        if let Err(e) = done {
            let proof = Proof::StartOf(work.to_owned());
            if let Err(e) = self.take_away_or_later(to, &proof, Some(&made)) {
                tracing::warn!(error = %e, "an unfinished file stays for now");
            }
            return Err(e);
        }
        if !Handle::from_path(to).is_ok_and(|h| h == made) {
            // Someone put another file here meanwhile, and ours is gone.
            return Err(ErrorKind::AlreadyExists.into());
        }
        Ok(Stamp::of(&std::fs::metadata(to)?))
    }

    // ---- files that go ------------------------------------------------------------

    /// Deletes the file at `path` if it is the app's. `made` is a file this process made
    /// and still holds open, which proves it whatever is in it.
    pub(super) fn take_away(
        &self,
        path: &Path,
        proof: &Proof,
        made: Option<&Handle>,
    ) -> Result<Taken> {
        let look = |p: &Path| {
            let same = |h: &Handle| Handle::from_path(p).is_ok_and(|x| x == *h);
            if made.is_some_and(same) {
                Look::Ours
            } else {
                proof.look(p)
            }
        };
        // Leaves other files alone from the start; the check that counts comes later.
        match look(path) {
            Look::Ours => {}
            Look::NotOurs => return Ok(Taken::NotOurs),
            Look::Gone => return Ok(Taken::Gone),
            Look::Unsure => return Ok(Taken::Later(path.to_owned())),
        }
        let aside = aside_name(path)?;
        let job = self.open_job(Does::Delete {
            path: path.to_owned(),
            aside: aside.clone(),
            proof: proof.clone(),
        })?;
        let taken = match self.move_aside(path, &aside) {
            Err(e) if e.kind() == ErrorKind::NotFound => Taken::Gone,
            Err(_) => Taken::Later(path.to_owned()),
            Ok(()) => self.finish_aside(path, &aside, look),
        };
        self.close_job(&job)?;
        Ok(taken)
    }

    /// `aside` was moved away from `path` to be deleted.
    fn finish_aside(&self, path: &Path, aside: &Path, look: impl Fn(&Path) -> Look) -> Taken {
        self.step(FileStep::Check, aside);
        match self.delete_if(aside, &look) {
            (Look::Ours, true) | (Look::Gone, _) => Taken::Gone,
            (Look::Ours, false) => Taken::Later(aside.to_owned()),
            (Look::NotOurs, _) => {
                self.put_back(aside, path);
                Taken::NotOurs
            }
            (Look::Unsure, _) => Taken::Later(if self.put_back(aside, path) {
                path.to_owned()
            } else {
                aside.to_owned()
            }),
        }
    }

    /// Deletes a file that was moved aside, if it is the app's. Returns what it is and
    /// whether it was deleted.
    fn delete_if(&self, aside: &Path, look: &impl Fn(&Path) -> Look) -> (Look, bool) {
        let checked = Handle::from_path(aside);
        let is = look(aside);
        if is != Look::Ours {
            return (is, false);
        }
        self.step(FileStep::Delete, aside);
        // Nobody else knows this name, but make sure it is still the very file that was
        // checked.
        match (checked, Handle::from_path(aside)) {
            (Ok(a), Ok(b)) if a == b => {}
            (Err(_), _) => return (Look::Unsure, false),
            // The checked file is gone; what is here now is left alone.
            _ => return (Look::Gone, false),
        }
        (is, std::fs::remove_file(aside).is_ok())
    }

    /// Like [`Self::take_away`]; what can't go now is tried again with the leftovers.
    pub(super) fn take_away_or_later(
        &self,
        path: &Path,
        proof: &Proof,
        made: Option<&Handle>,
    ) -> Result<Taken> {
        let taken = self.take_away(path, proof, made)?;
        if let Taken::Later(at) = &taken {
            self.add_leftover(at, Some(proof.clone()))?;
        }
        Ok(taken)
    }

    /// The new name is random and new, so where the system can't promise not to replace,
    /// a plain rename does the same.
    fn move_aside(&self, path: &Path, aside: &Path) -> std::io::Result<()> {
        self.step(FileStep::MoveAside, path);
        // Windows refuses while something (a player, a virus scanner) has the file open.
        let mut tries = if cfg!(windows) { 20 } else { 1 };
        loop {
            tries -= 1;
            let plain = || {
                if std::fs::symlink_metadata(aside).is_ok() {
                    return Err(ErrorKind::AlreadyExists.into());
                }
                std::fs::rename(path, aside)
            };
            let done = if cfg!(windows) {
                plain()
            } else {
                match self.rename_new(path, aside) {
                    Err(e) if e.kind() == ErrorKind::Unsupported => plain(),
                    done => done,
                }
            };
            match done {
                Err(e) if tries > 0 && e.kind() != ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                done => return done,
            }
        }
    }

    /// Puts a file back where it was. If something is there by now, or the system can't
    /// promise not to replace, it stays where it is: beside its old place, with its old
    /// name in the new one.
    fn put_back(&self, aside: &Path, path: &Path) -> bool {
        self.step(FileStep::PutBack, path);
        match self.rename_new(aside, path) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "a file that was moved aside stays there");
                false
            }
        }
    }

    // ---- new versions -------------------------------------------------------------

    /// Puts `work`, a new version of the saved song at `path`, in its place, and writes
    /// that down. The song keeps its old file until the new one is complete. If someone
    /// takes the name meanwhile, the song gets the next free one.
    pub(super) fn replace_song(
        &self,
        work: &Path,
        path: &Path,
        track: &Track,
        audio: [u8; 32],
    ) -> Result<()> {
        let proof = Proof::Audio(audio);
        let not_ours = || Error::internal("the file isn't the saved song any more");
        if proof.look(path) != Look::Ours {
            return Err(not_ours());
        }
        let aside = aside_name(path)?;
        let job = self.open_job(Does::Replace {
            id: track.id.clone(),
            path: path.to_owned(),
            aside: aside.clone(),
            audio,
        })?;
        // Whoever opens the song meanwhile gets the old file.
        let _away = Away::new(self, path, &aside);
        if let Err(e) = self.move_aside(path, &aside) {
            self.close_job(&job)?;
            return Err(e.into());
        }
        self.step(FileStep::Check, &aside);
        if proof.look(&aside) != Look::Ours {
            self.put_back(&aside, path);
            self.close_job(&job)?;
            return Err(not_ours());
        }
        let song = Song {
            track,
            audio,
            save: None,
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let at = Place {
            dir: path.parent().unwrap_or(path),
            name: &name,
        };
        let done = match self.place(work, &at, &song)? {
            Ok((new, publish)) => {
                self.record_place(&track.id, &new)?;
                self.close_job(&publish)?;
                if !matches!(self.delete_if(&aside, &|p| proof.look(p)), (_, true)) {
                    self.add_leftover(&aside, Some(proof))?;
                }
                Ok(())
            }
            Err(e) => {
                self.restore(&track.id, path, &aside, track, audio)?;
                Err(e.into())
            }
        };
        self.close_job(&job)?;
        done
    }

    /// A saved song's file was moved aside and its new version didn't come: puts it back,
    /// or at least writes down where it is.
    fn restore(
        &self,
        id: &TrackId,
        path: &Path,
        aside: &Path,
        track: &Track,
        audio: [u8; 32],
    ) -> Result<()> {
        if self.put_back(aside, path) {
            return self.record_place(id, &Placed::at(path, audio)?);
        }
        // It is the app's own, so a copy is as good.
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let at = Place {
            dir: path.parent().unwrap_or(path),
            name: &name,
        };
        let song = Song {
            track,
            audio,
            save: None,
        };
        match self.place(aside, &at, &song)? {
            Ok((new, job)) => {
                self.record_place(id, &new)?;
                self.close_job(&job)?;
                let proof = Proof::Audio(audio);
                if !matches!(self.delete_if(aside, &|p| proof.look(p)), (_, true)) {
                    self.add_leftover(aside, Some(proof))?;
                }
                Ok(())
            }
            // No room for a copy: the song lives on under its other name.
            Err(_) => self.record_place(id, &Placed::at(aside, audio)?),
        }
    }

    // ---- after an interruption ----------------------------------------------------

    /// Finishes or undoes what was interrupted. Jobs that can't be judged now, because
    /// their folder can't be read, stay open and don't stop anything else. Returns the
    /// songs whose save was finished.
    pub(super) fn settle_now(&self) -> Result<Vec<TrackId>> {
        let mut jobs = self.jobs();
        // First where the songs are, then what may go.
        jobs.sort_by_key(|j| !matches!(j.does, Does::Publish { .. }));
        let mut saved = Vec::new();
        for job in jobs {
            if self.settle_job(job.does, &mut saved)? {
                self.close_job(&job.id)?;
            }
        }
        Ok(saved)
    }

    /// Returns whether the job is settled.
    fn settle_job(&self, does: Does, saved: &mut Vec<TrackId>) -> Result<bool> {
        match does {
            Does::Publish {
                to,
                work,
                track,
                audio,
                save,
            } => {
                let proof = Proof::Audio(audio);
                match proof.look(&to) {
                    Look::Unsure => return Ok(false),
                    Look::Gone => return Ok(true),
                    Look::NotOurs => {
                        // Someone else's, or cut off while it was written.
                        self.take_away_or_later(&to, &Proof::StartOf(work), None)?;
                        return Ok(true);
                    }
                    Look::Ours => {}
                }
                let known = self.saved_file(&track.id);
                if known.is_some_and(|k| k != to) {
                    // The song is still where it was: the copy isn't needed.
                    self.take_away_or_later(&to, &proof, None)?;
                    return Ok(true);
                }
                let new = Placed::at(&to, audio)?;
                if let Some(format) = save {
                    self.finish_save(&track, &new, format)?;
                    saved.push(track.id);
                } else if let Some(before) = self.inner.library.download(&track.id)? {
                    let old = before.path.map(PathBuf::from).filter(|p| *p != to);
                    if let Some(old) = old {
                        self.add_leftover(&old, Some(proof))?;
                    }
                    self.record_place(&track.id, &new)?;
                } else {
                    // Removed in the meantime.
                    self.take_away_or_later(&to, &proof, None)?;
                }
                Ok(true)
            }
            Does::Replace {
                id,
                path,
                aside,
                audio,
            } => {
                let proof = Proof::Audio(audio);
                match proof.look(&aside) {
                    Look::Unsure => return Ok(false),
                    Look::Gone => {}
                    Look::NotOurs => {
                        self.put_back(&aside, &path);
                    }
                    Look::Ours => {
                        let record = self.inner.library.download(&id)?;
                        if record.is_none() || self.saved_file(&id).is_some() {
                            self.take_away_or_later(&aside, &proof, None)?;
                        } else if let Some(track) = self.inner.library.track(&id)? {
                            self.restore(&id, &path, &aside, &track, audio)?;
                        } else {
                            self.record_place(&id, &Placed::at(&aside, audio)?)?;
                        }
                    }
                }
                Ok(true)
            }
            Does::Delete { path, aside, proof } => {
                match proof.look(&aside) {
                    Look::Unsure => return Ok(false),
                    Look::Gone => {
                        // It wasn't moved yet, or it is done.
                        let needed = self.inner.library.download_paths()?;
                        if !needed.iter().any(|p| Path::new(p) == path) {
                            self.take_away_or_later(&path, &proof, None)?;
                        }
                    }
                    _ => {
                        let taken = self.finish_aside(&path, &aside, |p| proof.look(p));
                        if let Taken::Later(at) = taken {
                            self.add_leftover(&at, Some(proof))?;
                        }
                    }
                }
                Ok(true)
            }
        }
    }

    /// `id` isn't wanted any more: a save of it that is still open must not bring it back.
    pub(super) fn give_up_saves(&self, id: &TrackId) -> Result<()> {
        for job in self.jobs() {
            if let Does::Publish {
                to, track, audio, ..
            } = job.does
                && track.id == *id
            {
                self.add_leftover(&to, Some(Proof::Audio(audio)))?;
                self.close_job(&job.id)?;
            }
        }
        Ok(())
    }

    /// Whether songs can be saved in `folder`: does there what saving and deleting a song
    /// does.
    pub(super) fn try_folder(&self, folder: &Path) -> Result<()> {
        std::fs::create_dir_all(folder)?;
        let work = Work::new(&self.work_dir(), "opus")?;
        std::fs::write(work.path(), random_hex()?)?;
        let audio =
            music_songfile::fingerprint(work.path()).map_err(|e| Error::internal(e.to_string()))?;
        let proof = Proof::Audio(audio);
        let probe = folder.join(temp_name("opus")?);
        let job = self.open_job(Does::Delete {
            path: probe.clone(),
            aside: aside_name(&probe)?,
            proof: proof.clone(),
        })?;
        let done = self.write_new(work.path(), &probe);
        let done = match done {
            Err(e) => Err(e.into()),
            Ok(_) => match self.take_away_or_later(&probe, &proof, None)? {
                Taken::Later(_) => Err(Error::internal("the folder doesn't let files go")),
                _ => Ok(()),
            },
        };
        self.close_job(&job)?;
        self.drop_work(work);
        done
    }
}

/// While a song's new version is written, its old file has another name.
struct Away<'a>(&'a Engine, PathBuf);

impl<'a> Away<'a> {
    fn new(e: &'a Engine, path: &Path, aside: &Path) -> Self {
        lock(&e.inner.downloads.away).insert(path.to_owned(), aside.to_owned());
        Self(e, path.to_owned())
    }
}

impl Drop for Away<'_> {
    fn drop(&mut self) {
        lock(&self.0.inner.downloads.away).remove(&self.1);
    }
}

/// A new name beside `path` that nobody else has, and that still says what it is.
fn aside_name(path: &Path) -> std::io::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let start: String = stem.chars().take(40).collect();
    let start = start.trim_end();
    let random = random_hex()?;
    // Android checks the extension, so this name needs an audio one too.
    let name = format!("{start} {TEMP_PREFIX}{random}.{}", extension(path));
    Ok(path.with_file_name(name))
}

/// Writes a file in the app's private folder in one step.
pub(super) fn write_private(to: &Path, data: &[u8]) -> std::io::Result<()> {
    let part = Work::new(to.parent().unwrap_or(to), "part")?;
    File::create(part.path()).and_then(|mut f| f.write_all(data))?;
    rename_private(part.path(), to)
}

/// Renames within the app's private folder, where only the app's own files are.
pub(super) fn rename_private(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = if cfg!(windows) { 20 } else { 1 };
    loop {
        tries -= 1;
        match std::fs::rename(from, to) {
            Err(e) if tries > 0 && e.kind() != ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}
