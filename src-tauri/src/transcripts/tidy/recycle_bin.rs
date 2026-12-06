//! The Recycle Bin, through the shell's IFileOperation (#262). Ferlo never
//! deletes for good: before an item goes, a progress sink sees whether the
//! shell will put it in the Recycle Bin, and refuses it when not (a drive
//! without one, an item too big for it, a bin set to delete at once). The
//! COM calls are written out as shobjidl_core.h lays them out: no crate.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Hresult = i32;
type Raw = *mut c_void;

#[repr(C)]
#[derive(PartialEq, Eq)]
struct Guid(u32, u16, u16, [u8; 8]);

const CLSID_FILE_OPERATION: Guid = Guid(
    0x3ad0_5575,
    0x8857,
    0x4850,
    [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
);
const IID_FILE_OPERATION: Guid = Guid(
    0x947a_ab5f,
    0x0a5c,
    0x4c13,
    [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8],
);
const IID_SHELL_ITEM: Guid = Guid(
    0x4382_6d1e,
    0xe718,
    0x42ee,
    [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
);
const IID_UNKNOWN: Guid = Guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_PROGRESS_SINK: Guid = Guid(
    0x04b0_f1a7,
    0x9490,
    0x44bc,
    [0x96, 0xe1, 0x42, 0x96, 0xa3, 0x12, 0x52, 0xe2],
);

const S_OK: Hresult = 0;
const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as Hresult;
const E_POINTER: Hresult = 0x8000_4003_u32 as Hresult;
const E_ABORT: Hresult = 0x8000_4004_u32 as Hresult;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
const CLSCTX_ALL: u32 = 0x17;
/// Silent, no confirmation, to the Recycle Bin (ALLOWUNDO, RECYCLEONDELETE),
/// no error dialog. The system's own question before deleting for good
/// (WANTNUKEWARNING) stays behind the sink, should one ever get past it.
const FLAGS: u32 = 0x0004 | 0x0010 | 0x0040 | 0x0400 | 0x4000 | 0x0008_0000;
/// TRANSFER_SOURCE_FLAGS: the shell will put the item in the Recycle Bin.
const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, init: u32) -> Hresult;
    fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: Raw,
        context: u32,
        iid: *const Guid,
        out: *mut Raw,
    ) -> Hresult;
}

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(
        path: *const u16,
        bind: Raw,
        iid: *const Guid,
        out: *mut Raw,
    ) -> Hresult;
}

/// In the Recycle Bin, or an error with the item left where it was.
pub(super) fn move_to_trash(path: &Path) -> Result<(), String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // A thread of its own: IFileOperation wants a single-threaded apartment,
    // which a pool's thread may have set up otherwise.
    std::thread::spawn(move || recycle(&path))
        .join()
        .map_err(|_| "the Recycle Bin's thread stopped".to_owned())?
}

fn recycle(path: &[u16]) -> Result<(), String> {
    let init = COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE;
    // SAFETY: COM is set up on this new thread, used, and taken down on it;
    // `path` ends with a NUL.
    unsafe {
        check("CoInitializeEx", CoInitializeEx(std::ptr::null(), init))?;
        let result = delete(path);
        CoUninitialize();
        result
    }
}

/// SAFETY: COM is set up on this thread; `path` ends with a NUL. Every
/// object is released (its `Com` dropped) before this returns.
unsafe fn delete(path: &[u16]) -> Result<(), String> {
    let null = std::ptr::null_mut();
    let mut out = null;
    let made = CoCreateInstance(
        &CLSID_FILE_OPERATION,
        null,
        CLSCTX_ALL,
        &IID_FILE_OPERATION,
        &mut out,
    );
    check("CoCreateInstance", made)?;
    let operation = Com(out);
    let set = operation.call::<SetOperationFlags>(5)(operation.0, FLAGS);
    check("SetOperationFlags", set)?;
    let mut out = null;
    let found = SHCreateItemFromParsingName(path.as_ptr(), null, &IID_SHELL_ITEM, &mut out);
    check("SHCreateItemFromParsingName", found)?;
    let item = Com(out);
    let sink = Box::into_raw(Box::new(Sink {
        vtable: &SINK,
        refs: AtomicU32::new(1),
        refused: AtomicBool::new(false),
    }));
    let sink = Com(sink.cast());
    let queued = operation.call::<DeleteItem>(18)(operation.0, item.0, sink.0);
    check("DeleteItem", queued)?;
    let performed = operation.call::<PerformOperations>(21)(operation.0);
    let mut aborted = 0;
    let asked = operation.call::<GetAnyOperationsAborted>(22)(operation.0, &mut aborted);
    if (*sink.0.cast::<Sink>()).refused.load(Ordering::SeqCst) {
        return Err("the Recycle Bin would not take it: nothing deleted".to_owned());
    }
    check("PerformOperations", performed)?;
    check("GetAnyOperationsAborted", asked)?;
    if aborted != 0 {
        return Err("aborted".to_owned());
    }
    Ok(())
}

