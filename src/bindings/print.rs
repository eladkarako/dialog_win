use anyhow::Result;
use clap::ValueEnum;

use super::devmode::{DevModeInfo, dev_mode_lines, free_blocks};
use super::{Report, State};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn PrintDlgW(pd: *mut PrintDlgW) -> i32;

    fn PrintDlgExW(pd: *mut PrintDlgExW) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn DeleteDC(hdc: isize) -> i32;
}

/// Which Windows entry point a `print` command should use.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum PrintApi {
    /// Call `PrintDlgW`.
    #[value(name = "print-dlg", help = "Classic print dialog")]
    PrintDlg,

    /// Call `PrintDlgExW`.
    #[value(
        name = "print-dlg-ex",
        help = "Extended print dialog with page ranges"
    )]
    PrintDlgEx,
}

impl PrintApi {
    /// Returns the name reported as `api:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            PrintApi::PrintDlg => "print-dlg-w",
            PrintApi::PrintDlgEx => "print-dlg-ex-w",
        }
    }
}

/// One page range the extended dialog accepts or returns.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct PageRange {
    from_page: u32,
    to_page: u32,
}

/// `PRINTDLGW`, the structure behind the classic dialog.
#[repr(C)]
struct PrintDlgW {
    cbsize: u32,
    hwndowner: isize,
    hdevmode: isize,
    hdevnames: isize,
    hdc: isize,
    flags: u32,
    nfrompage: u16,
    ntopage: u16,
    nminpage: u16,
    nmaxpage: u16,
    ncopies: u16,
    hinstance: isize,
    lcustdata: isize,
    lpfprinthook: usize,
    lpfnsetuphook: usize,
    lpprinttemplatename: *const u16,
    lpsetuptemplatename: *const u16,
    hprinttemplate: isize,
    hsetuptemplate: isize,
}

/// `PRINTDLGEXW`, the structure behind the extended dialog.
#[repr(C)]
struct PrintDlgExW {
    cbsize: u32,
    hwndowner: isize,
    hdevmode: isize,
    hdevnames: isize,
    hdc: isize,
    flags: u32,
    flags2: u32,
    exclusionflags: u32,
    npageranges: u32,
    nmaxpageranges: u32,
    lppageranges: *mut PageRange,
    nminpage: u32,
    nmaxpage: u32,
    ncopies: u32,
    hinstance: isize,
    lpprinttemplatename: *const u16,
    lpcallback: *mut std::ffi::c_void,
    npropertypages: u32,
    lphpropertypages: *mut isize,
    nstartpage: u32,
    dwresultaction: u32,
}

