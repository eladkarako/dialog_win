pub mod color;

pub mod devmode;

pub mod file;

pub mod find;

pub mod folder;

pub mod font;

pub mod message;

pub mod openwith;

pub mod pagesetup;

pub mod print;

pub mod propsheet;

pub mod task;

use std::ffi::c_void;

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn CommDlgExtendedError() -> u32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(
        pvreserved: *mut c_void,
        dwcoint: u32,
    ) -> i32;

    fn CoUninitialize();

    fn CoCreateInstance(
        rclsid: *const Guid,
        punkouter: *mut c_void,
        dwclscontext: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;

    fn CoTaskMemFree(pv: *mut c_void);
}

/// A 16-byte COM class or interface identifier.
///
/// The layout matches the SDK `GUID` structure so the values can be
/// passed straight to `CoCreateInstance` and `QueryInterface`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Guid {
    /// First four bytes of the identifier.
    pub data1: u32,
    /// Next two bytes of the identifier.
    pub data2: u16,
    /// Next two bytes of the identifier.
    pub data3: u16,
    /// Final eight bytes of the identifier.
    pub data4: [u8; 8],
}

/// `CLSID_FileOpenDialog`: the modern open-file dialog.
pub const CLSID_FILE_OPEN_DIALOG: Guid = Guid {
    data1: 0xDC1C5A9C,
    data2: 0xE88A,
    data3: 0x4DDE,
    data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
};

/// `CLSID_FileSaveDialog`: the modern save-file dialog.
pub const CLSID_FILE_SAVE_DIALOG: Guid = Guid {
    data1: 0xC0B4E2F3,
    data2: 0xBA21,
    data3: 0x4773,
    data4: [0x8D, 0xBA, 0x33, 0x5E, 0xC9, 0x46, 0xEB, 0x8B],
};

/// `IID_IFileDialog`: interface shared by the open and save dialogs.
pub const IID_I_FILE_DIALOG: Guid = Guid {
    data1: 0x42F85136,
    data2: 0xDB7E,
    data3: 0x439C,
    data4: [0x85, 0xF1, 0xE4, 0x07, 0x5D, 0x13, 0x5F, 0xC8],
};

/// `IID_IShellItem`: a single namespace item (file or folder).
pub const IID_ISHELL_ITEM: Guid = Guid {
    data1: 0x43826D1E,
    data2: 0xE718,
    data3: 0x42EE,
    data4: [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE],
};

/// Outcome of a dialog interaction, reported as `state:` on stderr.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The dialog returned a value.
    Ok,

    /// The user dismissed the dialog without confirming.
    Cancel,

    /// The Windows API reported failure.
    Error,
}

impl State {
    /// Returns the grep-able spelling used on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Cancel => "cancel",
            State::Error => "error",
        }
    }
}

/// Everything a command needs to print its result.
///
/// stdout stays empty for every command: `emit` writes the `info`
/// line, the `result:` line, every `key:value` pair and the final
/// `state:` line to stderr, so callers can redirect stdout without
/// losing any output and can still filter the data lines with
/// `grep` or a string search.
pub trait Report {
    /// Name of the Windows entry point that was called.
    fn api(&self) -> &'static str;

    /// Whether the dialog produced a value, was cancelled, or failed.
    fn state(&self) -> State;

    /// The primary result, written to stderr as `result:<value>`.
    ///
    /// An empty string suppresses the line.
    fn value(&self) -> String;

    /// Human-readable summary written to stderr before the data.
    fn info(&self) -> String;

    /// Data lines written to stderr as `key:value`.
    ///
    /// Empty by default; dialogs append their own pairs (for example
    /// `button`, `path`, `color`, or `font`).
    fn data(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }
}

/// Writes a report entirely to stderr and returns the exit code.
///
/// The shape of the output is stable:
///
/// ```text
/// dialog closed; api=message-box-w, button=6
/// api:message-box-w
/// result:Yes
/// button:6
/// button-label:Yes
/// state:ok
/// ```
///
/// `state:` is always the last line, so a caller can check the
/// outcome without parsing anything else. stdout is never touched.
pub fn emit(report: &dyn Report) -> i32 {
    eprintln!("{}", report.info());
    eprintln!("api:{}", report.api());

    let value = report.value();
    if !value.is_empty() {
        eprintln!("result:{value}");
    }

    for (key, value) in report.data() {
        eprintln!("{key}:{value}");
    }

    let state = report.state();
    eprintln!("state:{}", state.as_str());

    match state {
        State::Ok => 0,
        State::Cancel => 3,
        State::Error => 4,
    }
}

/// Keeps COM initialised for the lifetime of a dialog.
///
/// Several shell dialogs (`SHBrowseForFolder`, `SHCreateItemFromParsingName`,
/// the modern file dialogs) require a COM apartment on the calling
/// thread; the guard initialises it once and releases it on drop.
pub struct ComGuard {
    active: bool,
}

