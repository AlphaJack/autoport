//! The page in VISE Menu through its extension ABI, `vise_menu_ext_v1`
//! (`plugins/vise-menu/src/plugin_menu_registry.hpp`, menu ABI 1.3).
//!
//! VISE Menu may start after this plugin, so a tick looks for it every `TRY_EVERY` seconds and
//! gives up after `GIVE_UP`. Its rows call back on the script tick: a change saves
//! `settings.json` there; Rescan runs on a thread of its own.

use std::ffi::{CString, c_char, c_void};
use std::mem::offset_of;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use vise_plugin::{Host, HostApiV1, LogLevel, OK, Status};

use super::{ABOUT, HEADING, PAGE, Page, RESCAN, RESCAN_ABOUT, STATUS, system};
use crate::read::settings::MOST_PRIORITY;
use crate::write::run::Done;

/// `vise_menu_ext_handle_t`.
type Handle = u64;
type ActionFn = unsafe extern "C" fn(user: *mut c_void);
type ValueFn = unsafe extern "C" fn(user: *mut c_void, value: i32);
/// A field this plugin does not call: any function pointer keeps the layout.
type Unused = Option<unsafe extern "C" fn()>;

type RegisterInt = unsafe extern "C" fn(
    page: *const c_char,
    label: *const c_char,
    description: *const c_char,
    initial: i32,
    min: i32,
    max: i32,
    step: i32,
    f: Option<ValueFn>,
    user: *mut c_void,
    out: *mut Handle,
) -> Status;

/// `vise_menu_ext_v1`. Fields past `size` are not there on an older VISE Menu: read one only
/// after `field!` checked it.
#[repr(C)]
#[derive(Debug)]
pub struct ExtV1 {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    register_submenu: Option<
        unsafe extern "C" fn(
            page: *const c_char,
            heading: *const c_char,
            description: *const c_char,
            out: *mut Handle,
        ) -> Status,
    >,
    unregister_submenu: Unused,
    register_action: Option<
        unsafe extern "C" fn(
            page: *const c_char,
            label: *const c_char,
            description: *const c_char,
            f: Option<ActionFn>,
            user: *mut c_void,
            out: *mut Handle,
        ) -> Status,
    >,
    register_toggle: Option<
        unsafe extern "C" fn(
            page: *const c_char,
            label: *const c_char,
            description: *const c_char,
            initial: i32,
            f: Option<ValueFn>,
            user: *mut c_void,
            out: *mut Handle,
        ) -> Status,
    >,
    unregister_item: Unused,
    set_toggle_state: Option<unsafe extern "C" fn(h: Handle, enabled: i32) -> Status>,
    // 1.1
    is_menu_open: Unused,
    // 1.2
    register_int: Option<RegisterInt>,
    register_float: Unused,
    register_list: Unused,
    register_header: Unused,
    set_int: Option<unsafe extern "C" fn(h: Handle, value: i32) -> Status>,
    set_float: Unused,
    set_list_index: Unused,
    register_info: Option<
        unsafe extern "C" fn(
            page: *const c_char,
            label: *const c_char,
            text: *const c_char,
            out: *mut Handle,
        ) -> Status,
    >,
    set_info_text: Option<unsafe extern "C" fn(h: Handle, text: *const c_char) -> Status>,
    set_label: Unused,
    set_description: Unused,
    set_visible: Unused,
    // 1.3
    run_row: Option<unsafe extern "C" fn(row: *const c_char) -> Status>,
    get_row_toggle_state: Unused,
}

/// `vise_menu_get_ext_v1`.
pub type Getter = unsafe extern "C" fn() -> *const ExtV1;

/// The getter at `f`.
///
/// # Safety
/// `f` is `vise_menu_get_ext_v1`: VISE Menu exports it as `const vise_menu_ext_v1* (*)(void)`.
unsafe fn getter_at(f: *mut c_void) -> Getter {
    // SAFETY: per the contract.
    unsafe { std::mem::transmute::<*mut c_void, Getter>(f) }
}

