use anyhow::Result;
use clap::ValueEnum;

use super::message::button_label;
use super::{Report, State, hresult_text, to_wide};

#[link(name = "user32")]
unsafe extern "system" {
    fn LoadImageW(
        hinst: isize,
        lpszname: *const u16,
        utype: u32,
        cxdesired: i32,
        cydesired: i32,
        fuflags: u32,
    ) -> isize;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn TaskDialog(
        hwndowner: isize,
        hinstance: isize,
        pszwindowtitle: *const u16,
        pszmaininstruction: *const u16,
        pszcontent: *const u16,
        dwcommonbuttons: i32,
        pszicon: *const u16,
        pnbutton: *mut i32,
    ) -> i32;

    fn TaskDialogIndirect(
        ptaskconfig: *const TaskDialogConfig,
        pnbutton: *mut i32,
        pnradiobutton: *mut i32,
        pfverificationflagchecked: *mut i32,
    ) -> i32;
}

/// Windows task-dialog entry point to invoke.
///
/// `task` calls the simple `TaskDialog` function; `indirect` calls
/// `TaskDialogIndirect`, which additionally supports custom buttons,
/// radio buttons, a verification checkbox, expanded information, a
/// footer, a progress bar, and an explicit width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Api {
    /// Call `TaskDialog`.
    #[value(
        name = "task",
        help = "Simple task dialog with common buttons only"
    )]
    Task,

    /// Call `TaskDialogIndirect`.
    #[value(
        name = "indirect",
        help = "Full task dialog configured by a structure"
    )]
    Indirect,
}

impl Api {
    /// Returns the name reported as `api:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            Api::Task => "task",
            Api::Indirect => "task-indirect",
        }
    }
}

/// Common button set offered by both task-dialog APIs.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum CommonButtons {
    /// No common button at all.
    #[value(help = "No common button")]
    #[default]
    None,

    /// One OK button (`TDCBF_OK_BUTTON`).
    #[value(help = "One button: OK")]
    Ok,

    /// One Cancel button (`TDCBF_CANCEL_BUTTON`).
    #[value(help = "One button: Cancel")]
    Cancel,

    /// OK and Cancel (`TDCBF_OK_BUTTON | TDCBF_CANCEL_BUTTON`).
    #[value(help = "Two buttons: OK and Cancel")]
    OkCancel,

    /// Yes and No (`TDCBF_YES_BUTTON | TDCBF_NO_BUTTON`).
    #[value(help = "Two buttons: Yes and No")]
    YesNo,

    /// Yes, No, and Cancel.
    #[value(help = "Three buttons: Yes, No, and Cancel")]
    YesNoCancel,

    /// Retry and Cancel.
    #[value(help = "Two buttons: Retry and Cancel")]
    RetryCancel,

    /// One Close button (`TDCBF_CLOSE_BUTTON`).
    #[value(help = "One button: Close")]
    Close,

    /// Cancel and Close.
    #[value(help = "Two buttons: Cancel and Close")]
    CancelClose,
}

impl CommonButtons {
    /// Returns the `TDCBF_` bit combination.
    fn bits(self) -> i32 {
        match self {
            CommonButtons::None => 0,
            CommonButtons::Ok => 0x0001,
            CommonButtons::Cancel => 0x0008,
            CommonButtons::OkCancel => 0x0001 | 0x0008,
            CommonButtons::YesNo => 0x0002 | 0x0004,
            CommonButtons::YesNoCancel => 0x0002 | 0x0004 | 0x0008,
            CommonButtons::RetryCancel => 0x0010 | 0x0008,
            CommonButtons::Close => 0x0020,
            CommonButtons::CancelClose => 0x0008 | 0x0020,
        }
    }
}

/// A button shown by a task dialog.
///
/// `commctrl.h` packs this structure, so the id and the text
/// pointer sit directly next to each other with no padding.
#[repr(C, packed(1))]
struct TaskDialogButton {
    nbuttonid: i32,
    pszbuttontext: *const u16,
}

