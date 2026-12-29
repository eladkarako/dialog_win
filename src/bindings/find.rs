use std::ffi::c_void;

use anyhow::Result;
use clap::ValueEnum;

use super::{Report, State, comm_dialog_cancelled, to_wide};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn FindTextW(fr: *mut FindReplaceW) -> isize;

    fn ReplaceTextW(fr: *mut FindReplaceW) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        dwexstyle: u32,
        lpclassname: *const u16,
        lpwindowname: *const u16,
        dwstyle: u32,
        x: i32,
        y: i32,
        nwidth: i32,
        nheight: i32,
        hwndparent: isize,
        hmenu: isize,
        hinstance: isize,
        lpparam: *mut c_void,
    ) -> isize;

    fn DestroyWindow(hwnd: isize) -> i32;

    fn RegisterWindowMessageW(lpstring: *const u16) -> u32;

    fn GetMessageW(
        lpmsg: *mut Msg,
        hwnd: isize,
        wmin: u32,
        wmax: u32,
    ) -> i32;

    fn TranslateMessage(lpmsg: *const Msg) -> i32;

    fn DispatchMessageW(lpmsg: *const Msg) -> isize;
}

/// The message the common dialogs broadcast to their owner.
const FINDMSGSTRING: &str = "commdlg_FindReplace";

/// `HWND_MESSAGE`: a message-only parent for the hidden window.
const HWND_MESSAGE: isize = -3;

/// Number of UTF-16 units in the search and replace buffers.
const BUFFER_UNITS: usize = 256;

/// Which of the two dialogs is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Mode {
    /// Call `FindTextW`.
    #[value(help = "Show the Find dialog")]
    Find,

    /// Call `ReplaceTextW`.
    #[value(help = "Show the Find and Replace dialog")]
    Replace,
}

impl Mode {
    /// Returns the name reported as `api:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Find => "find-text-w",
            Mode::Replace => "replace-text-w",
        }
    }
}

/// Options passed to the safe find/replace wrapper.
pub struct FindOptions<'a> {
    /// Which dialog to show.
    pub mode: Mode,
    /// Text placed in the Find box.
    pub search: &'a str,
    /// Text placed in the Replace box.
    pub replace: &'a str,
    /// `FR_DOWN`: search towards the end of the document.
    pub down: bool,
    /// `FR_WHOLEWORD`: match whole words only.
    pub whole_word: bool,
    /// `FR_MATCHCASE`: match case exactly.
    pub match_case: bool,
    /// `FR_HIDEUPDOWN`: hide the direction radio buttons.
    pub hide_up_down: bool,
    /// `FR_HIDEMATCHCASE`: hide the Match Case check box.
    pub hide_match_case: bool,
    /// `FR_HIDEWHOLEWORD`: hide the Whole Word check box.
    pub hide_whole_word: bool,
    /// `FR_NOUPDOWN`: disable the direction radio buttons.
    pub no_up_down: bool,
    /// `FR_NOMATCHCASE`: disable the Match Case check box.
    pub no_match_case: bool,
    /// `FR_NOWHOLEWORD`: disable the Whole Word check box.
    pub no_whole_word: bool,
    /// `FR_SHOWHELP`: show the Help button.
    pub show_help: bool,
    /// `FR_WRAPAROUND`: wrap the search at both ends.
    pub wrap_around: bool,
    /// `FR_SHOWWRAPAROUND`: offer the wrap-around prompt.
    pub show_wrap_around: bool,
    /// `FR_NOWRAPAROUND`: never wrap the search.
    pub no_wrap_around: bool,
    /// `FR_MATCHAWARE`: be aware of character sets.
    pub match_aware: bool,
    /// `FR_MATCHKASHIDA`: match kashida forms.
    pub match_kashida: bool,
    /// `FR_MATCHDIAC`: match diacritical characters.
    pub match_diac: bool,
    /// `FR_RAW`: treat the search text as raw characters.
    pub raw: bool,
    /// Additional `FR_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// `FINDREPLACEW`, the structure behind both dialogs.