/// Initialises COM in an apartment-threaded mode.
///
/// Already-initialised apartments are accepted, and a changed apartment
/// mode is tolerated because another part of the process may have set
/// it up first.
pub fn com_initialize() -> anyhow::Result<ComGuard> {
    const COINIT_APARTMENTTHREADED: u32 = 0x00000002;
    const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;

    let hr = unsafe {
        CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED,
        )
    };

    if hr == 0 || hr == 1 {
        return Ok(ComGuard { active: true });
    }
    if hr == RPC_E_CHANGED_MODE {
        return Ok(ComGuard { active: false });
    }

    Err(anyhow::anyhow!(
        "CoInitializeEx failed: {}",
        hresult_text(hr)
    ))
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.active {
            unsafe { CoUninitialize() };
        }
    }
}

/// Creates a COM object in-process and returns its interface pointer.
///
/// The caller owns the returned pointer and must release it through
/// the interface's `Release` method.
pub fn co_create(
    clsid: &Guid,
    iid: &Guid,
) -> anyhow::Result<*mut c_void> {
    const CLSCTX_INPROC_SERVER: u32 = 0x1;

    let mut pointer: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        CoCreateInstance(
            clsid,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            iid,
            &mut pointer,
        )
    };

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "CoCreateInstance failed: {}",
            hresult_text(hr)
        ));
    }

    Ok(pointer)
}

/// Frees a block allocated by the shell or by COM.
///
/// Used for item identifier lists and for strings returned through
/// `IShellItem::GetDisplayName`.
pub fn co_task_free(pointer: *mut c_void) {
    if !pointer.is_null() {
        unsafe { CoTaskMemFree(pointer) };
    }
}

/// Converts a Rust string into a nul-terminated UTF-16 buffer.
pub fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// Reads a nul-terminated UTF-16 string back into a `String`.
///
/// A null pointer yields an empty string.
pub fn from_wide(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }

    let mut length = 0usize;
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }

    from_wide_n(pointer, length)
}

/// Reads at most `cap` UTF-16 code units (excluding any terminator).
///
/// Used for fixed-size SDK buffers such as `DEVMODEW::dmDeviceName`.
pub fn from_wide_n(
    pointer: *const u16,
    cap: usize,
) -> String {
    if pointer.is_null() || cap == 0 {
        return String::new();
    }

    let slice = unsafe { std::slice::from_raw_parts(pointer, cap) };
    let end = slice
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(cap);

    String::from_utf16_lossy(&slice[..end])
}

/// Formats an `HRESULT` as `0x........` plus the system message when
/// the code wraps a Win32 error.
pub fn hresult_text(hr: i32) -> String {
    const FACILITY_WIN32: u32 = 0x0007;
    let code = hr as u32;
    let facility = (code >> 16) & 0x1FFF;

    if code & 0x8000_0000 != 0 && facility == FACILITY_WIN32 {
        let detail = std::io::Error::from_raw_os_error(
            (code & 0xFFFF) as i32,
        );
        return format!("0x{code:08X} ({detail})");
    }

    format!("0x{code:08X}")
}

/// Formats the last Win32 error of the calling thread.
pub fn os_error_text() -> String {
    format!("{}", std::io::Error::last_os_error())
}

/// Reads `CommDlgExtendedError` after a common dialog reported
/// failure.
///
/// Returns `None` when the code is zero, which means the user
/// cancelled the dialog, and a ready-to-print message otherwise.
pub fn comm_dialog_cancelled() -> Option<String> {
    let code = unsafe { CommDlgExtendedError() };

    if code == 0 {
        return None;
    }

    Some(format!(
        "dialog failed: 0x{code:04X} ({})",
        comm_dialog_error(code)
    ))
}

/// Maps `CommDlgExtendedError` codes to readable text.
///
/// The codes are grouped by dialog family (`0x1000` print,
/// `0x2000` font, `0x3000` file name, `0x4000` find/replace,
/// `0x5000` colour), so unknown values stay generic.
pub fn comm_dialog_error(code: u32) -> &'static str {
    match code {
        0xFFFF => "dialog failure",
        0x0001 => "invalid structure size",
        0x0002 => "initialisation failed",
        0x0003 => "no template",
        0x0004 => "no instance handle",
        0x0005 => "string load failure",
        0x0006 => "resource load failure",
        0x0007 => "resource lock failure",
        0x0008 => "memory lock failure",
        0x0009 => "memory allocation failure",
        0x000A => "no hook",
        0x000B => "message registration failure",
        0x000C => "find/replace registration failure",
        0x1001 => "printer setup failure",
        0x1002 => "printer parse failure",
        0x1003 => "default printer failure",
        0x1004 => "driver load failure",
        0x1005 => "device mode failure",
        0x1006 => "initialisation failure",
        0x1007 => "no printers",
        0x1008 => "no default printer",
        0x1009 => "device mode mismatch",
        0x100A => "create IC failure",
        0x100B => "printer not found",
        0x100C => "default printer different",
        0x2001 => "no fonts",
        0x2002 => "maximum size below minimum",
        0x3001 => "subclass failure",
        0x3002 => "invalid file name",
        0x3003 => "buffer too small",
        0x4001 => "zero-length buffer",
        0x5000 => "colour dialog failure",
        _ => "unknown dialog error",
    }
}
