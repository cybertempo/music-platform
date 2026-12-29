//! Changes to files in a folder that others can write to.
//!
//! The rules:
//! * Songs come here complete, and are put here once. Where the system can rename without
//!   replacing, a song is written under a random name first and then gets its own, so a
//!   song's name never has half a file. Elsewhere (older Android versions) it is made with
//!   `create_new` under its own name and written through that same handle.
//! * Nothing is ever overwritten.
//! * What is in a file shows what it is, never who made it. So a song is deleted or replaced
//!   only because of something the listener did, only where it was recorded, and only if all
//!   of its audio is the song's.
//! * A path proves nothing: between any check and any change another file can be there. To
//!   delete or replace a file it is first moved aside, to a new random name and without
//!   replacing. Then the moved file is checked. If it is the song, it goes. If not, it is
//!   put back without replacing; where that can't be done it stays beside it.
//! * An unfinished copy under a random name goes after an interruption only if it holds
//!   nothing but the beginning of the private file it was made from.
//! * When unsure, the file stays. If the app is killed while it writes a song under its own
//!   name, the unfinished file stays too, and the song is put under the next free name.
//! * What is about to happen is written down first ([`Job`]), so after an interruption the
//!   app knows its random names and finishes what was asked. A job is forgotten only when it
//!   is settled: a folder that can't be read now is asked again later.

use std::fs::File;
use std::io::{BufRead, BufReader, Error as IoError, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use music_core::{Error, Result, Track, TrackId};
use music_library::{ExtraKind, ExtraState};
use same_file::Handle;
use serde::{Deserialize, Serialize};

use super::{Placed, Stamp, TEMP_PREFIX, extension, random_hex, temp_name};
use crate::{Engine, lock};

const JOBS_KEY: &str = "downloads.jobs";
/// Songs with the same name in one folder: "Name", "Name (2)", ...
const MAX_SAME_NAME: usize = 50;

/// What a song sounds like: see [`music_songfile::fingerprint`].
pub(super) type Audio = [u8; 32];

/// A change to a file that others can reach, about to happen. For tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStep {
    /// A new file is made here.
    Create,
    /// It exists, still empty, and is filled now.
    Write,
    /// A finished file gets its name: this one.
    Name,
    /// The file here is moved aside.
    MoveAside,
    /// The file moved aside is looked at.
    Check,
    /// The file here, under a random name the app gave it, is deleted.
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

/// Looks whether all of the audio in the file at `path` is `audio`.
pub(super) fn look(path: &Path, audio: Audio) -> Look {
    // A link is never something the app made.
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Look::NotOurs,
        Err(e) => return gone(path, &e),
    }
    match music_songfile::fingerprint(path) {
        Ok(f) if f == audio => Look::Ours,
        Ok(_) => Look::NotOurs,
        Err(_) => Look::Unsure,
    }
}