/// `TASKDIALOGCONFIG`, the structure behind
/// `TaskDialogIndirect`.
///
/// The SDK packs the whole structure (`pshpack1.h`), so no member
/// is padded; a plain `repr(C)` layout would put every pointer at
/// the wrong offset. The two icon members are C unions of `HICON`
/// and `PCWSTR`, which a single pointer-sized field reproduces.
#[repr(C, packed(1))]
struct TaskDialogConfig {
    cbsize: u32,
    hwndparent: isize,
    hinstance: isize,
    dwflags: u32,
    dwcommonbuttons: i32,
    pszwindowtitle: *const u16,
    mainicon: usize,
    pszmaininstruction: *const u16,
    pszcontent: *const u16,
    cbuttons: u32,
    pbuttons: *const TaskDialogButton,
    ndefaultbutton: i32,
    cradiobuttons: u32,
    pradiobuttons: *const TaskDialogButton,
    ndefaultradiobutton: i32,
    pszverificationtext: *const u16,
    pszexpandedinformation: *const u16,
    pszexpandedcontroltext: *const u16,
    pszcollapsedcontroltext: *const u16,
    footericon: usize,
    pszfooter: *const u16,
    pfcallback: usize,
    lpcallbackdata: isize,
    cxwidth: u32,
}

/// Options passed to the safe task-dialog wrapper.
pub struct TaskOptions<'a> {
    /// Caption shown in the dialog title bar.
    pub title: Option<&'a str>,
    /// Main instruction shown in bold above the content.
    pub main: Option<&'a str>,
    /// Body text shown below the main instruction.
    pub content: Option<&'a str>,
    /// Common button set.
    pub common_buttons: CommonButtons,
    /// Main icon: `none`, `warning`, `error`, `information`,
    /// `shield`, or a path to an `.ico` file.
    pub icon: &'a str,
    /// Footer icon in the same spelling as `icon`.
    pub footer_icon: Option<&'a str>,
    /// Custom buttons as `(text, id)` pairs.
    pub custom_buttons: &'a [(String, i32)],
    /// Render custom buttons as command links.
    pub command_links: bool,
    /// Render custom buttons as command links without icons.
    pub command_links_no_icon: bool,
    /// Button that receives focus; zero keeps the first one.
    pub default_button: i32,
    /// Radio buttons as `(text, id)` pairs.
    pub radio_buttons: &'a [(String, i32)],
    /// Radio button that is selected initially.
    pub default_radio: i32,
    /// Text of the verification checkbox.
    pub verify_text: Option<&'a str>,
    /// Start with the verification checkbox checked.
    pub verify_checked: bool,
    /// Text shown when the expanded area is open.
    pub expanded_info: Option<&'a str>,
    /// Label of the button that expands the dialog.
    pub expanded_control: Option<&'a str>,
    /// Label of the button that collapses the dialog.
    pub collapsed_control: Option<&'a str>,
    /// Start the dialog in the expanded state.
    pub expanded_by_default: bool,
    /// Footer text shown at the bottom of the dialog.
    pub footer: Option<&'a str>,
    /// Width of the client area in dialog units; zero is automatic.
    pub width: u32,
    /// Allow Escape and the close button to cancel.
    pub allow_cancel: bool,
    /// Interpret `https://` style text in the content as links.
    pub enable_hyperlinks: bool,
    /// Position the dialog relative to its owner.
    pub position_relative: bool,
    /// Use right-to-left layout.
    pub rtl: bool,
    /// Do not preselect any radio button.
    pub no_default_radio: bool,
    /// Allow the dialog to be minimized.
    pub can_be_minimized: bool,
    /// Do not call `SetForegroundWindow` when opening.
    pub no_set_foreground: bool,
    /// Size the dialog to its content.
    pub size_to_content: bool,
    /// Show a determinate progress bar.
    pub show_progress_bar: bool,
    /// Show an indeterminate marquee progress bar.
    pub show_marquee_progress_bar: bool,
    /// Send timer notifications to a callback.
    pub callback_timer: bool,
    /// Windows entry point.
    pub api: Api,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Additional `TDF_` style bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// Result returned after the user closes a task dialog.
