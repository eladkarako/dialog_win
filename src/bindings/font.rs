use anyhow::Result;
use clap::ValueEnum;

use super::color::parse_color;
use super::{
    Report, State, comm_dialog_cancelled, from_wide_n, to_wide,
};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn ChooseFontW(cf: *mut ChooseFontW) -> i32;
}

/// `LF_FACESIZE`: room for a face name plus its terminator.
const FACE_UNITS: usize = 32;

/// Which device family the dialog lists fonts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum FontSource {
    /// `CF_SCREENFONTS`: fonts installed for the screen.
    #[default]
    #[value(help = "Screen fonts (CF_SCREENFONTS)")]
    Screen,

    /// `CF_PRINTERFONTS`: fonts available to the printer.
    #[value(help = "Printer fonts (CF_PRINTERFONTS)")]
    Printer,

    /// `CF_BOTH`: screen and printer fonts.
    #[value(help = "Screen and printer fonts (CF_BOTH)")]
    Both,
}

impl FontSource {
    /// Returns the `CF_` bit combination.
    fn bits(self) -> u32 {
        match self {
            FontSource::Screen => 0x0000_0001,
            FontSource::Printer => 0x0000_0002,
            FontSource::Both => 0x0000_0003,
        }
    }
}

/// Options passed to the safe font-picker wrapper.
pub struct FontOptions<'a> {
    /// Which device family to list.
    pub source: FontSource,
    /// Face name the dialog starts with.
    pub family: Option<&'a str>,
    /// Point size the dialog starts with.
    pub size: Option<f64>,
    /// Explicit `lfHeight`; overrides the size calculation.
    pub height: Option<i32>,
    /// Font weight from 0 to 1000 (400 is normal, 700 bold).
    pub weight: Option<i32>,
    /// Start with the italic style.
    pub italic: bool,
    /// Start with the underline style.
    pub underline: bool,
    /// Start with the strikeout style.
    pub strike_out: bool,
    /// Character set code (`DEFAULT_CHARSET` is 1).
    pub charset: Option<u8>,
    /// Output precision (`lfOutPrecision`).
    pub out_precision: Option<u8>,
    /// Clip precision (`lfClipPrecision`).
    pub clip_precision: Option<u8>,
    /// Rendering quality (`lfQuality`).
    pub quality: Option<u8>,
    /// Pitch and family byte (`lfPitchAndFamily`).
    pub pitch_and_family: Option<u8>,
    /// Font escapement in tenths of a degree.
    pub escapement: Option<i32>,
    /// Font orientation in tenths of a degree.
    pub orientation: Option<i32>,
    /// Width in logical units (`lfWidth`).
    pub width: Option<i32>,
    /// `CF_EFFECTS`: offer underline, strikeout, and colour.
    pub effects: bool,
    /// Colour offered when `effects` is set.
    pub color: Option<&'a str>,
    /// `CF_SHOWHELP`: show the Help button.
    pub show_help: bool,
    /// `CF_NOOEMFONTS` / `CF_NOVECTORFONTS`: hide vector fonts.
    pub no_vector_fonts: bool,
    /// `CF_NOSIMULATIONS`: hide simulated faces.
    pub no_simulations: bool,
    /// `CF_SCALABLEONLY`: only scalable fonts.
    pub scalable_only: bool,
    /// `CF_TTONLY`: only TrueType fonts.
    pub ttonly: bool,
    /// `CF_FIXEDPITCHONLY`: only fixed-pitch fonts.
    pub fixed_pitch_only: bool,
    /// `CF_WYSIWYG`: what-you-see-is-what-you-get fonts.
    pub wysiwyg: bool,
    /// `CF_FORCEFONTEXIST`: reject unknown faces.
    pub force_font_exist: bool,
    /// `CF_SCRIPTSONLY` / `CF_ANSIONLY`: ANSI fonts only.
    pub ansi_only: bool,
    /// `CF_LIMITSIZE`: clamp the size with `size_min` and
    /// `size_max`.
    pub limit_size: bool,
    /// Smallest point size when `limit_size` is set.
    pub size_min: Option<i32>,
    /// Largest point size when `limit_size` is set.
    pub size_max: Option<i32>,
    /// `CF_NOFACESEL`: hide the face list selection.
    pub no_face_sel: bool,
    /// `CF_NOSTYLESEL`: hide the style list selection.
    pub no_style_sel: bool,
    /// `CF_NOSIZESEL`: hide the size list selection.
    pub no_size_sel: bool,
    /// `CF_NOVERTFONTS`: hide vertical fonts.
    pub no_vert_fonts: bool,
    /// `CF_USESTYLE`: return the style through `lpszStyle`.
    pub use_style: bool,
    /// Style string used when `use_style` is set.
    pub style: Option<&'a str>,
    /// `CF_APPLY`: enable the Apply button.
    pub apply: bool,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Additional `CF_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// `LOGFONTW`, the font description handed to and returned by the
/// dialog.
#[repr(C)]
#[derive(Debug)]
struct LogFontW {
    lfheight: i32,
    lfwidth: i32,
    lfescapement: i32,
    lforientation: i32,
    lfweight: i32,
    lfitalic: u8,
    lfunderline: u8,
    lfstrikeout: u8,
    lfcharset: u8,
    lfoutprecision: u8,
    lfclipprecision: u8,
    lfquality: u8,
    lfpitchandfamily: u8,
    lffacename: [u16; FACE_UNITS],
}

/// `CHOOSEFONTW`, the structure behind the font dialog.
#[repr(C)]
struct ChooseFontW {
    cbsize: u32,
    hwndowner: isize,
    hdc: isize,
    lplogfont: *mut LogFontW,
    ipointsize: i32,
    flags: u32,
    rgbcolors: u32,
    lcustdata: isize,
    lpfnhook: usize,
    lptemplatename: *const u16,
    hinstance: isize,
    lpszstyle: *mut u16,
    nfonttype: u16,
    alignment: u16,
    nsizemin: i32,
    nsizemax: i32,
}

/// Result returned after the user closes the font dialog.
#[derive(Debug)]
pub struct FontResult {
    /// `true` when the user dismissed the dialog.
    pub cancelled: bool,
    /// Selected face name.
    pub family: String,
    /// Selected point size, in whole points.
    pub size_points: i32,
    /// Selected point size, in tenths of a point.
    pub size_tenths: i32,
    /// Selected weight, 0 to 1000.
    pub weight: i32,
    /// Italic style flag.
    pub italic: bool,
    /// Underline style flag.
    pub underline: bool,
    /// Strikeout style flag.
    pub strike_out: bool,
    /// Character set byte.
    pub charset: u8,
    /// Selected text colour as `0x00BBGGRR`.
    pub colorref: u32,
    /// Style string returned when `CF_USESTYLE` was set.
    pub style: String,
    /// The whole `LOGFONTW`, kept for the detail lines.
    font: LogFontW,
}

impl Report for FontResult {
    fn api(&self) -> &'static str {
        "choose-font-w"
    }

    fn state(&self) -> State {
        if self.cancelled {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.family.clone()
    }

    fn info(&self) -> String {
        if self.cancelled {
            return "dialog closed; api=choose-font-w, \
                    cancelled"
                .to_string();
        }

        format!(
            "dialog closed; api=choose-font-w, font={}, \
             size={}pt, weight={}",
            self.family, self.size_points, self.weight
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let red = self.colorref & 0xFF;
        let green = (self.colorref >> 8) & 0xFF;
        let blue = (self.colorref >> 16) & 0xFF;

        let mut lines = vec![
            ("font", self.family.clone()),
            ("size-pt", self.size_points.to_string()),
            ("size-tenth-pt", self.size_tenths.to_string()),
            ("weight", self.weight.to_string()),
            ("italic", flag(self.italic)),
            ("underline", flag(self.underline)),
            ("strikeout", flag(self.strike_out)),
            ("charset", self.charset.to_string()),
            ("color", format!("#{red:02X}{green:02X}{blue:02X}")),
            ("color-win", format!("0x{:08X}", self.colorref)),
            ("color-rgb", format!("{red},{green},{blue}")),
            ("height", self.font.lfheight.to_string()),
            ("width", self.font.lfwidth.to_string()),
            ("escapement", self.font.lfescapement.to_string()),
            ("orientation", self.font.lforientation.to_string()),
            ("italic-flag", self.font.lfitalic.to_string()),
            ("underline-flag", self.font.lfunderline.to_string()),
            ("strikeout-flag", self.font.lfstrikeout.to_string()),
            ("out-precision", self.font.lfoutprecision.to_string()),
            (
                "clip-precision",
                self.font.lfclipprecision.to_string(),
            ),
            ("quality", self.font.lfquality.to_string()),
            (
                "pitch-and-family",
                self.font.lfpitchandfamily.to_string(),
            ),
        ];

        if !self.style.is_empty() {
            lines.push(("style", self.style.clone()));
        }

        lines
    }
}

/// Spells a boolean as `1` or `0` for the data lines.
fn flag(value: bool) -> String {
    if value { "1" } else { "0" }.to_string()
}

/// Builds the `CF_` flag word from the validated options.
fn build_flags(options: &FontOptions<'_>) -> u32 {
    let mut flags = options.source.bits();

    flags |= 0x0000_0040; // CF_INITTOLOGFONTSTRUCT

    if options.effects {
        flags |= 0x0000_0100;
    }
    if options.show_help {
        flags |= 0x0000_0004;
    }
    if options.no_vector_fonts {
        flags |= 0x0000_0800;
    }
    if options.no_simulations {
        flags |= 0x0000_1000;
    }
    if options.scalable_only {
        flags |= 0x0002_0000;
    }
    if options.ttonly {
        flags |= 0x0004_0000;
    }
    if options.fixed_pitch_only {
        flags |= 0x0000_4000;
    }
    if options.wysiwyg {
        flags |= 0x0000_8000;
    }
    if options.force_font_exist {
        flags |= 0x0001_0000;
    }
    if options.ansi_only {
        flags |= 0x0000_0400;
    }
    if options.limit_size {
        flags |= 0x0000_2000;
    }
    if options.no_face_sel {
        flags |= 0x0008_0000;
    }
    if options.no_style_sel {
        flags |= 0x0010_0000;
    }
    if options.no_size_sel {
        flags |= 0x0020_0000;
    }
    if options.no_vert_fonts {
        flags |= 0x0100_0000;
    }
    if options.use_style {
        flags |= 0x0000_0080;
    }
    if options.apply {
        flags |= 0x0000_0200;
    }

    flags | options.extra_flags
}

/// Computes `lfHeight` from a point size at 96 dots per inch.
fn height_from_points(points: f64) -> i32 {
    -((points * 96.0 / 72.0).round() as i32)
}

/// Display a native Windows font picker using validated options.
pub fn show_font(options: &FontOptions<'_>) -> Result<FontResult> {
    let mut font = LogFontW {
        lfheight: options.height.unwrap_or(0),
        lfwidth: options.width.unwrap_or(0),
        lfescapement: options.escapement.unwrap_or(0),
        lforientation: options.orientation.unwrap_or(0),
        lfweight: options.weight.unwrap_or(0),
        lfitalic: options.italic as u8,
        lfunderline: options.underline as u8,
        lfstrikeout: options.strike_out as u8,
        lfcharset: options.charset.unwrap_or(1),
        lfoutprecision: options.out_precision.unwrap_or(0),
        lfclipprecision: options.clip_precision.unwrap_or(0),
        lfquality: options.quality.unwrap_or(0),
        lfpitchandfamily: options.pitch_and_family.unwrap_or(0),
        lffacename: [0u16; FACE_UNITS],
    };

    if let Some(family) = options.family {
        let wide = to_wide(family);
        let length = wide.len().min(FACE_UNITS - 1);
        font.lffacename[..length].copy_from_slice(&wide[..length]);
    }

    if options.height.is_none() {
        if let Some(points) = options.size {
            font.lfheight = height_from_points(points);
        }
    }

    let mut colorref = 0u32;

    if let Some(text) = options.color {
        colorref = parse_color(text)?;
    }

    let mut style_buffer = options
        .style
        .map(to_wide)
        .unwrap_or_else(|| vec![0u16; 64]);

    let mut request = ChooseFontW {
        cbsize: std::mem::size_of::<ChooseFontW>() as u32,
        hwndowner: options.owner,
        hdc: 0,
        lplogfont: &mut font,
        ipointsize: options
            .size
            .map(|points| (points * 10.0).round() as i32)
            .unwrap_or(0),
        flags: build_flags(options),
        rgbcolors: colorref,
        lcustdata: 0,
        lpfnhook: 0,
        lptemplatename: std::ptr::null(),
        hinstance: 0,
        lpszstyle: if options.use_style {
            style_buffer.as_mut_ptr()
        } else {
            std::ptr::null_mut()
        },
        nfonttype: 0,
        alignment: 0,
        nsizemin: options.size_min.unwrap_or(0),
        nsizemax: options.size_max.unwrap_or(0),
    };

    let accepted = unsafe { ChooseFontW(&mut request) };

    if accepted == 0 {
        if let Some(message) = comm_dialog_cancelled() {
            return Err(anyhow::anyhow!(message));
        }

        return Ok(FontResult {
            cancelled: true,
            family: String::new(),
            size_points: 0,
            size_tenths: 0,
            weight: 0,
            italic: false,
            underline: false,
            strike_out: false,
            charset: 0,
            colorref: 0,
            style: String::new(),
            font,
        });
    }

    let family = from_wide_n(font.lffacename.as_ptr(), FACE_UNITS);
    let size_tenths = request.ipointsize;
    let style = if options.use_style {
        from_wide_n(style_buffer.as_ptr(), style_buffer.len())
    } else {
        String::new()
    };

    Ok(FontResult {
        cancelled: false,
        family,
        size_points: size_tenths / 10,
        size_tenths,
        weight: font.lfweight,
        italic: font.lfitalic != 0,
        underline: font.lfunderline != 0,
        strike_out: font.lfstrikeout != 0,
        charset: font.lfcharset,
        colorref: request.rgbcolors & 0x00FF_FFFF,
        style,
        font,
    })
}
