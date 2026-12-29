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
    /// A running Dart isolate uses them.
    open: BTreeSet<i64>,
    /// Their isolate is going or gone.
    left: BTreeSet<i64>,
}

static PLAYERS: Mutex<Players> = Mutex::new(Players {
    open: BTreeSet::new(),
    left: BTreeSet::new(),
});

fn players() -> MutexGuard<'static, Players> {
    PLAYERS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn opened(handle: i64) {
    if handle != 0 {
        players().open.insert(handle);
    }
}

pub(crate) fn closing(handle: i64) {
    players().open.remove(&handle);
}

/// Every open player stops calling into Dart. Quick, and done when this returns.
pub(crate) fn silence() {
    let mut p = players();
    let open = std::mem::take(&mut p.open);
    if open.is_empty() {
        return;
    }
    if let Some(mpv) = mpv::functions() {
        for h in &open {
            mpv.silence(*h);
        }
    }
    p.left.extend(open);
}

/// Closes the silenced players. May take a moment, so not on the main thread, and only
/// once their isolate is gone.
pub(crate) fn close() {
    let left = std::mem::take(&mut players().left);
    if left.is_empty() {
        return;
    }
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
