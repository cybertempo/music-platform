//! Native players that outlive the Dart code that made them.
//!
//! On Android the app's process often lives on after its window and media service are
//! gone, and then the Flutter engine is destroyed. That frees the Dart function libmpv
//! calls when something happens, but not the player itself: it goes on holding its
//! connection, and calls the freed function as soon as that connection ends. That closed
//! the app on 28 December 2026.
//!
//! So Dart names its players here. When the engine goes, the Android host first takes
//! the function away from them ([`silence`]), and once it is gone closes them
//! ([`close`]).

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};

/// Players by the address of their `mpv_handle`.
#[derive(Default)]
struct Players {
    /// A handle may finish registering after Android starts teardown.
    detaching: bool,
    /// A running Dart isolate uses them.
    open: BTreeSet<i64>,
    /// Their isolate is going or gone.
    left: BTreeSet<i64>,
}

static PLAYERS: Mutex<Players> = Mutex::new(Players {
    detaching: false,
    open: BTreeSet::new(),
    left: BTreeSet::new(),
});

fn players() -> MutexGuard<'static, Players> {
    PLAYERS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn opened(handle: i64) {
    if handle != 0 {
        players().register(handle, mute);
    }
}

fn mute(handle: i64) {
    if let Some(mpv) = mpv::functions() {
        mpv.silence(handle);
    }
}

impl Players {
    fn register(&mut self, handle: i64, silence: impl FnOnce(i64)) {
        if self.detaching {
            silence(handle);
            self.left.insert(handle);
        } else {
            self.open.insert(handle);
        }
    }

    // Both shutdown paths compete for the same handle under PLAYERS.
    // Once silenced, only the native drain may destroy it.
    fn claim_for_dart(&mut self, handle: i64) -> bool {
        self.open.remove(&handle)
    }

    fn detach(&mut self, mut silence: impl FnMut(i64)) {
        self.detaching = true;
        for h in std::mem::take(&mut self.open) {
            silence(h);
            self.left.insert(h);
        }
    }

    fn drain(&mut self) -> BTreeSet<i64> {
        std::mem::take(&mut self.left)
    }
}

pub(crate) fn closing(handle: i64) -> bool {
    players().claim_for_dart(handle)
}

/// Every open player stops calling into Dart. Quick, and done when this returns.
pub(crate) fn silence() {
    players().detach(mute);
}

/// Capture the old batch before scheduling cleanup. A delayed worker must
/// never drain handles belonging to a later engine that is still detaching.
pub(crate) fn begin_session() {
    let left = {
        let mut p = players();
        p.detach(mute);
        p.detaching = false;
        p.drain()
    };
    schedule_destroy(left);
}

/// Called by Android after its isolate is gone.
pub(crate) fn close() {
    let left = players().drain();
    schedule_destroy(left);
}

fn schedule_destroy(left: BTreeSet<i64>) {
    if !left.is_empty() {
        std::thread::spawn(move || destroy(left));
    }
}

fn destroy(left: BTreeSet<i64>) {
    if let Some(mpv) = mpv::functions() {
        for h in left {
            mpv.close(h);
        }
    }
}

/// `LeftoverPlayers.silence()` in Kotlin.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cybertempo_xendale_LeftoverPlayers_silence(
    _env: *mut std::ffi::c_void,
    _object: *mut std::ffi::c_void,
) {
    silence();
}

/// `LeftoverPlayers.close()` in Kotlin.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cybertempo_xendale_LeftoverPlayers_close(
    _env: *mut std::ffi::c_void,
    _object: *mut std::ffi::c_void,
) {
    close();
}

/// The two libmpv functions this needs, from the copy the app already loaded. Linux is
/// here for the tests; on desktop the process ends with its window.
#[cfg(any(target_os = "android", target_os = "linux"))]
mod mpv {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::sync::OnceLock;

    type Wakeup = extern "C" fn(*mut c_void);
    type SetWakeup = unsafe extern "C" fn(*mut c_void, Option<Wakeup>, *mut c_void);
    type Destroy = unsafe extern "C" fn(*mut c_void);

    pub(super) struct Functions {
        set_wakeup_callback: SetWakeup,
        terminate_destroy: Destroy,
    }

    impl Functions {
        pub(super) fn silence(&self, handle: i64) {
            // SAFETY: Dart registered the handle and takes it off before closing it, so
            // the player exists. libmpv allows this call from any thread, and holds the
            // lock its own calls of the function are made under.
            unsafe { (self.set_wakeup_callback)(handle as *mut c_void, None, std::ptr::null_mut()) }
        }

        pub(super) fn close(&self, handle: i64) {
            // SAFETY: as above. Its isolate is gone, so nothing else uses the handle, and
            // it was taken off the list, so it is closed once.
            unsafe { (self.terminate_destroy)(handle as *mut c_void) }
        }
    }

    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;

    pub(super) fn functions() -> Option<&'static Functions> {
        static FUNCTIONS: OnceLock<Option<Functions>> = OnceLock::new();
        FUNCTIONS.get_or_init(load).as_ref()
    }

    fn load() -> Option<Functions> {
        let names: [&CStr; 2] = [c"libmpv.so", c"libmpv.so.2"];
        // SAFETY: the names are valid C strings, and the library stays loaded. Both types
        // are those of libmpv's client.h.
        unsafe {
            let library = names
                .iter()
                .map(|n| dlopen(n.as_ptr(), RTLD_NOW))
                .find(|l| !l.is_null());
            let Some(library) = library else {
                tracing::error!("libmpv not found; players left behind stay open");
                return None;
            };
            let set = dlsym(library, c"mpv_set_wakeup_callback".as_ptr());
            let destroy = dlsym(library, c"mpv_terminate_destroy".as_ptr());
            if set.is_null() || destroy.is_null() {
                tracing::error!("libmpv lacks a function; players left behind stay open");
                return None;
            }
            Some(Functions {
                set_wakeup_callback: std::mem::transmute::<*mut c_void, SetWakeup>(set),
                terminate_destroy: std::mem::transmute::<*mut c_void, Destroy>(destroy),
            })
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
mod mpv {
    pub(super) struct Functions;

    impl Functions {
        pub(super) fn silence(&self, _: i64) {}
        pub(super) fn close(&self, _: i64) {}
    }

    pub(super) fn functions() -> Option<&'static Functions> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Players;

    #[test]
    fn dart_claim_before_detach_prevents_native_destroy() {
        let mut p = Players::default();
        p.open.insert(1);
        assert!(p.claim_for_dart(1));
        assert!(!p.claim_for_dart(1));
        p.detach(|_| unreachable!());
        assert!(p.drain().is_empty());
    }

    #[test]
    fn registration_after_silence_is_muted_and_owned_by_native() {
        let mut p = Players::default();
        p.detach(|_| unreachable!());
        let mut muted = Vec::new();
        p.register(7, |h| muted.push(h));
        assert_eq!(muted, [7]);
        assert!(!p.claim_for_dart(7));
        assert_eq!(p.drain().into_iter().collect::<Vec<_>>(), [7]);
    }

    #[test]
    fn native_claim_excludes_late_music_and_beep_dispose() {
        let mut p = Players::default();
        p.open.extend([1, 2]);
        let mut muted = Vec::new();
        p.detach(|h| muted.push(h));
        assert_eq!(muted, [1, 2]);
        assert!(!p.claim_for_dart(1));
        p.detach(|_| unreachable!());
        assert_eq!(p.drain().into_iter().collect::<Vec<_>>(), [1, 2]);
        assert!(!p.claim_for_dart(2));
        assert!(p.drain().is_empty());
    }
}