#[repr(C)]
struct FindReplaceW {
    cbsize: u32,
    hwndowner: isize,
    hinstance: isize,
    flags: u32,
    lpstrfindwhat: *mut u16,
    lpstrreplacewith: *mut u16,
    wfindwhatlen: u16,
    wreplacewithlen: u16,
    lcustdata: isize,
    lpfnhook: usize,
    lptemplatename: *const u16,
}

/// `MSG`, the structure read by the message loop.
#[repr(C)]
#[derive(Default)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: isize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

/// Result returned after the user closes the find dialog.
#[derive(Debug)]
pub struct FindResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// What the user asked for: `find`, `replace`,
    /// `replace-all`, or `close`.
    pub action: &'static str,
    /// Final content of the Find box.
    pub search: String,
    /// Final content of the Replace box.
    pub replace: String,
    /// Flag word the dialog reported.
    pub flags: u32,
}

impl Report for FindResult {
    fn api(&self) -> &'static str {
        self.api
    }

    fn state(&self) -> State {
        if self.action == "close" {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.search.clone()
    }

    fn info(&self) -> String {
        if self.replace.is_empty() {
            return format!(
                "dialog closed; api={}, action={}, \\\n                 find-what={}",
                self.api, self.action, self.search
            );
        }

        format!(
            "dialog closed; api={}, action={}, \\\n                 find-what={}, replace-with={}",
            self.api, self.action, self.search, self.replace
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let lines = vec![
            ("action", self.action.to_string()),
            ("find-what", self.search.clone()),
            ("replace-with", self.replace.clone()),
            ("down", bit(self.flags, 0x0000_0001)),
            ("wholeword", bit(self.flags, 0x0000_0002)),
            ("matchcase", bit(self.flags, 0x0000_0004)),
            ("findnext", bit(self.flags, 0x0000_0008)),
            ("replace-requested", bit(self.flags, 0x0000_0010)),
            ("replace-all-requested", bit(self.flags, 0x0000_0020)),
            ("wraparound", bit(self.flags, 0x0010_0000)),
            ("flags", format!("0x{:08X}", self.flags)),
        ];

        lines
    }
}

/// Spells one flag bit as `1` or `0`.
fn bit(
    flags: u32,
    mask: u32,
) -> String {
    if flags & mask != 0 { "1" } else { "0" }.to_string()
}

/// Builds the `FR_` flag word from the validated options.
fn build_flags(options: &FindOptions<'_>) -> u32 {
    let mut flags = 0u32;

    if options.down {
        flags |= 0x0000_0001;
    }
    if options.whole_word {
        flags |= 0x0000_0002;
    }
    if options.match_case {
        flags |= 0x0000_0004;
    }
    if options.show_help {
        flags |= 0x0000_0080;
    }
    if options.no_up_down {
        flags |= 0x0000_0400;
    }
    if options.no_match_case {
        flags |= 0x0000_0800;
    }
    if options.no_whole_word {
        flags |= 0x0000_1000;
    }
    if options.hide_up_down {
        flags |= 0x0000_4000;
    }
    if options.hide_match_case {
        flags |= 0x0000_8000;
    }
    if options.hide_whole_word {
        flags |= 0x0001_0000;
    }
    if options.raw {
        flags |= 0x0002_0000;
    }
    if options.show_wrap_around {
        flags |= 0x0004_0000;
    }
    if options.no_wrap_around {
        flags |= 0x0008_0000;
    }
    if options.wrap_around {
        flags |= 0x0010_0000;
    }
    if options.match_aware {
        flags |= 0x8000_0000;
    }
    if options.match_kashida {
        flags |= 0x4000_0000;
    }
    if options.match_diac {
        flags |= 0x2000_0000;
    }

    flags | options.extra_flags
}

/// Creates the message-only window that owns the dialog.
///
/// The find dialogs are modeless, so the process needs a window to
/// receive their notifications while the loop runs.
fn create_owner() -> Result<isize> {
    let class = to_wide("STATIC");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            0,
            0,
            std::ptr::null_mut(),
        )
    };

    if hwnd == 0 {
        return Err(anyhow::anyhow!(
            "cannot create owner window: {}",
            super::os_error_text()
        ));
    }

    Ok(hwnd)
}