/// Options passed to the safe print wrapper.
pub struct PrintOptions<'a> {
    /// Classic or extended implementation.
    pub api: PrintApi,
    /// `PD_PAGENUMS`: print the page range below.
    pub page_nums: bool,
    /// `PD_SELECTION`: print the selection.
    pub selection: bool,
    /// `PD_CURRENTPAGE`: print the current page (extended only).
    pub current_page: bool,
    /// `PD_NOPAGENUMS`: hide the page-range controls.
    pub no_page_nums: bool,
    /// `PD_NOSELECTION`: hide the selection controls.
    pub no_selection: bool,
    /// `PD_NOCURRENTPAGE`: hide the current-page control
    /// (extended only).
    pub no_current_page: bool,
    /// `PD_PRINTTOFILE`: print to a file.
    pub print_to_file: bool,
    /// `PD_HIDEPRINTTOFILE`: hide the print-to-file check box.
    pub hide_print_to_file: bool,
    /// `PD_DISABLEPRINTTOFILE`: disable the check box.
    pub disable_print_to_file: bool,
    /// `PD_COLLATE`: collate multiple copies.
    pub collate: bool,
    /// `PD_NOWARNING`: skip the missing-printer warning.
    pub no_warning: bool,
    /// `PD_NONETWORKBUTTON`: hide the network button.
    pub no_network_button: bool,
    /// `PD_SHOWHELP`: show the Help button.
    pub show_help: bool,
    /// `PD_USEDEVMODECOPIES`: keep copies in the `DEVMODE`.
    pub use_devmode_copies: bool,
    /// `PD_RETURNDC`: return a device context.
    pub return_dc: bool,
    /// `PD_RETURNIC`: return an information context.
    pub return_ic: bool,
    /// `PD_RETURNDEFAULT`: skip the dialog and return the
    /// default printer.
    pub return_default: bool,
    /// `PD_PRINTSETUP`: show only the setup page (classic only).
    pub print_setup: bool,
    /// `PD_EXCLUSIONFLAGS`: apply `exclusion_mask` (extended
    /// only).
    pub exclusion_flags: bool,
    /// Property-sheet pages to hide when `exclusion_flags` is
    /// set.
    pub exclusion_mask: u32,
    /// First page of the range, counted from one.
    pub from_page: u32,
    /// Last page of the range.
    pub to_page: u32,
    /// Smallest page number the dialog accepts.
    pub min_page: u32,
    /// Largest page number the dialog accepts.
    pub max_page: u32,
    /// Number of copies.
    pub copies: u32,
    /// Extra page ranges for the extended dialog.
    pub page_ranges: &'a [PageRangeSpec],
    /// Page the extended dialog starts on; `START_PAGE_GENERAL`
    /// is the default.
    pub start_page: u32,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Additional `PD_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// One `from-to` page pair written on the command line.
#[derive(Clone, Copy, Debug)]
pub struct PageRangeSpec {
    /// First page, counted from one.
    pub from_page: u32,
    /// Last page, counted from one.
    pub to_page: u32,
}

/// Result returned after the user closes the print dialog.
#[derive(Debug)]
pub struct PrintResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// `true` when the user dismissed the dialog.
    pub cancelled: bool,
    /// Printer device name.
    pub device: String,
    /// Printer driver name.
    pub driver: String,
    /// Output port or file name.
    pub output: String,
    /// Copies selected in the dialog.
    pub copies: u32,
    /// Collate flag selected in the dialog.
    pub collate: bool,
    /// First page of the selected range.
    pub from_page: u32,
    /// Last page of the selected range.
    pub to_page: u32,
    /// Smallest page number offered.
    pub min_page: u32,
    /// Largest page number offered.
    pub max_page: u32,
    /// Page ranges the extended dialog returned.
    pub page_ranges: Vec<(u32, u32)>,
    /// Which page set the user chose.
    pub page_mode: &'static str,
    /// `print`, `apply`, or `cancel`.
    pub action: &'static str,
    /// Whether the print-to-file box was checked.
    pub print_to_file: bool,
    /// Snapshot of the `DEVMODE` the dialog returned.
    pub dev_mode: DevModeInfo,
}

impl Report for PrintResult {
    fn api(&self) -> &'static str {
        self.api
    }

    fn state(&self) -> State {
        if self.cancelled {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.device.clone()
    }

    fn info(&self) -> String {
        if self.cancelled {
            return format!(
                "dialog closed; api={}, action=cancel",
                self.api
            );
        }

        format!(
            "dialog closed; api={}, device={}, copies={}, \
             pages={}-{}",
            self.api,
            self.device,
            self.copies,
            self.from_page,
            self.to_page
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let mut lines = vec![
            ("action", self.action.to_string()),
            ("device", self.device.clone()),
            ("driver", self.driver.clone()),
            ("output", self.output.clone()),
            ("copies", self.copies.to_string()),
            (
                "collate",
                if self.collate { "1" } else { "0" }.to_string(),
            ),
            ("from-page", self.from_page.to_string()),
            ("to-page", self.to_page.to_string()),
            ("min-page", self.min_page.to_string()),
            ("max-page", self.max_page.to_string()),
            ("page-mode", self.page_mode.to_string()),
            (
                "print-to-file",
                if self.print_to_file { "1" } else { "0" }
                    .to_string(),
            ),
        ];

        if !self.page_ranges.is_empty() {
            let ranges = self
                .page_ranges
                .iter()
                .map(|(from, to)| format!("{from}-{to}"))
                .collect::<Vec<String>>()
                .join(",");
            lines.push(("page-ranges", ranges));
        }

        lines.extend(dev_mode_lines(&self.dev_mode));

        lines
    }
}

/// Composes the `PD_` flag word from the validated options.
fn build_flags(options: &PrintOptions<'_>) -> u32 {
    let mut flags = 0u32;

    if options.selection {
        flags |= 0x0000_0001;
    }
    if options.page_nums {
        flags |= 0x0000_0002;
    }
    if options.no_selection {
        flags |= 0x0000_0004;
    }
    if options.no_page_nums {
        flags |= 0x0000_0008;
    }
    if options.collate {
        flags |= 0x0000_0010;
    }
    if options.print_to_file {
        flags |= 0x0000_0020;
    }
    if options.print_setup {
        flags |= 0x0000_0040;
    }
    if options.no_warning {
        flags |= 0x0000_0080;
    }
    if options.return_dc {
        flags |= 0x0000_0100;
    }
    if options.return_ic {
        flags |= 0x0000_0200;
    }
    if options.return_default {
        flags |= 0x0000_0400;
    }
    if options.show_help {
        flags |= 0x0000_0800;
    }
    if options.use_devmode_copies {
        flags |= 0x0004_0000;
    }
    if options.disable_print_to_file {
        flags |= 0x0008_0000;
    }
    if options.hide_print_to_file {
        flags |= 0x0010_0000;
    }
    if options.no_network_button {
        flags |= 0x0020_0000;
    }
    if options.current_page {
        flags |= 0x0040_0000;
    }
    if options.no_current_page {
        flags |= 0x0080_0000;
    }
    if options.exclusion_flags {
        flags |= 0x0100_0000;
    }

    flags | options.extra_flags
}

/// Determines which page set the flags describe.
fn page_mode(flags: u32) -> &'static str {
    if flags & 0x0000_0001 != 0 {
        "selection"
    } else if flags & 0x0040_0000 != 0 {
        "current"
    } else if flags & 0x0000_0002 != 0 {
        "pages"
    } else {
        "all"
    }
}

/// Releases a device context the dialog handed back.
fn free_context(
    hdc: isize,
    flags: u32,
) {
    if hdc != 0 && flags & (0x0000_0100 | 0x0000_0200) != 0 {
        unsafe { DeleteDC(hdc) };
    }
}

/// Builds an empty (cancelled) result.
fn cancelled(options: &PrintOptions<'_>) -> PrintResult {
    PrintResult {
        api: options.api.as_str(),
        cancelled: true,
        device: String::new(),
        driver: String::new(),
        output: String::new(),
        copies: 0,
        collate: false,
        from_page: 0,
        to_page: 0,
        min_page: 0,
        max_page: 0,
        page_ranges: Vec::new(),
        page_mode: "all",
        action: "cancel",
        print_to_file: false,
        dev_mode: DevModeInfo::default(),
    }
}

/// Runs the classic `PrintDlgW`.
fn show_classic(options: &PrintOptions<'_>) -> Result<PrintResult> {
    let mut request = PrintDlgW {
        cbsize: std::mem::size_of::<PrintDlgW>() as u32,
        hwndowner: options.owner,
        hdevmode: 0,
        hdevnames: 0,
        hdc: 0,
        flags: build_flags(options),
        nfrompage: options.from_page as u16,
        ntopage: options.to_page as u16,
        nminpage: options.min_page as u16,
        nmaxpage: options.max_page as u16,
        ncopies: options.copies as u16,
        hinstance: 0,
        lcustdata: 0,
        lpfprinthook: 0,
        lpfnsetuphook: 0,
        lpprinttemplatename: std::ptr::null(),
        lpsetuptemplatename: std::ptr::null(),
        hprinttemplate: 0,
        hsetuptemplate: 0,
    };

    let accepted = unsafe { PrintDlgW(&mut request) };

    let (mode, names) =
        free_blocks(request.hdevmode, request.hdevnames);
    free_context(request.hdc, request.flags);

    if accepted == 0 {
        return match super::comm_dialog_cancelled() {
            Some(message) => Err(anyhow::anyhow!(message)),
            None => Ok(cancelled(options)),
        };
    }

    let (driver, device, output) = names.unwrap_or_default();

    Ok(PrintResult {
        api: options.api.as_str(),
        cancelled: false,
        device,
        driver,
        output,
        copies: request.ncopies as u32,
        collate: request.flags & 0x0000_0010 != 0,
        from_page: request.nfrompage as u32,
        to_page: request.ntopage as u32,
        min_page: request.nminpage as u32,
        max_page: request.nmaxpage as u32,
        page_ranges: Vec::new(),
        page_mode: page_mode(request.flags),
        action: "print",
        print_to_file: request.flags & 0x0000_0020 != 0,
        dev_mode: mode,
    })
}

/// Runs the extended `PrintDlgExW`.
fn show_extended(options: &PrintOptions<'_>) -> Result<PrintResult> {
    let mut ranges: Vec<PageRange> = options
        .page_ranges
        .iter()
        .map(|spec| PageRange {
            from_page: spec.from_page,
            to_page: spec.to_page,
        })
        .collect();

    if ranges.is_empty() {
        ranges.push(PageRange {
            from_page: options.from_page,
            to_page: options.to_page,
        });
    }

    let mut request = PrintDlgExW {
        cbsize: std::mem::size_of::<PrintDlgExW>() as u32,
        hwndowner: options.owner,
        hdevmode: 0,
        hdevnames: 0,
        hdc: 0,
        flags: build_flags(options),
        flags2: 0,
        exclusionflags: options.exclusion_mask,
        npageranges: ranges.len() as u32,
        nmaxpageranges: ranges.len() as u32,
        lppageranges: ranges.as_mut_ptr(),
        nminpage: options.min_page,
        nmaxpage: options.max_page,
        ncopies: options.copies,
        hinstance: 0,
        lpprinttemplatename: std::ptr::null(),
        lpcallback: std::ptr::null_mut(),
        npropertypages: 0,
        lphpropertypages: std::ptr::null_mut(),
        nstartpage: options.start_page,
        dwresultaction: 0,
    };

    let hr = unsafe { PrintDlgExW(&mut request) };

    let (mode, names) =
        free_blocks(request.hdevmode, request.hdevnames);
    free_context(request.hdc, request.flags);

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "PrintDlgExW failed: {}",
            super::hresult_text(hr)
        ));
    }

    if request.dwresultaction == 0 {
        return Ok(cancelled(options));
    }

    let (driver, device, output) = names.unwrap_or_default();

    let returned: Vec<(u32, u32)> = ranges
        .iter()
        .take(request.npageranges as usize)
        .map(|range| (range.from_page, range.to_page))
        .collect();
    let (from_page, to_page) = returned
        .first()
        .copied()
        .unwrap_or((0, 0));

    Ok(PrintResult {
        api: options.api.as_str(),
        cancelled: false,
        device,
        driver,
        output,
        copies: request.ncopies,
        collate: request.flags & 0x0000_0010 != 0,
        from_page,
        to_page,
        min_page: request.nminpage,
        max_page: request.nmaxpage,
        page_ranges: returned,
        page_mode: page_mode(request.flags),
        action: if request.dwresultaction == 2 {
            "apply"
        } else {
            "print"
        },
        print_to_file: request.flags & 0x0000_0020 != 0,
        dev_mode: mode,
    })
}

/// Displays the print dialog selected by `options`.
pub fn show_print(
    options: &PrintOptions<'_>
) -> Result<PrintResult> {
    match options.api {
        PrintApi::PrintDlg => show_classic(options),
        PrintApi::PrintDlgEx => show_extended(options),
    }
}
