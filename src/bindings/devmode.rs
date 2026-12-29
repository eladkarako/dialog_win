use super::from_wide_n;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(hmem: isize) -> *mut u8;

    fn GlobalUnlock(hmem: isize) -> i32;

    fn GlobalFree(hmem: isize) -> isize;
}

/// `DEVNAMES`, the printer name block returned by the print
/// dialogs.
#[repr(C)]
#[derive(Default)]
pub struct DevNames {
    /// Byte offset of the driver name.
    pub driver_offset: u16,
    /// Byte offset of the device name.
    pub device_offset: u16,
    /// Byte offset of the output name.
    pub output_offset: u16,
    /// `DN_DEFAULTPRN` when the default printer was used.
    pub default_flag: u16,
}

/// `DEVMODEW`, read from an `hDevMode` block.
///
/// The union after `dmFields` is reproduced as the eight `short`
/// members it holds on every Windows version.
#[repr(C)]
#[derive(Debug)]
pub struct DevMode {
    device_name: [u16; 32],
    spec_version: u16,
    driver_version: u16,
    size: u16,
    driver_extra: u16,
    fields: u32,
    orientation: i16,
    paper_size: i16,
    paper_length: i16,
    paper_width: i16,
    scale: i16,
    copies: i16,
    default_source: i16,
    print_quality: i16,
    color: i16,
    duplex: i16,
    y_resolution: i16,
    tt_option: i16,
    collate: i16,
    form_name: [u16; 32],
    log_pixels: u16,
    bits_per_pel: u32,
    pels_width: u32,
    pels_height: u32,
    display_flags: u32,
    display_frequency: u32,
    icm_method: u32,
    icm_intent: u32,
    media_type: u32,
    dither_type: u32,
    reserved1: u32,
    reserved2: u32,
    panning_width: u32,
    panning_height: u32,
}

/// Snapshot of the `DEVMODE` members this tool reports.
#[derive(Debug, Default)]
pub struct DevModeInfo {
    /// `DM_PAPERSIZE`.
    pub paper_size: Option<i16>,
    /// `DM_PAPERLENGTH`.
    pub paper_length: Option<i16>,
    /// `DM_PAPERWIDTH`.
    pub paper_width: Option<i16>,
    /// `DM_ORIENTATION`.
    pub orientation: Option<i16>,
    /// `DM_COPIES`.
    pub copies: Option<i16>,
    /// `DM_COLLATE`.
    pub collate: Option<bool>,
    /// `DM_COLOR`.
    pub color: Option<bool>,
    /// `DM_DUPLEX`.
    pub duplex: Option<i16>,
    /// `DM_PRINTQUALITY`.
    pub print_quality: Option<i16>,
    /// `DM_MEDIATYPE`.
    pub media_type: Option<u32>,
    /// `DM_FORMNAME`.
    pub form_name: String,
    /// `DM_LOGPIXELS`.
    pub log_pixels: Option<u16>,
    /// `DM_BITSPERPEL`.
    pub bits_per_pel: Option<u32>,
    /// `DM_PELSWIDTH`.
    pub pels_width: Option<u32>,
    /// `DM_PELSHEIGHT`.
    pub pels_height: Option<u32>,
    /// `DM_SCALE`.
    pub scale: Option<i16>,
    /// `DM_DEFAULTSOURCE`.
    pub default_source: Option<i16>,
    /// `DM_YRESOLUTION`.
    pub y_resolution: Option<i16>,
}

/// Reads a nul-terminated string at a byte offset of a locked block.
fn read_at(
    base: *const u8,
    offset: u16,
) -> String {
    if offset == 0 {
        return String::new();
    }

    let pointer = unsafe { base.add(offset as usize) } as *const u16;
    from_wide_n(pointer, 256)
}

/// Reads the printer names out of a `DEVNAMES` block.
///
/// Returns the driver, device, and output names, or `None` when the
/// handle is null or cannot be locked.
pub fn read_dev_names(
    handle: isize
) -> Option<(String, String, String)> {
    if handle == 0 {
        return None;
    }

    let base = unsafe { GlobalLock(handle) };

    if base.is_null() {
        return None;
    }

    let header = unsafe { &*(base as *const DevNames) };
    let driver = read_at(base, header.driver_offset);
    let device = read_at(base, header.device_offset);
    let output = read_at(base, header.output_offset);
    unsafe { GlobalUnlock(handle) };

    Some((driver, device, output))
}