#[derive(Debug)]
pub struct TaskResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// Native button ID returned by Windows.
    pub button_id: i32,
    /// Button text: custom text when given, otherwise the standard
    /// name for the ID.
    pub button: String,
    /// Radio button ID, when the dialog shows radio buttons.
    pub radio_id: Option<i32>,
    /// Verification checkbox state, when a checkbox is shown.
    pub verify_checked: Option<bool>,
}

impl Report for TaskResult {
    fn api(&self) -> &'static str {
        self.api
    }

    fn state(&self) -> State {
        if self.button_id == 2 {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.button.clone()
    }

    fn info(&self) -> String {
        format!(
            "dialog closed; api={}, button={}",
            self.api, self.button
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let mut lines = vec![
            ("button", self.button_id.to_string()),
            ("label", self.button.clone()),
        ];

        if let Some(radio_id) = self.radio_id {
            lines.push(("radio", radio_id.to_string()));
        }

        if let Some(checked) = self.verify_checked {
            lines.push((
                "verify",
                if checked { "checked" } else { "unchecked" }
                    .to_string(),
            ));
        }

        lines
    }
}

/// Resolves an icon specification into a dialog icon field.
///
/// The returned flag reports whether the value is a real `HICON`
/// (loaded from a file) instead of a `MAKEINTRESOURCE` id, which
/// decides whether `TDF_USE_HICON_*` has to be set.
fn resolve_icon(spec: &str) -> Result<(usize, bool)> {
    const IMAGE_ICON: u32 = 1;
    const LR_LOADFROMFILE: u32 = 0x0000_0010;
    const LR_DEFAULTSIZE: u32 = 0x0000_0040;

    let resource = match spec {
        "none" => return Ok((0, false)),
        "warning" => 0xFFFFu16,
        "error" => 0xFFFEu16,
        "information" | "info" => 0xFFFDu16,
        "shield" => 0xFFFCu16,
        other => {
            let path = to_wide(other);
            let handle = unsafe {
                LoadImageW(
                    0,
                    path.as_ptr(),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_LOADFROMFILE | LR_DEFAULTSIZE,
                )
            };

            if handle == 0 {
                return Err(anyhow::anyhow!(
                    "cannot load icon '{}': {}",
                    other,
                    super::os_error_text()
                ));
            }

            return Ok((handle as usize, true));
        }
    };

    Ok((resource as usize, false))
}

/// Reports which advanced option is unusable with `--api task`.
///
/// The simple `TaskDialog` function only accepts the title, the two
/// text fields, the common buttons, a resource icon, and the owner;
/// anything else requires `TaskDialogIndirect`.
fn advanced_option(
    options: &TaskOptions<'_>
) -> Option<&'static str> {
    if !options.footer_icon.is_none() {
        return Some("--footer-icon");
    }
    if !options.custom_buttons.is_empty() {
        return Some("--custom-button");
    }
    if options.command_links {
        return Some("--command-links");
    }
    if options.command_links_no_icon {
        return Some("--command-links-no-icon");
    }
    if options.default_button != 0 {
        return Some("--default-button");
    }
    if !options.radio_buttons.is_empty() {
        return Some("--radio");
    }
    if options.default_radio != 0 {
        return Some("--default-radio");
    }
    if options.verify_text.is_some() {
        return Some("--verify");
    }
    if options.verify_checked {
        return Some("--verify-checked");
    }
    if options.expanded_info.is_some() {
        return Some("--expanded-info");
    }
    if options.expanded_control.is_some() {
        return Some("--expanded-control");
    }
    if options.collapsed_control.is_some() {
        return Some("--collapsed-control");
    }
    if options.expanded_by_default {
        return Some("--expanded-by-default");
    }
    if options.footer.is_some() {
        return Some("--footer");
    }
    if options.width != 0 {
        return Some("--width");
    }
    if options.allow_cancel {
        return Some("--allow-cancel");
    }
    if options.enable_hyperlinks {
        return Some("--enable-hyperlinks");
    }
    if options.position_relative {
        return Some("--position-relative");
    }
    if options.rtl {
        return Some("--rtl");
    }
    if options.no_default_radio {
        return Some("--no-default-radio");
    }
    if options.can_be_minimized {
        return Some("--can-be-minimized");
    }
    if options.no_set_foreground {
        return Some("--no-set-foreground");
    }
    if options.size_to_content {
        return Some("--size-to-content");
    }
    if options.show_progress_bar {
        return Some("--show-progress-bar");
    }
    if options.show_marquee_progress_bar {
        return Some("--marquee-progress-bar");
    }
    if options.callback_timer {
        return Some("--callback-timer");
    }

    None
}

