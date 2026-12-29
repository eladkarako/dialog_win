use anyhow::Result;
use clap::ValueEnum;

use super::{Report, State, os_error_text, to_wide};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpmodulename: *const u16) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwndowner: isize,
        lptext: *const u16,
        lpcaption: *const u16,
        utype: u32,
    ) -> i32;

    fn MessageBoxExW(
        hwndowner: isize,
        lptext: *const u16,
        lpcaption: *const u16,
        utype: u32,
        wlanguageid: u16,
    ) -> i32;

    fn MessageBoxIndirectW(lppmb: *const MsgBoxParamsW) -> i32;
}

/// Windows message-box entry point to invoke.
///
/// These are all wide-character APIs. `ExW` adds a language identifier;
/// `IndirectW` takes a `MSGBOXPARAMSW` structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Api {
    /// Call `MessageBoxW`.
    #[value(
        name = "w",
        help = "Standard wide-character message box"
    )]
    W,

    /// Call `MessageBoxExW`.
    #[value(
        name = "ex-w",
        help = "Message box with a language identifier"
    )]
    ExW,

    /// Call `MessageBoxIndirectW`.
    #[value(
        name = "indirect-w",
        help = "Message box configured by a parameter structure"
    )]
    IndirectW,
}

impl Api {
    /// Returns the name reported as `api:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            Api::W => "message-w",
            Api::ExW => "message-ex-w",
            Api::IndirectW => "message-indirect-w",
        }
    }
}

/// Predefined Windows message-box button combination.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Buttons {
    /// Show an OK button.
    #[value(help = "One button: OK")]
    Ok,

    /// Show OK and Cancel buttons.
    #[value(help = "Two buttons: OK and Cancel")]
    OkCancel,

    /// Show Abort, Retry, and Ignore buttons.
    #[value(help = "Three buttons: Abort, Retry, and Ignore")]
    AbortRetryIgnore,

    /// Show Yes, No, and Cancel buttons.
    #[value(help = "Three buttons: Yes, No, and Cancel")]
    YesNoCancel,

    /// Show Yes and No buttons.
    #[value(help = "Two buttons: Yes and No")]
    YesNo,

    /// Show Retry and Cancel buttons.
    #[value(help = "Two buttons: Retry and Cancel")]
    RetryCancel,

    /// Show Cancel, Try Again, and Continue buttons.
    #[value(help = "Three buttons: Cancel, Try Again, and Continue")]
    CancelTryContinue,
}

/// Optional standard message-box icon.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Icon {
    /// Do not request a standard icon.
    #[value(help = "No standard icon")]
    None,

    /// Show the information icon.
    #[value(help = "Information icon")]
    Information,

    /// Show the warning icon.
    #[value(help = "Warning icon")]
    Warning,

    /// Show the error icon.
    #[value(help = "Error icon")]
    Error,

    /// Show the question icon.
    #[value(help = "Question icon")]
    Question,
}

/// Default button number, starting at one.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum DefaultButton {
    /// Make the first button the default.
    #[value(help = "First button")]
    One,

    /// Make the second button the default.
    #[value(help = "Second button; requires at least two buttons")]
    Two,

    /// Make the third button the default.
    #[value(help = "Third button; requires at least three buttons")]
    Three,

    /// Make the fourth button the default.
    #[value(help = "Fourth button; requires four buttons")]
    Four,
}

/// Options passed to the safe message-box wrapper.
///
/// The wrapper validates option combinations and handles UTF-16
/// conversion, the raw FFI call, and API failure reporting.
pub struct MessageOptions<'a> {
    /// Caption shown in the dialog title bar.
    pub title: &'a str,
    /// Text shown in the dialog.
    pub text: &'a str,
    /// Predefined button set.
    pub buttons: Buttons,
    /// Standard icon choice.
    pub icon: Icon,
    /// Default button selection.
    pub default_button: DefaultButton,
    /// Enable right-to-left reading order.
    pub rtl: bool,
    /// Right-align message text.
    pub right_align: bool,
    /// Request topmost display.
    pub topmost: bool,
    /// Add the Help button (`MB_HELP`).
    pub help_button: bool,
    /// Bring the dialog to the foreground (`MB_SETFOREGROUND`).
    pub set_foreground: bool,
    /// Restrict to the default desktop (`MB_DEFAULT_DESKTOP_ONLY`).
    pub default_desktop_only: bool,
    /// Disable all owner-window buttons (`MB_TASKMODAL`).
    pub task_modal: bool,
    /// Make the dialog system-modal (`MB_SYSTEMMODAL`).
    pub system_modal: bool,
    /// Do not set the focus (`MB_NOFOCUS`).
    pub no_focus: bool,
    /// Use service notification style (`MB_SERVICE_NOTIFICATION`).
    pub service_notification: bool,
    /// Windows API entry point.
    pub api: Api,
    /// Optional language ID for the extended or indirect API.
    pub language_id: Option<u16>,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Resource name of a custom icon for `indirect-w`
    /// (`MB_USERICON`).
    pub user_icon: Option<&'a str>,
    /// Context help identifier recorded by `indirect-w`.
    pub context_id: u32,
    /// Additional `MB_` style bits OR-ed into the style.
    pub extra_flags: u32,
}

/// Result returned after the user closes the message box.
///
/// `button_id` is the native Windows return value; `button` is its
/// human-readable equivalent.
#[derive(Debug)]
pub struct MessageResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// Native button ID returned by Windows.
    pub button_id: i32,
    /// Human-readable button name.
    pub button: &'static str,
}

