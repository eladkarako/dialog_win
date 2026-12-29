use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;

use super::{Report, State, to_wide};

#[link(name = "comctl32")]
unsafe extern "system" {
    fn PropertySheetW(psph: *const PropsheetHeaderW) -> isize;
}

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

    fn DestroyIcon(hicon: isize) -> i32;

    fn DeleteObject(ho: isize) -> i32;

    fn GetMessageW(
        lpmsg: *mut Msg,
        hwnd: isize,
        wmin: u32,
        wmax: u32,
    ) -> i32;

    fn TranslateMessage(lpmsg: *const Msg) -> i32;

    fn DispatchMessageW(lpmsg: *const Msg) -> isize;
}

/// `PSH_PROPSHEETPAGE`: `ppsp` points at page structures.
const PSH_PROPSHEETPAGE: u32 = 0x0000_0008;

/// `PSCB_DESTROY`: the sheet window is going away.
const PSCB_DESTROY: u32 = 2;

/// Set once the modeless sheet has closed.
static SHEET_CLOSED: AtomicBool = AtomicBool::new(false);

/// One page of the sheet, parsed from a `--page` value.
#[derive(Clone, Debug)]
pub struct PageSpec {
    /// Text of the tab.
    pub title: String,
    /// Text shown on the page body.
    pub body: String,
    /// Wizard header title, when the sheet uses headers.
    pub header_title: Option<String>,
    /// Wizard header subtitle.
    pub header_sub_title: Option<String>,
}

impl PageSpec {
    /// Parses `title|body|header-title|header-subtitle`.
    ///
    /// Missing parts fall back to the previous one, so a plain
    /// `--page "General"` becomes a tab and a body with the same
    /// text.
    pub fn parse(text: &str) -> PageSpec {
        let mut parts = text.split('|');
        let title = parts.next().unwrap_or("").trim();
        let body = parts.next().map(str::trim);
        let header_title = parts.next().map(str::trim);
        let header_sub_title = parts.next().map(str::trim);

        let body = match body {
            Some(value) if !value.is_empty() => value,
            _ => title,
        };

        PageSpec {
            title: title.to_string(),
            body: body.to_string(),
            header_title: header_title
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            header_sub_title: header_sub_title
                .filter(|value| !value.is_empty())
                .map(str::to_string),
        }
    }
}

/// Options passed to the safe property-sheet wrapper.
pub struct SheetOptions {
    /// Caption shown in the sheet title bar.
    pub title: Option<String>,
    /// Pages of the sheet, in tab order.
    pub pages: Vec<PageSpec>,
    /// Index of the page the sheet starts on.
    pub start_page: u32,
    /// `PSH_PROPTITLE`: show the caption as a property title.
    pub prop_title: bool,
    /// Path of an `.ico` file shown as the sheet icon.
    pub icon: Option<String>,
    /// Path of a `.bmp` used as the wizard watermark.
    pub watermark: Option<String>,
    /// Path of a `.bmp` used as the wizard header.
    pub header: Option<String>,
    /// `PSH_STRETCHWATERMARK`: stretch the watermark.
    pub stretch_watermark: bool,
    /// `PSH_NOAPPLYNOW`: hide the Apply button.
    pub no_apply_now: bool,
    /// `PSH_HASHELP`: show the Help button.
    pub has_help: bool,
    /// `PSH_MODELESS`: open the sheet without blocking.
    pub modeless: bool,
    /// `PSH_RTLREADING`: right-to-left layout.
    pub rtl_reading: bool,
    /// `PSH_WIZARD`: wizard layout instead of tabs.
    pub wizard: bool,
    /// `PSH_WIZARD97`: the older two-band wizard layout.
    pub wizard97: bool,
    /// `PSH_WIZARD_LITE`: wizard without the watermark band.
    pub wizard_lite: bool,
    /// `PSH_AEROWIZARD`: the Aero wizard layout.
    pub aero_wizard: bool,
    /// `PSH_WIZARDHASFINISH`: the wizard has a Finish button.
    pub wizard_has_finish: bool,
    /// `PSH_WIZARDCONTEXTHELP`: show the question-mark button.
    pub wizard_context_help: bool,
    /// `PSH_NOCONTEXTHELP`: hide the question-mark button.
    pub no_context_help: bool,
    /// `PSH_NOMARGIN`: let pages fill the sheet.
    pub no_margin: bool,
    /// `PSH_RESIZABLE`: allow the sheet to be resized.
    pub resizable: bool,
    /// `PSP_HASHELP` for every page.
    pub page_has_help: bool,
    /// `PSP_HIDEHEADER` for every page.
    pub page_hide_header: bool,
    /// `PSP_RTLREADING` for every page.
    pub page_rtl: bool,
    /// Optional owner window handle (decimal or `0x`).
    pub owner: isize,
    /// Additional `PSH_` bits OR-ed into the header flags.
    pub extra_flags: u32,
    /// Additional `PSP_` bits OR-ed into every page flag.
    pub extra_page_flags: u32,
}