/// Copies a nul-terminated UTF-16 buffer into a `String`.
fn read_buffer(
    pointer: *const u16,
    cap: usize,
) -> String {
    super::from_wide_n(pointer, cap)
}

/// Displays the find or replace dialog and runs its message loop.
///
/// The loop ends when the dialog reports `FR_DIALOGTERM`, which
/// happens when the user presses Find Next, Replace, Replace All,
/// Close, or Escape.
pub fn show_find(options: &FindOptions<'_>) -> Result<FindResult> {
    let owner = create_owner()?;
    let result = run_dialog(options, owner);

    unsafe { DestroyWindow(owner) };
    result
}

/// Runs the dialog itself and pumps messages until it terminates.
fn run_dialog(
    options: &FindOptions<'_>,
    owner: isize,
) -> Result<FindResult> {
    let mut search = vec![0u16; BUFFER_UNITS];
    let mut replace = vec![0u16; BUFFER_UNITS];
    fill(&mut search, options.search);
    fill(&mut replace, options.replace);

    let mut request = FindReplaceW {
        cbsize: std::mem::size_of::<FindReplaceW>() as u32,
        hwndowner: owner,
        hinstance: 0,
        flags: build_flags(options),
        lpstrfindwhat: search.as_mut_ptr(),
        lpstrreplacewith: replace.as_mut_ptr(),
        wfindwhatlen: BUFFER_UNITS as u16,
        wreplacewithlen: BUFFER_UNITS as u16,
        lcustdata: 0,
        lpfnhook: 0,
        lptemplatename: std::ptr::null(),
    };

    let dialog = unsafe {
        match options.mode {
            Mode::Find => FindTextW(&mut request),
            Mode::Replace => ReplaceTextW(&mut request),
        }
    };

    if dialog == 0 {
        return match comm_dialog_cancelled() {
            Some(message) => Err(anyhow::anyhow!(message)),
            None => Err(anyhow::anyhow!(
                "find dialog could not be created"
            )),
        };
    }

    let message_name = to_wide(FINDMSGSTRING);
    let find_message =
        unsafe { RegisterWindowMessageW(message_name.as_ptr()) };

    if find_message == 0 {
        return Err(anyhow::anyhow!(
            "RegisterWindowMessageW failed: {}",
            super::os_error_text()
        ));
    }

    let mut final_flags = 0u32;
    let mut terminated = false;

    while !terminated {
        let mut message = Msg::default();
        let posted = unsafe { GetMessageW(&mut message, 0, 0, 0) };

        if posted <= 0 {
            break;
        }

        if message.message == find_message && message.lparam != 0 {
            let source =
                unsafe { &*(message.lparam as *const FindReplaceW) };
            final_flags = source.flags;

            if final_flags & 0x0000_0040 != 0 {
                terminated = true;
                continue;
            }
        }

        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    let search_text = read_buffer(search.as_ptr(), search.len());
    let replace_text = read_buffer(replace.as_ptr(), replace.len());

    let action = if final_flags & 0x0000_0020 != 0 {
        "replace-all"
    } else if final_flags & 0x0000_0010 != 0 {
        "replace"
    } else if final_flags & 0x0000_0008 != 0 {
        "find"
    } else {
        "close"
    };

    Ok(FindResult {
        api: options.mode.as_str(),
        action,
        search: search_text,
        replace: replace_text,
        flags: final_flags,
    })
}

/// Copies `text` into a fixed-size UTF-16 buffer.
fn fill(
    buffer: &mut [u16],
    text: &str,
) {
    let wide = to_wide(text);
    let length = wide.len().min(buffer.len() - 1);
    buffer[..length].copy_from_slice(&wide[..length]);
}