/// The menu ABI's major version this plugin speaks.
const ABI_MAJOR: u16 = 1;
/// vise-vfs's Rescan row: `ext_` and its page id, `/`, its label's slug (`row_key_bindings.hpp`
/// `make_row_id`; `vise-vfs/src/plugin_entry.cpp` registers "Rescan mods/ & mods/stream/").
const VFS_RESCAN: &str = "ext_vise_vfs/rescan_mods_mods_stream";
/// Seconds between looks for VISE Menu.
const TRY_EVERY: f64 = 1.0;
/// Seconds after which VISE Menu is taken as not installed.
const GIVE_UP: f64 = 120.0;

/// A checked `vise_menu_ext_v1`: VISE Menu keeps it while it runs.
struct Ext(*const ExtV1);

// SAFETY: the table is VISE Menu's, read only, and its functions may be called from any thread
// (its registry locks).
unsafe impl Send for Ext {}

/// Reads the field `$f` of `$ext`, when VISE Menu's table has it.
macro_rules! field {
    ($ext:expr, $f:ident) => {
        if $ext.covers(offset_of!(ExtV1, $f) + size_of::<usize>()) {
            // SAFETY: the table is at least that long; a raw place reads only that field.
            unsafe { (*$ext.0).$f }
        } else {
            None
        }
    };
}

/// A line of the page: its label, and the text beside it.
#[derive(Clone, Copy)]
struct Line<'a> {
    label: &'a str,
    text: &'a str,
}

impl Ext {
    /// The table `getter` gives, when it speaks [`ABI_MAJOR`] and has the 1.2 rows.
    fn new(getter: Getter) -> Option<Self> {
        // SAFETY: VISE Menu's exported getter takes nothing.
        let p = unsafe { getter() };
        if p.is_null() {
            return None;
        }
        // SAFETY: a non-null table starts with its size and version.
        let (size, major) = unsafe { ((*p).size, (*p).abi_major) };
        let ext = Self(p);
        (major == ABI_MAJOR && size as usize >= offset_of!(ExtV1, set_label)).then_some(ext)
    }

    fn covers(&self, end: usize) -> bool {
        // SAFETY: checked non-null in `new`.
        (unsafe { (*self.0).size }) as usize >= end
    }

    fn submenu(&self) -> bool {
        let Some(f) = field!(self, register_submenu) else {
            return false;
        };
        let (page, heading, about) = (c(PAGE), c(HEADING), c(ABOUT));
        let mut h = 0;
        // SAFETY: the strings and `h` outlive the call; VISE Menu copies the strings.
        unsafe { f(page.as_ptr(), heading.as_ptr(), about.as_ptr(), &raw mut h) == OK }
    }

    fn info(&self, line: Line<'_>) -> Option<Handle> {
        let f = field!(self, register_info)?;
        let (page, label, text) = (c(PAGE), c(line.label), c(line.text));
        let mut h = 0;
        // SAFETY: as in `submenu`.
        let ok = unsafe { f(page.as_ptr(), label.as_ptr(), text.as_ptr(), &raw mut h) == OK };
        ok.then_some(h)
    }

    fn action(&self, line: Line<'_>, call: ActionFn) -> Option<Handle> {
        let f = field!(self, register_action)?;
        let (page, label, about) = (c(PAGE), c(line.label), c(line.text));
        let mut h = 0;
        let user = std::ptr::null_mut();
        // SAFETY: as in `submenu`; `call` ignores `user`.
        let ok = unsafe {
            f(
                page.as_ptr(),
                label.as_ptr(),
                about.as_ptr(),
                Some(call),
                user,
                &raw mut h,
            ) == OK
        };
        ok.then_some(h)
    }

    /// A toggle for pack `i`, which its callback gets as `user`.
    fn toggle(&self, label: &str, on: bool, i: usize) -> Option<Handle> {
        let f = field!(self, register_toggle)?;
        let (page, label, about) = (c(PAGE), c(label), c("Load this pack"));
        let mut h = 0;
        // SAFETY: as in `submenu`; `user` is an index, never dereferenced.
        let ok = unsafe {
            f(
                page.as_ptr(),
                label.as_ptr(),
                about.as_ptr(),
                i32::from(on),
                Some(on_toggle),
                std::ptr::without_provenance_mut(i),
                &raw mut h,
            ) == OK
        };
        ok.then_some(h)
    }