/// Result returned after the sheet closes.
#[derive(Debug)]
pub struct SheetResult {
    /// Raw identifier Windows returned.
    pub button: i32,
    /// `ok`, `cancel`, `apply`, `finish`, `close`, or
    /// `button-<id>` for anything else.
    pub action: &'static str,
    /// Number of pages the sheet showed.
    pub pages: usize,
    /// Caption of the sheet.
    pub title: String,
    /// `true` when the sheet was opened modeless.
    pub modeless: bool,
}

impl Report for SheetResult {
    fn api(&self) -> &'static str {
        "property-sheet-w"
    }

    fn state(&self) -> State {
        match self.action {
            "ok" | "apply" | "finish" => State::Ok,
            _ => State::Cancel,
        }
    }

    fn value(&self) -> String {
        self.action.to_string()
    }

    fn info(&self) -> String {
        format!(
            "dialog closed; api=property-sheet-w, action={}, \
             pages={}",
            self.action, self.pages
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        vec![
            ("action", self.action.to_string()),
            ("button", self.button.to_string()),
            ("pages", self.pages.to_string()),
            ("title", self.title.clone()),
            (
                "modeless",
                if self.modeless { "1" } else { "0" }.to_string(),
            ),
        ]
    }
}

/// `DLGITEMTEMPLATE` plus its strings, packed as UTF-16 units.
type Template = Vec<u16>;

/// Appends a 32-bit value as two UTF-16 units.
fn push_u32(
    units: &mut Template,
    value: u32,
) {
    units.push((value & 0xFFFF) as u16);
    units.push((value >> 16) as u16);
}

/// Appends a 16-bit value.
fn push_u16(
    units: &mut Template,
    value: u16,
) {
    units.push(value);
}

/// Appends a nul-terminated wide string.
fn push_str(
    units: &mut Template,
    text: &str,
) {
    for unit in text.encode_utf16() {
        units.push(unit);
    }
    units.push(0);
}

/// Builds an in-memory dialog template for one page.
///
/// The template holds a single read-only static control with the
/// page body, which is all a demo sheet needs; the property sheet
/// itself supplies the buttons and the tab strip.
fn page_template(body: &str) -> Template {
    let mut units = Template::new();

    // DLGTEMPLATE: WS_CHILD | WS_VISIBLE | DS_SETFONT
    push_u32(&mut units, 0x5000_0040);
    push_u32(&mut units, 0);
    push_u16(&mut units, 1); // one control
    push_u16(&mut units, 0); // x
    push_u16(&mut units, 0); // y
    push_u16(&mut units, 200); // cx
    push_u16(&mut units, 100); // cy
    push_u16(&mut units, 0); // no menu
    push_u16(&mut units, 0); // default window class
    push_u16(&mut units, 0); // empty dialog title
    push_u16(&mut units, 8); // point size
    push_u16(&mut units, 400); // weight
    // italic = 0, charset = DEFAULT_CHARSET (1)
    push_u16(&mut units, 0x0100);
    push_str(&mut units, "MS Shell Dlg");

    // The first control must start on a DWORD boundary; with the
    // empty title and this type face the offset lands on 56.
    debug_assert!(units.len() % 2 == 0);

    // DLGITEMTEMPLATE: WS_CHILD | WS_VISIBLE, SS_LEFT
    push_u32(&mut units, 0x5000_0000);
    push_u32(&mut units, 0);
    push_u16(&mut units, 7); // x
    push_u16(&mut units, 7); // y
    push_u16(&mut units, 186); // cx
    push_u16(&mut units, 86); // cy
    push_u16(&mut units, 0xFFFF); // IDC_STATIC
    push_u16(&mut units, 0xFFFF); // class atom follows
    push_u16(&mut units, 0x0082); // WC_STATIC
    push_str(&mut units, body);
    push_u16(&mut units, 0); // no creation data

    if units.len() % 2 != 0 {
        units.push(0);
    }

    units
}

/// `PROPSHEETPAGEW` in its Vista (V4) layout.
#[repr(C)]
struct PropsheetPageW {
    cbsize: u32,
    flags: u32,
    hinstance: isize,
    resource: isize,
    icon: isize,
    pstitle: *const u16,
    pfn_dlg_proc: usize,
    lparam: isize,
    pfn_callback: usize,
    pc_ref_parent: *mut u32,
    psz_header_title: *const u16,
    psz_header_sub_title: *const u16,
    hactctx: isize,
    header_bitmap: isize,
}