fn check(what: &str, code: Hresult) -> Result<(), String> {
    if code < 0 {
        return Err(format!("{what}: {:#010x}", code as u32));
    }
    Ok(())
}

/// A COM object we hold a reference to, released when dropped.
struct Com(Raw);

impl Com {
    /// Entry `index` of the object's vtable.
    ///
    /// SAFETY: `F` is that entry's signature.
    unsafe fn call<F: Copy>(&self, index: usize) -> F {
        let vtable = *self.0.cast::<*const *const c_void>();
        std::mem::transmute_copy::<*const c_void, F>(&*vtable.add(index))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the object's own Release, once, for the reference we held.
            unsafe { self.call::<Release>(2)(self.0) };
        }
    }
}

type Release = unsafe extern "system" fn(Raw) -> u32;
type SetOperationFlags = unsafe extern "system" fn(Raw, u32) -> Hresult;
type DeleteItem = unsafe extern "system" fn(Raw, Raw, Raw) -> Hresult;
type PerformOperations = unsafe extern "system" fn(Raw) -> Hresult;
type GetAnyOperationsAborted = unsafe extern "system" fn(Raw, *mut i32) -> Hresult;

/// An IFileOperationProgressSink of ours: it says no only before deleting
/// an item the shell would not put in the Recycle Bin.
#[repr(C)]
struct Sink {
    vtable: &'static SinkVtable,
    refs: AtomicU32,
    refused: AtomicBool,
}

/// IUnknown's three entries, then IFileOperationProgressSink's sixteen.
#[repr(C)]
struct SinkVtable {
    query_interface: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> Hresult,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    start_operations: unsafe extern "system" fn(Raw) -> Hresult,
    finish_operations: unsafe extern "system" fn(Raw, Hresult) -> Hresult,
    pre_rename_item: unsafe extern "system" fn(Raw, u32, Raw, *const u16) -> Hresult,
    post_rename_item: unsafe extern "system" fn(Raw, u32, Raw, *const u16, Hresult, Raw) -> Hresult,
    pre_move_item: unsafe extern "system" fn(Raw, u32, Raw, Raw, *const u16) -> Hresult,
    post_move_item:
        unsafe extern "system" fn(Raw, u32, Raw, Raw, *const u16, Hresult, Raw) -> Hresult,
    pre_copy_item: unsafe extern "system" fn(Raw, u32, Raw, Raw, *const u16) -> Hresult,
    post_copy_item:
        unsafe extern "system" fn(Raw, u32, Raw, Raw, *const u16, Hresult, Raw) -> Hresult,
    pre_delete_item: unsafe extern "system" fn(Raw, u32, Raw) -> Hresult,
    post_delete_item: unsafe extern "system" fn(Raw, u32, Raw, Hresult, Raw) -> Hresult,
    pre_new_item: unsafe extern "system" fn(Raw, u32, Raw, *const u16) -> Hresult,
    post_new_item: unsafe extern "system" fn(
        Raw,
        u32,
        Raw,
        *const u16,
        *const u16,
        u32,
        Hresult,
        Raw,
    ) -> Hresult,
    update_progress: unsafe extern "system" fn(Raw, u32, u32) -> Hresult,
    reset_timer: unsafe extern "system" fn(Raw) -> Hresult,
    pause_timer: unsafe extern "system" fn(Raw) -> Hresult,
    resume_timer: unsafe extern "system" fn(Raw) -> Hresult,
}