/// Builds the `TDF_` flag word from the validated options.
fn build_flags(
    options: &TaskOptions<'_>,
    main_is_hicon: bool,
    footer_is_hicon: bool,
) -> u32 {
    let mut flags = 0u32;

    if main_is_hicon {
        flags |= 0x0002;
    }
    if footer_is_hicon {
        flags |= 0x0004;
    }
    if options.allow_cancel {
        flags |= 0x0008;
    }
    if options.command_links {
        flags |= 0x0010;
    }
    if options.command_links_no_icon {
        flags |= 0x0020;
    }
    if options.expanded_by_default {
        flags |= 0x0080;
    }
    if options.verify_checked {
        flags |= 0x0100;
    }
    if options.show_progress_bar {
        flags |= 0x0200;
    }
    if options.show_marquee_progress_bar {
        flags |= 0x0400;
    }
    if options.callback_timer {
        flags |= 0x0800;
    }
    if options.position_relative {
        flags |= 0x1000;
    }
    if options.rtl {
        flags |= 0x2000;
    }
    if options.no_default_radio {
        flags |= 0x4000;
    }
    if options.can_be_minimized {
        flags |= 0x8000;
    }
    if options.no_set_foreground {
        flags |= 0x0001_0000;
    }
    if options.size_to_content {
        flags |= 0x0100_0000;
    }

    flags | options.extra_flags
}

/// Looks the button text up for a returned id.
///
/// Custom buttons win over the standard names so a user-supplied
/// label is reported verbatim.
fn button_text(
    options: &TaskOptions<'_>,
    button_id: i32,
) -> String {
    if let Some((text, _)) = options
        .custom_buttons
        .iter()
        .find(|(_, id)| *id == button_id)
    {
        return text.clone();
    }

    button_label(button_id).to_string()
}