/// `PROPSHEETHEADERW` in its V2 layout.
#[repr(C)]
struct PropsheetHeaderW {
    cbsize: u32,
    flags: u32,
    hwndparent: isize,
    hinstance: isize,
    icon: isize,
    pscaption: *const u16,
    npages: u32,
    nstartpage: isize,
    ppsp: *const PropsheetPageW,
    pfn_callback: Option<SheetCallback>,
    watermark: isize,
    hplwatermark: isize,
    header: isize,
}

// The SDK reports 104 bytes for `PROPSHEETPAGEW` and 96 for
// `PROPSHEETHEADERW` on x64; a mismatch would make the sheet read
// its members from the wrong offsets.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<PropsheetPageW>() == 104);

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<PropsheetHeaderW>() == 96);

/// `MSG`, read by the modeless message loop.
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

/// Callback type of `PROPSHEETHEADERW::pfnCallback`.
type SheetCallback =
    unsafe extern "system" fn(isize, u32, isize) -> i32;

/// Notes when the modeless sheet window goes away.
///
/// Installed through `PSH_USECALLBACK` so a modeless sheet can be
/// waited for without polling.
unsafe extern "system" fn sheet_callback(
    _hwnd: isize,
    message: u32,
    _lparam: isize,
) -> i32 {
    if message == PSCB_DESTROY {
        SHEET_CLOSED.store(true, Ordering::SeqCst);
    }

    0
}

/// `IMAGE_BITMAP`: the type `LoadImageW` returns for a `.bmp`.
const IMAGE_BITMAP: u32 = 0;

/// `IMAGE_ICON`: the type `LoadImageW` returns for an `.ico`.
const IMAGE_ICON: u32 = 1;

/// Loads an icon or a bitmap from a file path.
fn load_image(
    path: &str,
    image_type: u32,
) -> Result<isize> {
    const LR_LOADFROMFILE: u32 = 0x0000_0010;
    const LR_DEFAULTSIZE: u32 = 0x0000_0040;

    let wide = to_wide(path);
    let handle = unsafe {
        LoadImageW(
            0,
            wide.as_ptr(),
            image_type,
            0,
            0,
            LR_LOADFROMFILE | LR_DEFAULTSIZE,
        )
    };

    if handle == 0 {
        return Err(anyhow::anyhow!(
            "cannot load '{}': {}",
            path,
            super::os_error_text()
        ));
    }

    Ok(handle)
}

/// Builds the `PSP_` flags of one page.
///
/// `PSP_DLGINDIRECT` is always set because every page carries an
/// in-memory `DLGTEMPLATE` instead of a resource name.
fn page_flags(
    spec: &PageSpec,
    options: &SheetOptions,
) -> u32 {
    let mut flags = 0x0000_0001 | 0x0000_0008;
    // PSP_DLGINDIRECT | PSP_USETITLE

    if options.page_has_help {
        flags |= 0x0000_0020;
    }
    if options.page_rtl {
        flags |= 0x0000_0010;
    }
    if options.page_hide_header {
        flags |= 0x0000_0800;
    }
    if spec.header_title.is_some() {
        flags |= 0x0000_1000;
    }
    if spec.header_sub_title.is_some() {
        flags |= 0x0000_2000;
    }

    flags | options.extra_page_flags
}

/// Builds the `PSH_` flags of the sheet.
fn header_flags(options: &SheetOptions) -> u32 {
    let mut flags = PSH_PROPSHEETPAGE;

    if options.prop_title {
        flags |= 0x0000_0001;
    }
    if options.icon.is_some() {
        flags |= 0x0000_0002;
    }
    if options.wizard_has_finish {
        flags |= 0x0000_0010;
    }
    if options.wizard {
        flags |= 0x0000_0020;
    }
    if options.wizard97 {
        flags |= 0x0000_2000;
    }
    if options.aero_wizard {
        flags |= 0x0000_4000;
    }
    if options.wizard_lite {
        flags |= 0x0040_0000;
    }
    if options.start_page > 0 {
        flags |= 0x0000_0040;
    }
    if options.no_apply_now {
        flags |= 0x0000_0080;
    }
    if options.has_help {
        flags |= 0x0000_0200;
    }
    if options.modeless {
        flags |= 0x0000_0400 | 0x0000_0100;
    }
    if options.rtl_reading {
        flags |= 0x0000_0800;
    }
    if options.wizard_context_help {
        flags |= 0x0000_1000;
    }
    if options.watermark.is_some() {
        flags |= 0x0000_8000 | 0x0001_0000;
    }
    if options.stretch_watermark {
        flags |= 0x0004_0000;
    }
    if options.header.is_some() {
        flags |= 0x0008_0000 | 0x0010_0000;
    }
    if options.no_context_help {
        flags |= 0x0200_0000;
    }
    if options.no_margin {
        flags |= 0x1000_0000;
    }
    if options.resizable {
        flags |= 0x0400_0000;
    }

    flags | options.extra_flags
}