static SINK: SinkVtable = SinkVtable {
    query_interface,
    add_ref,
    release,
    start_operations,
    finish_operations,
    pre_rename_item,
    post_rename_item,
    pre_move_item,
    post_move_item,
    pre_copy_item,
    post_copy_item,
    pre_delete_item,
    post_delete_item,
    pre_new_item,
    post_new_item,
    update_progress,
    reset_timer,
    pause_timer,
    resume_timer,
};

unsafe extern "system" fn query_interface(this: Raw, iid: *const Guid, out: *mut Raw) -> Hresult {
    if out.is_null() {
        return E_POINTER;
    }
    if iid.is_null() || (*iid != IID_UNKNOWN && *iid != IID_PROGRESS_SINK) {
        *out = std::ptr::null_mut();
        return E_NOINTERFACE;
    }
    add_ref(this);
    *out = this;
    S_OK
}

unsafe extern "system" fn add_ref(this: Raw) -> u32 {
    (*this.cast::<Sink>()).refs.fetch_add(1, Ordering::SeqCst) + 1
}

unsafe extern "system" fn release(this: Raw) -> u32 {
    let left = (*this.cast::<Sink>()).refs.fetch_sub(1, Ordering::SeqCst) - 1;
    if left == 0 {
        drop(Box::from_raw(this.cast::<Sink>()));
    }
    left
}

/// Before the item goes: only into the Recycle Bin; else the operation stops.
unsafe extern "system" fn pre_delete_item(this: Raw, flags: u32, _: Raw) -> Hresult {
    if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE != 0 {
        return S_OK;
    }
    (*this.cast::<Sink>()).refused.store(true, Ordering::SeqCst);
    E_ABORT
}

/// The rest of the sink: nothing to say.
macro_rules! fine {
    ($($name:ident($($arg:ty),*);)+) => {$(
        unsafe extern "system" fn $name(_: Raw $(, _: $arg)*) -> Hresult {
            S_OK
        }
    )+};
}

fine! {
    start_operations();
    finish_operations(Hresult);
    pre_rename_item(u32, Raw, *const u16);
    post_rename_item(u32, Raw, *const u16, Hresult, Raw);
    pre_move_item(u32, Raw, Raw, *const u16);
    post_move_item(u32, Raw, Raw, *const u16, Hresult, Raw);
    pre_copy_item(u32, Raw, Raw, *const u16);
    post_copy_item(u32, Raw, Raw, *const u16, Hresult, Raw);
    post_delete_item(u32, Raw, Hresult, Raw);
    pre_new_item(u32, Raw, *const u16);
    post_new_item(u32, Raw, *const u16, *const u16, u32, Hresult, Raw);
    update_progress(u32, u32);
    reset_timer();
    pause_timer();
    resume_timer();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ferlo-bin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    #[ignore = "moves a file to this computer's Recycle Bin: CI runs it"]
    fn a_file_goes_to_the_recycle_bin() {
        let dir = scratch("moved");
        let file = dir.join("conversation.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        move_to_trash(&file).unwrap();
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "reaches this computer's own C$ share: CI runs it"]
    fn one_the_recycle_bin_cannot_take_stays_where_it_is() {
        let dir = scratch("kept");
        let file = dir.join("conversation.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        // The same file through the network, where there is no Recycle Bin:
        // Windows would delete it for good.
        let local = std::fs::canonicalize(&file).unwrap();
        let local = local.to_str().unwrap().trim_start_matches(r"\\?\");
        let shared = PathBuf::from(format!(r"\\localhost\{}${}", &local[..1], &local[2..]));
        assert!(shared.is_file(), "{} cannot be reached", shared.display());
        let (sent, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || sent.send(move_to_trash(&shared)));
        let result = answer
            .recv_timeout(Duration::from_secs(60))
            .expect("no answer within 60 s: a dialog waits?");
        assert!(result.is_err(), "{result:?}");
        assert!(file.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
