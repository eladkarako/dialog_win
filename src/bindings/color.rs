use anyhow::Result;
use clap::ValueEnum;

use super::{Report, State, comm_dialog_cancelled};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn ChooseColorW(cc: *mut ChooseColorW) -> i32;
}

/// Number of user-editable colour slots in the dialog.
const CUSTOM_SLOTS: usize = 16;

/// Output spelling requested on the command line.
///
/// The dialog always reports every spelling on stderr; this switch
/// only picks the line written to stdout.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum Format {
    /// `#RRGGBB`, the usual web spelling.
    #[default]
    #[value(help = "#RRGGBB (default)")]
    Hex,

    /// `RRGGBB` without the hash sign.
    #[value(help = "RRGGBB without the leading hash")]
    Hex6,

    /// `0x00BBGGRR`, the native `COLORREF` order.
    #[value(help = "0x00BBGGRR, native COLORREF order")]
    Win,

    /// `r,g,b` as decimal numbers.
    #[value(help = "r,g,b decimal triple")]
    Rgb,

    /// `0xRRGGBB`, a red-first integer.
    #[value(help = "0xRRGGBB, red-first integer")]
    Rrggbb,
}

impl Format {
    /// Returns the name reported as `format:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Hex => "hex",
            Format::Hex6 => "hex6",
            Format::Win => "win",
            Format::Rgb => "rgb",
            Format::Rrggbb => "rrggbb",
        }
    }
}

/// Options passed to the safe colour-picker wrapper.
pub struct ColorOptions<'a> {
    /// Colour the dialog starts with; accepts `#RRGGBB`,
    /// `RRGGBB`, `0x00BBGGRR`, `0xRRGGBB`, or `r,g,b`.
    pub initial: Option<&'a str>,
    /// `CC_FULLOPEN`: start with the expanded palette open.
    pub full_open: bool,
    /// `CC_PREVENTFULLOPEN`: the user cannot expand the dialog.
    pub prevent_full_open: bool,
    /// `CC_SHOWHELP`: show the Help button.
    pub show_help: bool,
    /// `CC_SOLIDCOLOR`: only solid colours are offered.
    pub solid_color: bool,
    /// `CC_ANYCOLOR`: every colour is offered.
    pub any_color: bool,
    /// `CC_RGBINIT`: start from `initial` instead of black.
    pub rgb_init: bool,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Format of the line written to stdout.
    pub format: Format,
    /// Optional initial custom palette as `#RRGGBB` entries.
    pub custom_colors: &'a [String],
    /// Additional `CC_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// Result returned after the user closes the colour dialog.
#[derive(Debug)]
pub struct ColorResult {
    /// `true` when the user dismissed the dialog.
    pub cancelled: bool,
    /// The chosen `COLORREF` in `0x00BBGGRR` form.
    pub colorref: u32,
    /// Line written to stdout, already in the requested format.
    pub text: String,
    /// Format the line was written in.
    pub format: Format,
    /// The 16 custom slots, as `0x00BBGGRR` values.
    pub custom: Vec<u32>,
}