/// Maps a property-sheet return value to its action name.
///
/// The numbers are the standard dialog identifiers `IDOK`,
/// `IDCANCEL`, `IDAPPLY`, and `IDFINISH`; `IDABORT` (-1) means the
/// sheet could not be created at all.
fn action_name(button: i32) -> &'static str {
    match button {
        1 => "ok",
        2 => "cancel",
        4 => "apply",
        6 => "finish",
        0 => "close",
        -1 => "error",
        _ => "button",
    }
}

/// Waits until a modeless sheet reports its destruction.
fn pump_until_closed() {
    loop {
        if SHEET_CLOSED.load(Ordering::SeqCst) {
            return;
        }

        let mut message = Msg::default();
        let posted = unsafe { GetMessageW(&mut message, 0, 0, 0) };

        if posted <= 0 {
            return;
        }

        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// Displays a property sheet built from in-memory page templates.
pub fn show_sheet(options: &SheetOptions) -> Result<SheetResult> {
    // A sheet needs at least one page, so an omitted `--page`
    // falls back to a two-tab default instead of failing.
    let fallback: Vec<PageSpec> =
        vec![PageSpec::parse("General"), PageSpec::parse("Details")];
    let specs: &[PageSpec] = if options.pages.is_empty() {
        &fallback
    } else {
        &options.pages
    };

    let title_text = options
        .title
        .clone()
        .unwrap_or_else(|| "Property Sheet".to_string());
    let title_buffer = to_wide(&title_text);

    let templates: Vec<Template> = specs
        .iter()
        .map(|spec| page_template(&spec.body))
        .collect();
    let titles: Vec<Vec<u16>> = specs
        .iter()
        .map(|spec| to_wide(&spec.title))
        .collect();
    let header_titles: Vec<Vec<u16>> = specs
        .iter()
        .map(|spec| {
            spec.header_title
                .as_deref()
                .map(to_wide)
                .unwrap_or_default()
        })
        .collect();
    let header_sub_titles: Vec<Vec<u16>> = specs
        .iter()
        .map(|spec| {
            spec.header_sub_title
                .as_deref()
                .map(to_wide)
                .unwrap_or_default()
        })
        .collect();

    let pages: Vec<PropsheetPageW> = specs
        .iter()
        .enumerate()
        .map(|(index, spec)| PropsheetPageW {
            cbsize: std::mem::size_of::<PropsheetPageW>() as u32,
            flags: page_flags(spec, options),
            hinstance: 0,
            resource: templates[index].as_ptr() as isize,
            icon: 0,
            pstitle: titles[index].as_ptr(),
            pfn_dlg_proc: 0,
            lparam: 0,
            pfn_callback: 0,
            pc_ref_parent: std::ptr::null_mut(),
            psz_header_title: header_titles[index].as_ptr(),
            psz_header_sub_title: header_sub_titles[index].as_ptr(),
            hactctx: 0,
            header_bitmap: 0,
        })
        .collect();

    let icon = match &options.icon {
        Some(path) => load_image(path, IMAGE_ICON)?,
        None => 0,
    };
    let watermark = match &options.watermark {
        Some(path) => Some(load_image(path, IMAGE_BITMAP)?),
        None => None,
    };
    let header = match &options.header {
        Some(path) => Some(load_image(path, IMAGE_BITMAP)?),
        None => None,
    };

    SHEET_CLOSED.store(false, Ordering::SeqCst);

    let request = PropsheetHeaderW {
        cbsize: std::mem::size_of::<PropsheetHeaderW>() as u32,
        flags: header_flags(options),
        hwndparent: options.owner,
        hinstance: 0,
        icon,
        pscaption: title_buffer.as_ptr(),
        npages: pages.len() as u32,
        nstartpage: options.start_page as isize,
        ppsp: pages.as_ptr(),
        pfn_callback: options
            .modeless
            .then_some(sheet_callback),
        watermark: watermark.unwrap_or(0),
        hplwatermark: 0,
        header: header.unwrap_or(0),
    };

    let button = unsafe { PropertySheetW(&request) } as i32;

    if options.modeless {
        pump_until_closed();
    }

    if icon != 0 {
        unsafe { DestroyIcon(icon) };
    }
    if let Some(handle) = watermark {
        unsafe { DeleteObject(handle) };
    }
    if let Some(handle) = header {
        unsafe { DeleteObject(handle) };
    }

    if button == -1 {
        return Err(anyhow::anyhow!(
            "PropertySheetW failed: {}",
            super::os_error_text()
        ));
    }

    let action = if options.modeless {
        "close"
    } else {
        action_name(button)
    };

    Ok(SheetResult {
        button,
        action,
        pages: pages.len(),
        title: title_text,
        modeless: options.modeless,
    })
}