    /// A priority row for pack `i`, which its callback gets as `user`.
    fn priority(&self, label: &str, priority: i64, i: usize) -> Option<Handle> {
        let f = field!(self, register_int)?;
        let (page, label) = (c(PAGE), c(label));
        let about = c("When two packs change the same car, the higher priority wins");
        let most = i32::try_from(MOST_PRIORITY).ok()?;
        let initial = i32::try_from(priority).ok()?;
        let mut h = 0;
        // SAFETY: as in `toggle`.
        let ok = unsafe {
            f(
                page.as_ptr(),
                label.as_ptr(),
                about.as_ptr(),
                initial,
                0,
                most,
                1,
                Some(on_priority),
                std::ptr::without_provenance_mut(i),
                &raw mut h,
            ) == OK
        };
        ok.then_some(h)
    }

    fn set_toggle(&self, h: Handle, on: bool) {
        if let Some(f) = field!(self, set_toggle_state) {
            // SAFETY: a handle VISE Menu gave.
            unsafe { f(h, i32::from(on)) };
        }
    }

    fn set_int(&self, h: Handle, value: i64) {
        if let (Some(f), Ok(v)) = (field!(self, set_int), i32::try_from(value)) {
            // SAFETY: as in `set_toggle`.
            unsafe { f(h, v) };
        }
    }

    fn set_info(&self, h: Handle, text: &str) {
        if let Some(f) = field!(self, set_info_text) {
            let text = c(text);
            // SAFETY: as in `set_toggle`; VISE Menu copies the text.
            unsafe { f(h, text.as_ptr()) };
        }
    }

    /// Asks vise-vfs to read the package again through its own Rescan row.
    fn vfs_rescan(&self) -> bool {
        let Some(f) = field!(self, run_row) else {
            return false;
        };
        let row = c(VFS_RESCAN);
        // SAFETY: VISE Menu copies the id; safe from any thread (the header).
        unsafe { f(row.as_ptr()) == OK }
    }
}

/// `s` as a C string, without NULs.
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

struct Shown {
    ext: Ext,
    page: Page,
    toggles: Vec<Option<Handle>>,
    priorities: Vec<Option<Handle>>,
    status: Option<Handle>,
}

impl Shown {
    fn say(&self, text: &str) {
        if let Some(h) = self.status {
            self.ext.set_info(h, text);
        }
    }
}

struct Waiting {
    page: Page,
    /// VISE's host table, as `usize` (the Linux lookup starts from its `log`).
    host: usize,
    since: f64,
    last: f64,
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// Does the launch's work again, set by the host (`set_rerun`).
type Rerun = Box<dyn Fn() -> Done + Send>;
static RERUN: Mutex<Option<Rerun>> = Mutex::new(None);
static RESCANNING: AtomicBool = AtomicBool::new(false);

/// How Rescan does the launch's work again on this host.
pub fn set_rerun(rerun: Rerun) {
    if let Ok(mut r) = RERUN.lock() {
        *r = Some(rerun);
    }
}

/// Starts looking for VISE Menu, to show the page of `done`'s packs. Nothing when the launch
/// found no data folder.
///
/// # Safety
/// `raw` is `host`'s table, valid until the plugin's shutdown.
pub unsafe fn start(host: Host<'_>, raw: *const HostApiV1, done: &Done) {
    if done.data.as_os_str().is_empty() {
        return;
    }
    if let Ok(mut w) = WAITING.lock() {
        *w = Some(Waiting {
            page: Page::new(done.data.clone(), done.packs.clone()),
            host: raw.expose_provenance(),
            since: 0.0,
            last: f64::NEG_INFINITY,
        });
    }
    // SAFETY: `tick` only touches this file's statics.
    if let Err(status) = unsafe { host.register_tick(tick, std::ptr::null_mut()) } {
        host.log(
            LogLevel::Warn,
            &format!("autoport: no VISE Menu page: the tick was refused ({status})"),
        );
    }
}

unsafe extern "C" fn tick(_user: *mut c_void, dt: f64) {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(mut slot) = WAITING.lock() else {
            return;
        };
        let Some(w) = slot.as_mut() else {
            return;
        };
        w.since += dt;
        if w.since - w.last < TRY_EVERY {
            return;
        }
        w.last = w.since;
        let host = std::ptr::with_exposed_provenance::<HostApiV1>(w.host);
        // SAFETY: `system` gives the address of `vise_menu_get_ext_v1`.
        let ext = system::getter(host)
            .map(|f| unsafe { getter_at(f) })
            .and_then(Ext::new);
        let over = w.since > GIVE_UP;
        if let Some(ext) = ext {
            if let Some(w) = slot.take() {
                show(ext, w.page);
            }
        } else if over {
            *slot = None;
        }
    }))
    .ok();
}