/// What `e`, about the file at `path`, says about it.
fn gone(path: &Path, e: &IoError) -> Look {
    let folder = || path.parent().is_some_and(Path::is_dir);
    if e.kind() == ErrorKind::NotFound && folder() {
        Look::Gone
    } else {
        Look::Unsure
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
    /// `work` (private) is copied to `to`, by way of `temp` if there is one.
    Publish {
        /// A random name only the app knows. That alone doesn't show whose file has it.
        temp: Option<PathBuf>,
        to: PathBuf,
        work: PathBuf,
        track: Box<Track>,
        audio: Audio,
        #[serde(flatten)]
        why: Purpose,
    },
    /// The song at `path` is moved to `aside` while its new version is published.
    Replace {
        id: TrackId,
        path: PathBuf,
        aside: PathBuf,
        audio: Audio,
    },
    /// The file at `path` is moved to `aside` and deleted there.
    Delete {
        path: PathBuf,
        aside: PathBuf,
        audio: Audio,
    },
    /// `work` is copied to this random name, and that is deleted.
    Try {
        temp: PathBuf,
        #[serde(default)]
        work: Option<PathBuf>,
    },
}

/// Why a file is put somewhere.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Purpose {
    /// The audio format, for a new save. `None`: a saved song gets a new file.
    #[serde(default)]
    pub save: Option<String>,
    /// The song's old file goes, once it has this one.
    #[serde(default)]
    pub moves: bool,
    /// What to note about its extras.
    #[serde(default)]
    pub extras: Vec<(ExtraKind, ExtraState)>,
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
    pub audio: Audio,
    pub why: Purpose,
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

    /// Behaves as if there is no room for new files, or is again.
    #[doc(hidden)]
    pub fn with_full_storage(&self, full: bool) {
        self.inner.downloads.no_room.store(full, SeqCst);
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
        self.note_job(&id, does)?;
        Ok(id)
    }

    /// Writes down what job `id` does now.
    fn note_job(&self, id: &str, does: Does) -> Result<()> {
        let mut jobs = self.jobs();
        jobs.retain(|j| j.id != id);
        jobs.push(Job {
            id: id.to_owned(),
            does,
        });
        self.write_jobs(&jobs)
    }

    pub(super) fn close_job(&self, id: &str) -> Result<()> {
        let mut jobs = self.jobs();
        jobs.retain(|j| j.id != id);
        self.write_jobs(&jobs)
    }

    /// Whether an open job may still need `work`.
    pub(super) fn needs_work(&self, work: &Path) -> bool {
        let jobs = self.jobs();
        let needs = |j: &Job| match &j.does {
            Does::Publish { work: w, .. } | Does::Try { work: Some(w), .. } => w == work,
            _ => false,
        };
        jobs.iter().any(needs)
    }

    /// Whether the song's file may still be under the name it was moved aside to.
    pub(super) fn is_being_replaced(&self, id: &TrackId) -> bool {
        let jobs = self.jobs();
        let is = |j: &Job| matches!(&j.does, Does::Replace { id: i, .. } if i == id);
        jobs.iter().any(is)
    }

    /// For a job that failed: keeps `work` if it is still needed.
    pub(super) fn drop_work(&self, mut work: Work) {
        work.keep = self.needs_work(work.path());
    }

    // ---- new files ----------------------------------------------------------------

    /// Copies `work`, a finished song, into a folder as `name.ext`, or `name (2).ext` when
    /// that is taken. The job, `job` or a new one, stays open until the caller has written
    /// the new place down. The outer error is the library's, the inner one the folder's.
    pub(super) fn place(
        &self,
        work: &Path,
        at: &Place<'_>,
        song: &Song<'_>,
        job: Option<&str>,
    ) -> Result<std::io::Result<(Placed, String)>> {
        if let Err(e) = std::fs::create_dir_all(at.dir) {
            return Ok(Err(e));
        }
        let resumed = job.is_some();
        let job = job.map_or_else(random_hex, |id| Ok(id.to_owned()))?;
        let direct = &self.inner.downloads.direct;
        let mut done = Err(ErrorKind::Unsupported.into());
        for _ in 0..3 {
            if direct.load(SeqCst) {
                break;
            }
            done = self.place_by_name(work, at, song, &job)?;
            // Someone took the file from its random name: again with another one.
            if !matches!(&done, Err(e) if e.kind() == ErrorKind::AlreadyExists) {
                break;
            }
        }
        if matches!(&done, Err(e) if e.kind() == ErrorKind::Unsupported) {
            direct.store(true, SeqCst);
            done = self.place_directly(work, at, song, &job)?;
        }
        if let Err(e) = &done {
            // An interrupted save is finished once there is room.
            if !(resumed && e.kind() == ErrorKind::StorageFull) {
                self.close_job(&job)?;
            }
        }
        Ok(done.map(|placed| (placed, job)))
    }

    /// Writes the song under a random name, then gives it its own.
    fn place_by_name(
        &self,
        work: &Path,
        at: &Place<'_>,
        song: &Song<'_>,
        job: &str,
    ) -> Result<std::io::Result<Placed>> {
        let mut last = IoError::from(ErrorKind::AlreadyExists);
        let mut made: Option<(PathBuf, Handle)> = None;
        for to in names(work, at) {
            if std::fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            let temp = match &made {
                Some((temp, _)) => temp.clone(),
                None => at.dir.join(temp_name(&extension(work))?),
            };
            self.note_job(job, song.publish(Some(&temp), &to, work))?;
            if made.is_none() {
                match self.write_new(work, &temp) {
                    Ok(handle) => made = Some((temp.clone(), handle)),
                    Err((e, handle)) => {
                        if let Some(handle) = handle {
                            self.drop_temp(&temp, &handle);
                        }
                        return Ok(Err(e));
                    }
                }
            }
            self.step(FileStep::Name, &to);
            if !made.as_ref().is_some_and(|(temp, h)| song.is_at(temp, h)) {
                return Ok(Err(ErrorKind::AlreadyExists.into()));
            }
            match patiently(|| self.rename_new(&temp, &to)) {
                Ok(()) => {
                    let Some((_, handle)) = made else { continue };
                    return Ok(song.placed(to, &handle));
                }
                Err(e)
                    if e.kind() == ErrorKind::Unsupported
                        || (cfg!(windows) && e.kind() != ErrorKind::AlreadyExists) =>
                {
                    last = e;
                    break;
                }
                // Someone was faster. Or, after a reinstall, Android hides files the old
                // install made but still refuses their names. Try the next one.
                Err(e) => last = e,
            }
        }
        if let Some((temp, handle)) = made {
            self.drop_temp(&temp, &handle);
        }
        Ok(Err(last))
    }

    /// Makes the song under its own name. If the app is killed meanwhile, the unfinished
    /// file stays: nothing would show who made it.
    fn place_directly(
        &self,
        work: &Path,
        at: &Place<'_>,
        song: &Song<'_>,
        job: &str,
    ) -> Result<std::io::Result<Placed>> {
        let mut last = IoError::from(ErrorKind::AlreadyExists);
        for to in names(work, at) {
            if std::fs::symlink_metadata(&to).is_ok() {
                continue;
            }
            self.note_job(job, song.publish(None, &to, work))?;
            let e = match self.write_new(work, &to) {
                Ok(made) => match song.placed(to, &made) {
                    Ok(placed) => return Ok(Ok(placed)),
                    Err(e) => e,
                },
                Err((e, made)) => {
                    if let Some(made) = made {
                        self.take_away_or_later(&to, song.audio, Some(&made))?;
                    }
                    e
                }
            };
            if e.kind() == ErrorKind::StorageFull {
                return Ok(Err(e));
            }
            last = e;
        }
        Ok(Err(last))
    }

    /// Makes `to` with what is in `work`, and returns a handle to it. Fails if anything is
    /// at `to`; an error comes with the handle if the file was made.
    fn write_new(
        &self,
        work: &Path,
        to: &Path,
    ) -> std::result::Result<Handle, (IoError, Option<Handle>)> {
        self.step(FileStep::Create, to);
        let mut out = File::create_new(to).map_err(|e| (e, None))?;
        let made = out.try_clone().and_then(Handle::from_file);
        let made = made.map_err(|e| (e, None))?;
        self.step(FileStep::Write, to);
        let done = File::open(work).and_then(|mut from| {
            if self.inner.downloads.no_room.load(SeqCst) {
                return Err(ErrorKind::StorageFull.into());
            }
            let copied = std::io::copy(&mut from, &mut out)?;
            if copied != from.metadata()?.len() {
                return Err(IoError::other("the copy came out short"));
            }
            out.sync_all()
        });
        match done {
            Ok(()) => Ok(made),
            Err(e) => Err((e, Some(made))),
        }
    }

    /// Deletes the file made just now under a random name, if that is still what is there.
    fn drop_temp(&self, temp: &Path, made: &Handle) {
        self.step(FileStep::Delete, temp);
        if is_still(temp, made)
            && let Err(e) = patiently(|| std::fs::remove_file(temp))
        {
            tracing::warn!(error = %e, "an unfinished file stays");
        }
    }

    /// After an interruption: deletes the copy of `work` under a random name, finished or
    /// not. Anyone can have put another file there since, or changed it, so it goes only if
    /// it holds nothing but the beginning of `work`. Then nothing is lost, whoever made it.
    /// Returns whether this is settled.
    fn clear_temp(&self, temp: &Path, work: Option<&Path>) -> bool {
        match std::fs::symlink_metadata(temp) {
            Ok(m) if m.is_file() => {}
            // Not a file the app made.
            Ok(_) => return true,
            Err(e) => return gone(temp, &e) == Look::Gone,
        }
        let checked = Handle::from_path(temp);
        let ours = match work.map(File::open) {
            Some(Ok(work)) => File::open(temp).and_then(|t| is_start_of(t, work)),
            Some(Err(e)) if e.kind() != ErrorKind::NotFound => Err(e),
            // Nothing is left to compare it with.
            _ => Ok(false),
        };
        match ours {
            Ok(true) => {}
            Ok(false) => {
                tracing::info!("left a file that may not be the app's");
                return true;
            }
            Err(_) => return false,
        }
        self.step(FileStep::Delete, temp);
        match (checked, Handle::from_path(temp)) {
            (Ok(a), Ok(b)) if a == b => {}
            // Another file by now, or none: looked at again later.
            _ => return false,
        }
        patiently(|| std::fs::remove_file(temp)).is_ok()
    }

    // ---- files that go ------------------------------------------------------------

    /// Deletes the file at `path` if all of its audio is `audio`. `made` is a file this
    /// process made and still holds open, which proves it whatever is in it.
    ///
    /// Only for what the listener asked to go, and for `made`.
    pub(super) fn take_away(
        &self,
        path: &Path,
        audio: Audio,
        made: Option<&Handle>,
    ) -> Result<Taken> {
        let is = |p: &Path| {
            if made.is_some_and(|h| is_still(p, h)) {
                Look::Ours
            } else {
                look(p, audio)
            }
        };
        // Leaves other files alone from the start; the check that counts comes later.
        match is(path) {
            Look::Ours => {}
            Look::NotOurs => return Ok(Taken::NotOurs),
            Look::Gone => return Ok(Taken::Gone),
            Look::Unsure => return Ok(Taken::Later(path.to_owned())),
        }
        let aside = aside_name(path)?;
        let job = self.open_job(Does::Delete {
            path: path.to_owned(),
            aside: aside.clone(),
            audio,
        })?;
        let taken = match self.move_aside(path, &aside) {
            Err(e) if e.kind() == ErrorKind::NotFound => Taken::Gone,
            Err(_) => Taken::Later(path.to_owned()),
            Ok(()) => self.finish_aside(path, &aside, is),
        };
        self.close_job(&job)?;
        Ok(taken)
    }

    /// `aside` was moved away from `path` to be deleted.
    fn finish_aside(&self, path: &Path, aside: &Path, is: impl Fn(&Path) -> Look) -> Taken {
        self.step(FileStep::Check, aside);
        match self.delete_if(aside, &is) {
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
    fn delete_if(&self, aside: &Path, is: &impl Fn(&Path) -> Look) -> (Look, bool) {
        let checked = Handle::from_path(aside);
        let is = is(aside);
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
        audio: Audio,
        made: Option<&Handle>,
    ) -> Result<Taken> {
        let taken = self.take_away(path, audio, made)?;
        if let Taken::Later(at) = &taken {
            self.add_leftover(at, Some(audio))?;
        }
        Ok(taken)
    }

    /// The new name is random and new, so where the system can't promise not to replace,
    /// a plain rename does the same.
    fn move_aside(&self, path: &Path, aside: &Path) -> std::io::Result<()> {
        self.step(FileStep::MoveAside, path);
        patiently(|| {
            let done = match cfg!(windows) {
                true => Err(ErrorKind::Unsupported.into()),
                false => self.rename_new(path, aside),
            };
            match done {
                Err(e) if e.kind() == ErrorKind::Unsupported => {
                    if std::fs::symlink_metadata(aside).is_ok() {
                        return Err(ErrorKind::AlreadyExists.into());
                    }
                    std::fs::rename(path, aside)
                }
                done => done,
            }
        })
    }

    /// Puts a file back where it was. If something is there by now, or the system can't
    /// promise not to replace, it stays where it is: beside its old place, with its old
    /// name in the new one.
    fn put_back(&self, aside: &Path, path: &Path) -> bool {
        self.step(FileStep::PutBack, path);
        match patiently(|| self.rename_new(aside, path)) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "a file that was moved aside stays there");
                false
            }
        }
    }

    // ---- new versions -------------------------------------------------------------

    /// Puts `work`, a new version the listener asked for of the saved song at `path`, in its
    /// place, and writes that down. The song keeps its old file until the new one is
    /// complete. If someone takes the name meanwhile, the song gets the next free one.
    pub(super) fn replace_song(
        &self,
        work: &Path,
        path: &Path,
        track: &Track,
        audio: [u8; 32],
    ) -> Result<()> {
        let not_ours = || Error::internal("the file isn't the saved song any more");
        if look(path, audio) != Look::Ours {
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
        if look(&aside, audio) != Look::Ours {
            self.put_back(&aside, path);
            self.close_job(&job)?;
            return Err(not_ours());
        }
        let song = Song {
            track,
            audio,
            why: Purpose::default(),
        };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let at = Place {
            dir: path.parent().unwrap_or(path),
            name: &name,
        };
        let done = match self.place(work, &at, &song, None)? {
            Ok((new, publish)) => {
                self.record_place(&track.id, &new)?;
                self.close_job(&publish)?;
                self.drop_old(&aside, audio)?;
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

    /// Deletes a song's old file, moved aside before, now that it has another.
    fn drop_old(&self, aside: &Path, audio: Audio) -> Result<()> {
        if self.delete_if(aside, &|p| look(p, audio)).1 {
            return Ok(());
        }
        self.add_leftover(aside, Some(audio))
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
            why: Purpose::default(),
        };
        match self.place(aside, &at, &song, None)? {
            Ok((new, job)) => {
                self.record_place(id, &new)?;
                self.close_job(&job)?;
                self.drop_old(aside, audio)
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
            match self.settle_job(&job.id, job.does, &mut saved) {
                Ok(true) => self.close_job(&job.id)?,
                Ok(false) => {}
                // No room, say. The others don't have to wait for it.
                Err(e) => tracing::warn!(error = %e, "something interrupted is settled later"),
            }
        }
        Ok(saved)
    }

    /// Returns whether the job is settled.
    fn settle_job(&self, job: &str, does: Does, saved: &mut Vec<TrackId>) -> Result<bool> {
        match does {
            Does::Publish {
                temp,
                to,
                work,
                track,
                audio,
                why,
            } => {
                if !temp.is_none_or(|t| self.clear_temp(&t, Some(&work))) {
                    return Ok(false);
                }
                let is = look(&to, audio);
                if is == Look::Unsure {
                    return Ok(false);
                }
                let song = Song {
                    track: &track,
                    audio,
                    why,
                };
                let known = self.saved_file(&track.id);
                if is == Look::Ours {
                    if song.why.save.is_some()
                        && let Some(known) = known.filter(|k| *k != to)
                    {
                        // Saved again meanwhile. Nobody asked for either file to go.
                        if !self.is_private(&known) {
                            return Ok(true);
                        }
                        self.add_leftover(&known, None)?;
                    }
                    self.finish_publish(&track, &Placed::at(&to, audio)?, &song.why)?;
                } else {
                    // Not there, someone else's, or cut off while it was written. A file in
                    // the shared folder stays, whichever it is.
                    if is == Look::NotOurs && self.is_private(&to) {
                        std::fs::remove_file(&to)?;
                    }
                    let whole = || look(&work, audio) == Look::Ours;
                    // A song that has its file already keeps it.
                    if song.why.save.is_none() || known.is_some() || !whole() {
                        return Ok(true);
                    }
                    let Some((new, _)) = self.put(&work, &work, &song, Some(job))? else {
                        return Ok(true);
                    };
                    self.finish_publish(&track, &new, &song.why)?;
                }
                if song.why.save.is_some() {
                    saved.push(song.track.id.clone());
                }
                Ok(true)
            }
            Does::Try { temp, work } => Ok(self.clear_temp(&temp, work.as_deref())),
            Does::Replace {
                id,
                path,
                aside,
                audio,
            } => {
                match look(&aside, audio) {
                    Look::Unsure => return Ok(false),
                    Look::Gone => {}
                    Look::NotOurs => {
                        self.put_back(&aside, &path);
                    }
                    Look::Ours => {
                        let record = self.inner.library.download(&id)?;
                        if record.is_none() || self.saved_file(&id).is_some() {
                            self.take_away_or_later(&aside, audio, None)?;
                        } else if let Some(track) = self.inner.library.track(&id)? {
                            self.restore(&id, &path, &aside, &track, audio)?;
                        } else {
                            self.record_place(&id, &Placed::at(&aside, audio)?)?;
                        }
                    }
                }
                Ok(true)
            }
            Does::Delete { path, aside, audio } => {
                match look(&aside, audio) {
                    Look::Unsure => return Ok(false),
                    Look::Gone => {
                        // It wasn't moved yet, or it is done.
                        let needed = self.inner.library.download_paths()?;
                        if !needed.iter().any(|p| Path::new(p) == path) {
                            self.take_away_or_later(&path, audio, None)?;
                        }
                    }
                    _ => {
                        // What is at `path` by now is another file.
                        self.forget_leftover(&path)?;
                        let taken = self.finish_aside(&path, &aside, |p| look(p, audio));
                        if let Taken::Later(at) = taken {
                            self.add_leftover(&at, Some(audio))?;
                        }
                    }
                }
                Ok(true)
            }
        }
    }

    /// `id` isn't wanted any more: a save of it that is still open, because its folder can't
    /// be read now, must not bring it back.
    pub(super) fn give_up_saves(&self, id: &TrackId) -> Result<()> {
        for job in self.jobs() {
            if let Does::Publish {
                temp, track, work, ..
            } = job.does
                && track.id == *id
            {
                match temp {
                    Some(temp) => self.note_job(
                        &job.id,
                        Does::Try {
                            temp,
                            work: Some(work),
                        },
                    )?,
                    None => self.close_job(&job.id)?,
                }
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
        let audio = super::fingerprint(work.path())?;
        let probe = folder.join(temp_name("opus")?);
        let job = self.open_job(Does::Try {
            temp: probe.clone(),
            work: Some(work.path().to_owned()),
        })?;
        let done = match self.write_new(work.path(), &probe) {
            Err((e, made)) => {
                if let Some(made) = made {
                    self.drop_temp(&probe, &made);
                }
                Err(e.into())
            }
            Ok(made) => match self.take_away_or_later(&probe, audio, Some(&made))? {
                Taken::Later(_) => Err(Error::internal("the folder doesn't let files go")),
                _ => Ok(()),
            },
        };
        self.close_job(&job)?;
        done
    }
}

impl Song<'_> {
    fn publish(&self, temp: Option<&Path>, to: &Path, work: &Path) -> Does {
        Does::Publish {
            temp: temp.map(Path::to_owned),
            to: to.to_owned(),
            work: work.to_owned(),
            track: Box::new(self.track.clone()),
            audio: self.audio,
            why: self.why.clone(),
        }
    }

    /// Whether the file `made`, or at least all of the song, is at `path`.
    fn is_at(&self, path: &Path, made: &Handle) -> bool {
        is_still(path, made) || look(path, self.audio) == Look::Ours
    }

    /// The file `made`, which should be at `path` now.
    fn placed(&self, path: PathBuf, made: &Handle) -> std::io::Result<Placed> {
        if !self.is_at(&path, made) {
            // Someone put another file here meanwhile, and ours is gone.
            return Err(ErrorKind::AlreadyExists.into());
        }
        let stamp = Stamp::of(&std::fs::metadata(&path)?);
        Ok(Placed {
            path,
            audio: self.audio,
            stamp,
        })
    }
}

/// Whether `part` holds nothing but the beginning of `whole`, or all of it.
fn is_start_of(part: File, whole: File) -> std::io::Result<bool> {
    let left = part.metadata()?.len();
    if left > whole.metadata()?.len() {
        return Ok(false);
    }
    let mut whole = BufReader::new(whole);
    let mut part = BufReader::new(part);
    let mut read = 0;
    loop {
        let a = part.fill_buf()?;
        if a.is_empty() {
            return Ok(read == left);
        }
        let b = whole.fill_buf()?;
        let n = a.len().min(b.len());
        if n == 0 || a[..n] != b[..n] {
            return Ok(false);
        }
        read += n as u64;
        part.consume(n);
        whole.consume(n);
    }
}

fn is_still(path: &Path, made: &Handle) -> bool {
    Handle::from_path(path).is_ok_and(|h| h == *made)
}

/// `name.ext`, `name (2).ext`, ...
fn names(work: &Path, at: &Place<'_>) -> impl Iterator<Item = PathBuf> {
    let ext = extension(work);
    (1..=MAX_SAME_NAME).map(move |n| match n {
        1 => at.dir.join(format!("{}.{ext}", at.name)),
        n => at.dir.join(format!("{} ({n}).{ext}", at.name)),
    })
}

/// Does `f` again for a while on Windows, which refuses to rename a file while something
/// (a player, a virus scanner) has it open.
fn patiently(f: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    use ErrorKind::{AlreadyExists, NotFound, Unsupported};
    let mut tries = if cfg!(windows) { 20 } else { 1 };
    loop {
        tries -= 1;
        match f() {
            Err(e) if tries > 0 && !matches!(e.kind(), AlreadyExists | NotFound | Unsupported) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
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
    patiently(|| std::fs::rename(from, to))
}