/// Display a native Windows task dialog using validated options.
pub fn show_task(options: &TaskOptions<'_>) -> Result<TaskResult> {
    let title = options.title.map(to_wide);
    let main = options.main.map(to_wide);
    let content = options.content.map(to_wide);
    let (main_icon, main_is_hicon) = resolve_icon(options.icon)?;

    if options.api == Api::Task {
        if let Some(option) = advanced_option(options) {
            return Err(anyhow::anyhow!(
                "{option} requires --api indirect"
            ));
        }
        if main_is_hicon {
            return Err(anyhow::anyhow!(
                "a file icon requires --api indirect"
            ));
        }
    }

    let mut button_id = 0i32;

    if options.api == Api::Task {
        let icon_pointer = main_icon as *const u16;
        let hr = unsafe {
            TaskDialog(
                options.owner,
                0,
                pointer_or(title.as_ref()),
                pointer_or(main.as_ref()),
                pointer_or(content.as_ref()),
                options.common_buttons.bits(),
                icon_pointer,
                &mut button_id,
            )
        };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "TaskDialog failed: {}",
                hresult_text(hr)
            ));
        }

        return Ok(TaskResult {
            api: options.api.as_str(),
            button_id,
            button: button_text(options, button_id),
            radio_id: None,
            verify_checked: None,
        });
    }

    let footer_icon = match options.footer_icon {
        Some(spec) => Some(resolve_icon(spec)?),
        None => None,
    };
    let footer_icon_value = footer_icon.map(|(value, _)| value);
    let footer_is_hicon = footer_icon
        .map(|(_, flag)| flag)
        .unwrap_or(false);

    let custom_texts: Vec<Vec<u16>> = options
        .custom_buttons
        .iter()
        .map(|(text, _)| to_wide(text))
        .collect();
    let custom_buttons: Vec<TaskDialogButton> = options
        .custom_buttons
        .iter()
        .enumerate()
        .map(|(index, (_, id))| TaskDialogButton {
            nbuttonid: *id,
            pszbuttontext: custom_texts[index].as_ptr(),
        })
        .collect();

    let radio_texts: Vec<Vec<u16>> = options
        .radio_buttons
        .iter()
        .map(|(text, _)| to_wide(text))
        .collect();
    let radio_buttons: Vec<TaskDialogButton> = options
        .radio_buttons
        .iter()
        .enumerate()
        .map(|(index, (_, id))| TaskDialogButton {
            nbuttonid: *id,
            pszbuttontext: radio_texts[index].as_ptr(),
        })
        .collect();

    let verify_text = options.verify_text.map(to_wide);
    let expanded_info = options.expanded_info.map(to_wide);
    let expanded_control = options.expanded_control.map(to_wide);
    let collapsed_control = options.collapsed_control.map(to_wide);
    let footer_text = options.footer.map(to_wide);

    let flags = build_flags(options, main_is_hicon, footer_is_hicon);

    let config = TaskDialogConfig {
        cbsize: std::mem::size_of::<TaskDialogConfig>() as u32,
        hwndparent: options.owner,
        hinstance: 0,
        dwflags: flags,
        dwcommonbuttons: options.common_buttons.bits(),
        pszwindowtitle: pointer_or(title.as_ref()),
        mainicon: main_icon,
        pszmaininstruction: pointer_or(main.as_ref()),
        pszcontent: pointer_or(content.as_ref()),
        cbuttons: custom_buttons.len() as u32,
        pbuttons: custom_buttons.as_ptr(),
        ndefaultbutton: options.default_button,
        cradiobuttons: radio_buttons.len() as u32,
        pradiobuttons: radio_buttons.as_ptr(),
        ndefaultradiobutton: options.default_radio,
        pszverificationtext: pointer_or(verify_text.as_ref()),
        pszexpandedinformation: pointer_or(expanded_info.as_ref()),
        pszexpandedcontroltext: pointer_or(
            expanded_control.as_ref(),
        ),
        pszcollapsedcontroltext: pointer_or(
            collapsed_control.as_ref(),
        ),
        footericon: footer_icon_value.unwrap_or(0),
        pszfooter: pointer_or(footer_text.as_ref()),
        pfcallback: 0,
        lpcallbackdata: 0,
        cxwidth: options.width,
    };

    let mut radio_id = 0i32;
    let mut verify_checked = 0i32;
    let hr = unsafe {
        TaskDialogIndirect(
            &config,
            &mut button_id,
            &mut radio_id,
            &mut verify_checked,
        )
    };

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "TaskDialogIndirect failed: {}",
            hresult_text(hr)
        ));
    }

    Ok(TaskResult {
        api: options.api.as_str(),
        button_id,
        button: button_text(options, button_id),
        radio_id: if options.radio_buttons.is_empty() {
            None
        } else {
            Some(radio_id)
        },
        verify_checked: if options.verify_text.is_some() {
            Some(verify_checked != 0)
        } else {
            None
        },
    })
}

/// Returns a null pointer for `None`, otherwise the buffer start.
fn pointer_or(buffer: Option<&Vec<u16>>) -> *const u16 {
    match buffer {
        Some(buffer) => buffer.as_ptr(),
        None => std::ptr::null(),
    }
}
