use anyhow::Result;

use super::devmode::{DevModeInfo, dev_mode_lines, free_blocks};
use super::{Report, State};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn PageSetupDlgW(psd: *mut PageSetupDlgW) -> i32;
}

/// One page margin in the unit the dialog works in.
#[derive(Clone, Copy, Debug, Default)]
pub struct Margins {
    /// Left margin.
    pub left: i32,
    /// Top margin.
    pub top: i32,
    /// Right margin.
    pub right: i32,
    /// Bottom margin.
    pub bottom: i32,
}

/// `PAGESETUPDLGW`, the structure behind the page-setup dialog.
#[repr(C)]
struct PageSetupDlgW {
    cbsize: u32,
    hwndowner: isize,
    hdevmode: isize,
    hdevnames: isize,
    flags: u32,
    paper_x: i32,
    paper_y: i32,
    min_left: i32,
    min_top: i32,
    min_right: i32,
    min_bottom: i32,
    margin_left: i32,
    margin_top: i32,
    margin_right: i32,
    margin_bottom: i32,
    hinstance: isize,
    lcustdata: isize,
    lpfnpagesetuphook: usize,
    lpfnpagepainthook: usize,
    lppagesetuptemplatename: *const u16,
    hpagesetuptemplate: isize,
}

/// Options passed to the safe page-setup wrapper.
pub struct PageSetupOptions {
    /// `PSD_MARGINS`: use the margins given below.
    pub margins: Option<Margins>,
    /// `PSD_MINMARGINS`: use the minimum margins below.
    pub min_margins: Option<Margins>,
    /// `PSD_INHUNDREDTHSOFMILLIMETERS`: work in 0.01 mm.
    pub in_hundredths_mm: bool,
    /// `PSD_INTHOUSANDTHSOFINCHES`: work in 0.001 inch.
    pub in_thousandths_inches: bool,
    /// `PSD_DISABLEMARGINS`: lock the margin controls.
    pub disable_margins: bool,
    /// `PSD_DISABLEORIENTATION`: lock the orientation controls.
    pub disable_orientation: bool,
    /// `PSD_DISABLEPAPER`: lock the paper controls.
    pub disable_paper: bool,
    /// `PSD_DISABLEPRINTER`: lock the printer button.
    pub disable_printer: bool,
    /// `PSD_NOWARNING`: skip the missing-printer warning.
    pub no_warning: bool,
    /// `PSD_SHOWHELP`: show the Help button.
    pub show_help: bool,
    /// `PSD_RETURNDEFAULT`: skip the dialog and return the
    /// default printer.
    pub return_default: bool,
    /// `PSD_NONETWORKBUTTON`: hide the network button.
    pub no_network_button: bool,
    /// `PSD_DISABLEPAGEPAINTING`: skip the page preview.
    pub disable_page_painting: bool,
    /// Paper size the dialog starts with, in dialog units.
    pub paper_size: Option<(i32, i32)>,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Additional `PSD_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// Result returned after the user closes the page-setup dialog.
#[derive(Debug)]
pub struct PageSetupResult {
    /// `true` when the user dismissed the dialog.
    pub cancelled: bool,
    /// Chosen paper width in dialog units.
    pub paper_x: i32,
    /// Chosen paper height in dialog units.
    pub paper_y: i32,
    /// Chosen margins.
    pub margins: Margins,
    /// Smallest margins the dialog accepts.
    pub min_margins: Margins,
    /// Printer device name.
    pub device: String,
    /// Printer driver name.
    pub driver: String,
    /// Output port or file name.
    pub output: String,
    /// Unit the numbers are expressed in.
    pub unit: &'static str,
    /// Snapshot of the `DEVMODE` the dialog returned.
    pub dev_mode: DevModeInfo,
}

impl Report for PageSetupResult {
    fn api(&self) -> &'static str {
        "page-setup-dlg-w"
    }

    fn state(&self) -> State {
        if self.cancelled {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        format!(
            "paper={}x{} margins={},{},{},{}",
            self.paper_x,
            self.paper_y,
            self.margins.left,
            self.margins.top,
            self.margins.right,
            self.margins.bottom
        )
    }

    fn info(&self) -> String {
        if self.cancelled {
            return "dialog closed; api=page-setup-dlg-w, \
                    cancelled"
                .to_string();
        }

        format!(
            "dialog closed; api=page-setup-dlg-w, paper={}x{}, \
             unit={}",
            self.paper_x, self.paper_y, self.unit
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let mut lines = vec![
            ("paper-width", self.paper_x.to_string()),
            ("paper-height", self.paper_y.to_string()),
            ("margin-left", self.margins.left.to_string()),
            ("margin-top", self.margins.top.to_string()),
            ("margin-right", self.margins.right.to_string()),
            ("margin-bottom", self.margins.bottom.to_string()),
            ("min-margin-left", self.min_margins.left.to_string()),
            ("min-margin-top", self.min_margins.top.to_string()),
            ("min-margin-right", self.min_margins.right.to_string()),
            (
                "min-margin-bottom",
                self.min_margins.bottom.to_string(),
            ),
            ("device", self.device.clone()),
            ("driver", self.driver.clone()),
            ("output", self.output.clone()),
            ("unit", self.unit.to_string()),
        ];

        lines.extend(dev_mode_lines(&self.dev_mode));
        lines
    }
}

/// Builds the `PSD_` flag word from the validated options.
fn build_flags(options: &PageSetupOptions) -> u32 {
    let mut flags = 0u32;

    if options.min_margins.is_some() {
        flags |= 0x0000_0001;
    }
    if options.margins.is_some() {
        flags |= 0x0000_0002;
    }
    if options.in_thousandths_inches {
        flags |= 0x0000_0004;
    }
    if options.in_hundredths_mm {
        flags |= 0x0000_0008;
    }
    if options.disable_margins {
        flags |= 0x0000_0010;
    }
    if options.disable_printer {
        flags |= 0x0000_0020;
    }
    if options.no_warning {
        flags |= 0x0000_0080;
    }
    if options.disable_orientation {
        flags |= 0x0000_0100;
    }
    if options.disable_paper {
        flags |= 0x0000_0200;
    }
    if options.show_help {
        flags |= 0x0000_0800;
    }
    if options.return_default {
        flags |= 0x0000_0400;
    }
    if options.no_network_button {
        flags |= 0x0020_0000;
    }
    if options.disable_page_painting {
        flags |= 0x0008_0000;
    }

    flags | options.extra_flags
}

/// Names the measurement unit the flags select.
fn unit_name(flags: u32) -> &'static str {
    if flags & 0x0000_0008 != 0 {
        "0.01mm"
    } else if flags & 0x0000_0004 != 0 {
        "0.001in"
    } else {
        "ini"
    }
}

/// Builds an empty (cancelled) result.
fn cancelled(unit: &'static str) -> PageSetupResult {
    PageSetupResult {
        cancelled: true,
        paper_x: 0,
        paper_y: 0,
        margins: Margins::default(),
        min_margins: Margins::default(),
        device: String::new(),
        driver: String::new(),
        output: String::new(),
        unit,
        dev_mode: DevModeInfo::default(),
    }
}

/// Displays a native Windows page-setup dialog.
pub fn show_page_setup(
    options: &PageSetupOptions
) -> Result<PageSetupResult> {
    let mut margins = options.margins.unwrap_or_default();
    let mut min_margins = options.min_margins.unwrap_or_default();
    let (mut paper_x, mut paper_y) =
        options.paper_size.unwrap_or((0, 0));

    let mut request = PageSetupDlgW {
        cbsize: std::mem::size_of::<PageSetupDlgW>() as u32,
        hwndowner: options.owner,
        hdevmode: 0,
        hdevnames: 0,
        flags: build_flags(options),
        paper_x,
        paper_y,
        min_left: min_margins.left,
        min_top: min_margins.top,
        min_right: min_margins.right,
        min_bottom: min_margins.bottom,
        margin_left: margins.left,
        margin_top: margins.top,
        margin_right: margins.right,
        margin_bottom: margins.bottom,
        hinstance: 0,
        lcustdata: 0,
        lpfnpagesetuphook: 0,
        lpfnpagepainthook: 0,
        lppagesetuptemplatename: std::ptr::null(),
        hpagesetuptemplate: 0,
    };

    let accepted = unsafe { PageSetupDlgW(&mut request) };
    let unit = unit_name(request.flags);

    let (mode, names) =
        free_blocks(request.hdevmode, request.hdevnames);

    if accepted == 0 {
        return match super::comm_dialog_cancelled() {
            Some(message) => Err(anyhow::anyhow!(message)),
            None => Ok(cancelled(unit)),
        };
    }

    paper_x = request.paper_x;
    paper_y = request.paper_y;
    margins = Margins {
        left: request.margin_left,
        top: request.margin_top,
        right: request.margin_right,
        bottom: request.margin_bottom,
    };
    min_margins = Margins {
        left: request.min_left,
        top: request.min_top,
        right: request.min_right,
        bottom: request.min_bottom,
    };

    let (driver, device, output) = names.unwrap_or_default();

    Ok(PageSetupResult {
        cancelled: false,
        paper_x,
        paper_y,
        margins,
        min_margins,
        device,
        driver,
        output,
        unit,
        dev_mode: mode,
    })
}