impl Report for ColorResult {
    fn api(&self) -> &'static str {
        "choose-color-w"
    }

    fn state(&self) -> State {
        if self.cancelled {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.text.clone()
    }

    fn info(&self) -> String {
        if self.cancelled {
            return "dialog closed; api=choose-color-w, \
                    cancelled"
                .to_string();
        }

        format!(
            "dialog closed; api=choose-color-w, color={}",
            self.text
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let red = self.colorref & 0xFF;
        let green = (self.colorref >> 8) & 0xFF;
        let blue = (self.colorref >> 16) & 0xFF;
        let hex = format!("#{:02X}{:02X}{:02X}", red, green, blue);
        let hex6 = format!("{:02X}{:02X}{:02X}", red, green, blue);
        let win = format!("0x{:08X}", self.colorref);
        let rrggbb =
            format!("0x{:06X}", (red << 16) | (green << 8) | blue);
        let rgb = format!("{red},{green},{blue}");

        let custom = self
            .custom
            .iter()
            .map(|value| format!("0x{value:08X}"))
            .collect::<Vec<String>>()
            .join(",");

        vec![
            ("color", hex),
            ("color-hex6", hex6),
            ("color-win", win),
            ("color-rgb", rgb),
            ("color-rrggbb", rrggbb),
            ("r", red.to_string()),
            ("g", green.to_string()),
            ("b", blue.to_string()),
            ("format", self.format.as_str().to_string()),
            ("custom", custom),
        ]
    }
}

/// `ChooseColorW`, the structure behind the colour dialog.
#[repr(C)]
struct ChooseColorW {
    cbsize: u32,
    hwndowner: isize,
    hinstance: isize,
    rgbresult: u32,
    lpcustcolors: *mut u32,
    flags: u32,
    lcustdata: isize,
    lpfnhook: usize,
    lptemplatename: *const u16,
}

/// Formats a `COLORREF` in the requested spelling.
fn format_color(
    colorref: u32,
    format: Format,
) -> String {
    let red = colorref & 0xFF;
    let green = (colorref >> 8) & 0xFF;
    let blue = (colorref >> 16) & 0xFF;

    match format {
        Format::Hex => format!("#{red:02X}{green:02X}{blue:02X}"),
        Format::Hex6 => format!("{red:02X}{green:02X}{blue:02X}"),
        Format::Win => format!("0x{colorref:08X}"),
        Format::Rgb => format!("{red},{green},{blue}"),
        Format::Rrggbb => {
            format!("0x{:06X}", (red << 16) | (green << 8) | blue)
        }
    }
}

/// Parses a colour written as `#RRGGBB`, `RRGGBB`,
/// `0x00BBGGRR`, `0xRRGGBB`, or `r,g,b`.
pub fn parse_color(text: &str) -> Result<u32> {
    let trimmed = text.trim();

    if trimmed.contains(',') {
        let parts: Vec<&str> = trimmed
            .split(',')
            .map(str::trim)
            .collect();

        if parts.len() != 3 {
            return Err(anyhow::anyhow!(
                "'{text}' is not an r,g,b triple"
            ));
        }

        let mut values = [0u32; 3];

        for (index, part) in parts.iter().enumerate() {
            values[index] = part.parse::<u32>().map_err(|_| {
                anyhow::anyhow!("'{part}' is not a number")
            })?;

            if values[index] > 255 {
                return Err(anyhow::anyhow!(
                    "'{part}' does not fit in a byte"
                ));
            }
        }

        return Ok(values[0] | (values[1] << 8) | (values[2] << 16));
    }

    let digits = trimmed
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .trim_start_matches('#');

    if !digits
        .chars()
        .all(|c| c.is_ascii_hexdigit())
    {
        return Err(anyhow::anyhow!("'{text}' is not a colour"));
    }

    match digits.len() {
        6 => {
            let value = u32::from_str_radix(digits, 16)?;
            let red = (value >> 16) & 0xFF;
            let green = (value >> 8) & 0xFF;
            let blue = value & 0xFF;
            Ok(red | (green << 8) | (blue << 16))
        }
        8 => {
            let value = u32::from_str_radix(digits, 16)?;
            Ok(value & 0x00FF_FFFF)
        }
        _ => Err(anyhow::anyhow!(
            "'{text}' must have 6 or 8 hex digits"
        )),
    }
}

/// Builds the `CC_` flag word from the validated options.
fn build_flags(options: &ColorOptions<'_>) -> u32 {
    let mut flags = 0u32;

    if options.rgb_init || options.initial.is_some() {
        flags |= 0x0000_0001;
    }
    if options.full_open {
        flags |= 0x0000_0002;
    }
    if options.prevent_full_open {
        flags |= 0x0000_0004;
    }
    if options.show_help {
        flags |= 0x0000_0008;
    }
    if options.solid_color {
        flags |= 0x0000_0080;
    }
    if options.any_color {
        flags |= 0x0000_0100;
    }

    flags | options.extra_flags
}

/// Reads a `#RRGGBB` custom slot; unparsable entries stay black.
fn parse_slot(text: &str) -> u32 {
    parse_color(text).unwrap_or(0)
}

/// Display a native Windows colour picker using validated options.
pub fn show_color(
    options: &ColorOptions<'_>
) -> Result<ColorResult> {
    let mut initial = 0u32;

    if let Some(text) = options.initial {
        initial = parse_color(text)?;
    }

    let mut custom = vec![0u32; CUSTOM_SLOTS];

    for (index, text) in options
        .custom_colors
        .iter()
        .enumerate()
        .take(CUSTOM_SLOTS)
    {
        custom[index] = parse_slot(text);
    }

    let mut request = ChooseColorW {
        cbsize: std::mem::size_of::<ChooseColorW>() as u32,
        hwndowner: options.owner,
        hinstance: 0,
        rgbresult: initial,
        lpcustcolors: custom.as_mut_ptr(),
        flags: build_flags(options),
        lcustdata: 0,
        lpfnhook: 0,
        lptemplatename: std::ptr::null(),
    };

    let accepted = unsafe { ChooseColorW(&mut request) };

    if accepted == 0 {
        if let Some(message) = comm_dialog_cancelled() {
            return Err(anyhow::anyhow!(message));
        }

        return Ok(ColorResult {
            cancelled: true,
            colorref: 0,
            text: String::new(),
            format: options.format,
            custom,
        });
    }

    let colorref = request.rgbresult & 0x00FF_FFFF;

    Ok(ColorResult {
        cancelled: false,
        colorref,
        text: format_color(colorref, options.format),
        format: options.format,
        custom,
    })
}