/// Reads the printer settings out of a `DEVMODE` block.
///
/// Every member is reported only when its `dmFields` bit is set, so
/// an untouched block yields an empty snapshot.
pub fn read_dev_mode(handle: isize) -> DevModeInfo {
    let mut info = DevModeInfo::default();

    if handle == 0 {
        return info;
    }

    let base = unsafe { GlobalLock(handle) };

    if base.is_null() {
        return info;
    }

    let mode = unsafe { &*(base as *const DevMode) };
    let fields = mode.fields;

    if fields & 0x0000_0002 != 0 {
        info.paper_size = Some(mode.paper_size);
    }
    if fields & 0x0000_0004 != 0 {
        info.paper_length = Some(mode.paper_length);
    }
    if fields & 0x0000_0008 != 0 {
        info.paper_width = Some(mode.paper_width);
    }
    if fields & 0x0000_0001 != 0 {
        info.orientation = Some(mode.orientation);
    }
    if fields & 0x0000_0100 != 0 {
        info.copies = Some(mode.copies);
    }
    if fields & 0x0000_8000 != 0 {
        info.collate = Some(mode.collate != 0);
    }
    if fields & 0x0000_0800 != 0 {
        info.color = Some(mode.color != 0);
    }
    if fields & 0x0000_1000 != 0 {
        info.duplex = Some(mode.duplex);
    }
    if fields & 0x0000_0400 != 0 {
        info.print_quality = Some(mode.print_quality);
    }
    if fields & 0x0200_0000 != 0 {
        info.media_type = Some(mode.media_type);
    }
    if fields & 0x0001_0000 != 0 {
        info.form_name = from_wide_n(mode.form_name.as_ptr(), 32);
    }
    if fields & 0x0002_0000 != 0 {
        info.log_pixels = Some(mode.log_pixels);
    }
    if fields & 0x0004_0000 != 0 {
        info.bits_per_pel = Some(mode.bits_per_pel);
    }
    if fields & 0x0008_0000 != 0 {
        info.pels_width = Some(mode.pels_width);
    }
    if fields & 0x0010_0000 != 0 {
        info.pels_height = Some(mode.pels_height);
    }
    if fields & 0x0000_0010 != 0 {
        info.scale = Some(mode.scale);
    }
    if fields & 0x0000_0200 != 0 {
        info.default_source = Some(mode.default_source);
    }
    if fields & 0x0000_2000 != 0 {
        info.y_resolution = Some(mode.y_resolution);
    }

    unsafe { GlobalUnlock(handle) };
    info
}

/// Reads and releases the two blocks a print dialog allocated.
///
/// The blocks are freed even when the caller only needs one of them,
/// so a dialog never leaks its global memory.
pub fn free_blocks(
    hdevmode: isize,
    hdevnames: isize,
) -> (DevModeInfo, Option<(String, String, String)>) {
    let mode = read_dev_mode(hdevmode);
    let names = read_dev_names(hdevnames);

    if hdevmode != 0 {
        unsafe { GlobalFree(hdevmode) };
    }
    if hdevnames != 0 {
        unsafe { GlobalFree(hdevnames) };
    }

    (mode, names)
}

/// Turns the snapshot into `key:value` data lines.
///
/// Members the driver did not fill in are skipped, so a sparse
/// `DEVMODE` produces a short list instead of zeroes.
pub fn dev_mode_lines(
    info: &DevModeInfo
) -> Vec<(&'static str, String)> {
    let mut lines: Vec<(&'static str, String)> = Vec::new();

    let mut push = |key: &'static str, value: Option<String>| {
        if let Some(value) = value {
            lines.push((key, value));
        }
    };

    push("paper-size", info.paper_size.map(|v| v.to_string()));
    push("paper-length", info.paper_length.map(|v| v.to_string()));
    push("paper-width", info.paper_width.map(|v| v.to_string()));
    push("orientation", info.orientation.map(|v| v.to_string()));
    push("devmode-copies", info.copies.map(|v| v.to_string()));
    push(
        "devmode-collate",
        info.collate
            .map(|v| if v { "1" } else { "0" }.to_string()),
    );
    push(
        "color",
        info.color
            .map(|v| if v { "1" } else { "0" }.to_string()),
    );
    push("duplex", info.duplex.map(|v| v.to_string()));
    push(
        "print-quality",
        info.print_quality
            .map(|v| v.to_string()),
    );
    push("media-type", info.media_type.map(|v| v.to_string()));
    push("log-pixels", info.log_pixels.map(|v| v.to_string()));
    push("bits-per-pel", info.bits_per_pel.map(|v| v.to_string()));
    push("pels-width", info.pels_width.map(|v| v.to_string()));
    push("pels-height", info.pels_height.map(|v| v.to_string()));
    push("scale", info.scale.map(|v| v.to_string()));
    push(
        "default-source",
        info.default_source
            .map(|v| v.to_string()),
    );
    push("y-resolution", info.y_resolution.map(|v| v.to_string()));

    if !info.form_name.is_empty() {
        lines.push(("form", info.form_name.clone()));
    }

    lines
}