fn show(ext: Ext, page: Page) {
    if !ext.submenu() {
        return;
    }
    let count = page.packs.len();
    let status = ext.info(Line {
        label: STATUS,
        text: &format!("{count} packs"),
    });
    let rescan = Line {
        label: RESCAN,
        text: RESCAN_ABOUT,
    };
    ext.action(rescan, on_rescan);
    let mut toggles = Vec::with_capacity(count);
    let mut priorities = Vec::with_capacity(count);
    for (i, p) in page.packs.iter().enumerate() {
        toggles.push(ext.toggle(&page.on_label(i), p.on, i));
        priorities.push(ext.priority(&page.priority_label(i), p.priority, i));
    }
    if let Ok(mut s) = SHOWN.lock() {
        *s = Some(Shown {
            ext,
            page,
            toggles,
            priorities,
            status,
        });
    }
}

unsafe extern "C" fn on_toggle(user: *mut c_void, enabled: i32) {
    catch_unwind(AssertUnwindSafe(|| {
        let i = user.addr();
        let Ok(mut slot) = SHOWN.lock() else {
            return;
        };
        let Some(s) = slot.as_mut() else {
            return;
        };
        let answer = s.page.toggle(i, enabled != 0);
        if let (Some(on), Some(Some(h))) = (answer.toggle, s.toggles.get(i)) {
            s.ext.set_toggle(*h, on);
        }
        s.say(&answer.text);
    }))
    .ok();
}

unsafe extern "C" fn on_priority(user: *mut c_void, value: i32) {
    catch_unwind(AssertUnwindSafe(|| {
        let i = user.addr();
        if let Ok(mut slot) = SHOWN.lock()
            && let Some(s) = slot.as_mut()
        {
            let text = s.page.priority(i, i64::from(value));
            s.say(&text);
        }
    }))
    .ok();
}

unsafe extern "C" fn on_rescan(_user: *mut c_void) {
    catch_unwind(|| {
        if RESCANNING.swap(true, Ordering::AcqRel) {
            return;
        }
        say("rescan: reading the car packs");
        let spawned = std::thread::Builder::new()
            .name("autoport-rescan".into())
            .spawn(|| {
                catch_unwind(rescan).ok();
                RESCANNING.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            RESCANNING.store(false, Ordering::Release);
        }
    })
    .ok();
}

fn say(text: &str) {
    if let Ok(slot) = SHOWN.lock()
        && let Some(s) = slot.as_ref()
    {
        s.say(text);
    }
}

/// The launch's work again, then vise-vfs told to read the package.
fn rescan() {
    let Some(done) = RERUN
        .lock()
        .ok()
        .as_deref()
        .and_then(Option::as_ref)
        .map(|rerun| rerun())
    else {
        say("rescan: not available here");
        return;
    };
    let Ok(mut slot) = SHOWN.lock() else {
        return;
    };
    let Some(s) = slot.as_mut() else {
        return;
    };
    for (i, p) in done.packs.iter().enumerate() {
        if s.page.packs.get(i).is_some_and(|old| old.id == p.id) {
            if let Some(Some(h)) = s.toggles.get(i) {
                s.ext.set_toggle(*h, p.on);
            }
            if let Some(Some(h)) = s.priorities.get(i) {
                s.ext.set_int(*h, p.priority);
            }
        }
    }
    let new = done.packs.len().saturating_sub(s.page.packs.len());
    s.page.packs = done.packs;
    let problems = done
        .lines
        .iter()
        .filter(|(l, _)| matches!(l, LogLevel::Warn | LogLevel::Error))
        .count();
    let mut text = format!("rescan: done, {problems} warnings; see autoport.log");
    if done.changed && !s.ext.vfs_rescan() {
        text.push_str("; use vise-vfs's Rescan or restart the game to load it");
    }
    if new > 0 {
        text.push_str("; new packs show here at the next start");
    }
    s.say(&text);
}

#[cfg(all(test, target_pointer_width = "64"))]
mod layout_x64;