impl Report for MessageResult {
    fn api(&self) -> &'static str {
        self.api
    }

    fn state(&self) -> State {
        if self.button_id == IDCANCEL {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.button.to_string()
    }

    fn info(&self) -> String {
        format!(
            "dialog closed; api={}, button={}",
            self.api, self.button
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        vec![
            ("button", self.button_id.to_string()),
            ("label", self.button.to_string()),
        ]
    }
}

/// `IDCANCEL`: returned for the Cancel button or a dismissed dialog.
const IDCANCEL: i32 = 2;

/// `MSGBOXPARAMSW`, the structure behind `MessageBoxIndirectW`.
#[repr(C)]
struct MsgBoxParamsW {
    cbsize: u32,
    hwndowner: isize,
    hinstance: isize,
    lptext: *const u16,
    lpcaption: *const u16,
    dwstyle: u32,
    lpzicon: *const u16,
    dwcontexthelpid: usize,
    lpfnmsgboxcallback: usize,
    dwlanguageid: u32,
}

/// Maps a native button ID to its display name.
///
/// The IDs are shared by the message box and the task dialog, so the
/// mapping lives here and both dialogs report the same names.
///
/// Unknown IDs are reported as `unknown` so no return value is ever
/// silently dropped.
pub fn button_label(button_id: i32) -> &'static str {
    match button_id {
        1 => "OK",
        2 => "Cancel",
        3 => "Abort",
        4 => "Retry",
        5 => "Ignore",
        6 => "Yes",
        7 => "No",
        8 => "Close",
        9 => "Help",
        10 => "TryAgain",
        11 => "Continue",
        32000 => "Timeout",
        _ => "unknown",
    }
}

/// Builds the `MB_` style from the validated options.
fn build_style(options: &MessageOptions<'_>) -> u32 {
    let buttons = match options.buttons {
        Buttons::Ok => 0x0000_0000,
        Buttons::OkCancel => 0x0000_0001,
        Buttons::AbortRetryIgnore => 0x0000_0002,
        Buttons::YesNoCancel => 0x0000_0003,
        Buttons::YesNo => 0x0000_0004,
        Buttons::RetryCancel => 0x0000_0005,
        Buttons::CancelTryContinue => 0x0000_0006,
    };

    let icon = match options.icon {
        Icon::None => 0x0000_0000,
        Icon::Information => 0x0000_0040,
        Icon::Warning => 0x0000_0030,
        Icon::Error => 0x0000_0010,
        Icon::Question => 0x0000_0020,
    };

    let default_button = match options.default_button {
        DefaultButton::One => 0x0000_0000,
        DefaultButton::Two => 0x0000_0100,
        DefaultButton::Three => 0x0000_0200,
        DefaultButton::Four => 0x0000_0300,
    };

    let mut style = buttons | icon | default_button;

    if options.rtl {
        style |= 0x0010_0000;
    }
    if options.right_align {
        style |= 0x0008_0000;
    }
    if options.topmost {
        style |= 0x0004_0000;
    }
    if options.help_button {
        style |= 0x0000_4000;
    }
    if options.set_foreground {
        style |= 0x0001_0000;
    }
    if options.default_desktop_only {
        style |= 0x0002_0000;
    }
    if options.task_modal {
        style |= 0x0000_2000;
    }
    if options.system_modal {
        style |= 0x0000_1000;
    }
    if options.no_focus {
        style |= 0x0000_8000;
    }
    if options.service_notification {
        style |= 0x0020_0000;
    }

    style | options.extra_flags
}

/// Display a native Windows message box using validated options.
///
/// Converts the supplied strings to nul-terminated UTF-16, calls the
/// selected API, and returns an error if the API reports failure. The
/// raw FFI declarations and unsafe calls are kept inside this module.
pub fn show_message(
    options: &MessageOptions<'_>
) -> Result<MessageResult> {
    let text = to_wide(options.text);
    let title = to_wide(options.title);
    let style = build_style(options);
    let owner = options.owner;

    if options.language_id.is_some() && options.api == Api::W {
        return Err(anyhow::anyhow!(
            "--language-id is only valid with \
             --api ex-w or --api indirect-w"
        ));
    }

    let button_id = unsafe {
        match options.api {
            Api::W => MessageBoxW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                style,
            ),
            Api::ExW => MessageBoxExW(
                owner,
                text.as_ptr(),
                title.as_ptr(),
                style,
                options.language_id.unwrap_or(0),
            ),
            Api::IndirectW => {
                let user_icon = options.user_icon.map(to_wide);
                let mut style = style;

                if options.user_icon.is_some() {
                    style |= 0x0000_0080;
                }

                let params = MsgBoxParamsW {
                    cbsize: std::mem::size_of::<MsgBoxParamsW>()
                        as u32,
                    hwndowner: owner,
                    hinstance: GetModuleHandleW(std::ptr::null()),
                    lptext: text.as_ptr(),
                    lpcaption: title.as_ptr(),
                    dwstyle: style,
                    lpzicon: user_icon
                        .as_ref()
                        .map(|buffer| buffer.as_ptr())
                        .unwrap_or(std::ptr::null()),
                    dwcontexthelpid: options.context_id as usize,
                    lpfnmsgboxcallback: 0,
                    dwlanguageid: options.language_id.unwrap_or(0)
                        as u32,
                };

                MessageBoxIndirectW(&params)
            }
        }
    };

    if button_id == 0 {
        return Err(anyhow::anyhow!(
            "message box failed: {}",
            os_error_text()
        ));
    }

    Ok(MessageResult {
        api: options.api.as_str(),
        button_id,
        button: button_label(button_id),
    })
}
