use anyhow::Result;

use super::{Report, State, hresult_text, to_wide};

#[link(name = "shell32")]
unsafe extern "system" {
    // The export carries no `W` suffix: `OPENASINFO` always
    // uses wide characters.
    fn SHOpenWithDialog(
        hwndparent: isize,
        posi: *const OpenAsInfoW,
    ) -> i32;
}

/// `OPENASINFO`, the structure behind `SHOpenWithDialog`.
#[repr(C)]
struct OpenAsInfoW {
    pcszfile: *const u16,
    pcszclass: *const u16,
    oaifinflags: u32,
}

/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: the user backed out.
const CANCELLED: i32 = 0x8007_04C7u32 as i32;

/// Options passed to the safe open-with wrapper.
pub struct OpenWithOptions<'a> {
    /// File the dialog acts on.
    pub file: &'a str,
    /// ProgId of an already known class, when there is one.
    pub class: Option<&'a str>,
    /// `OAIF_ALLOW_REGISTRATION`: offer unknown programs.
    pub allow_registration: bool,
    /// `OAIF_REGISTER_EXT`: register the chosen extension.
    pub register_ext: bool,
    /// `OAIF_EXEC`: run the chosen program immediately.
    pub exec: bool,
    /// `OAIF_FORCE_REGISTRATION`: always register the choice.
    pub force_registration: bool,
    /// `OAIF_HIDE_REGISTRATION`: hide the register check box.
    pub hide_registration: bool,
    /// `OAIF_URL_PROTOCOL`: the name is a URL protocol.
    pub url_protocol: bool,
    /// `OAIF_FILE_IS_URI`: the name is a URI.
    pub file_is_uri: bool,
    /// Additional `OAIF_` bits OR-ed into the flags.
    pub extra_flags: u32,
}

/// Result returned after the dialog closes.
#[derive(Debug)]
pub struct OpenWithResult {
    /// `true` when the user dismissed the dialog.
    pub cancelled: bool,
    /// File the dialog acted on.
    pub file: String,
    /// Class the dialog acted on, when one was given.
    pub class: String,
    /// Flag word the dialog was called with.
    pub flags: u32,
}

impl Report for OpenWithResult {
    fn api(&self) -> &'static str {
        "sh-open-with-dialog"
    }

    fn state(&self) -> State {
        if self.cancelled {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.file.clone()
    }

    fn info(&self) -> String {
        if self.cancelled {
            return "dialog closed; \
                    api=sh-open-with-dialog, cancelled"
                .to_string();
        }

        format!(
            "dialog closed; api=sh-open-with-dialog, \
             file={}",
            self.file
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let lines = vec![
            ("file", self.file.clone()),
            ("class", self.class.clone()),
            ("flags", format!("0x{:08X}", self.flags)),
            ("allow-registration", bit(self.flags, 0x0000_0001)),
            ("register-ext", bit(self.flags, 0x0000_0002)),
            ("exec", bit(self.flags, 0x0000_0004)),
            ("force-registration", bit(self.flags, 0x0000_0008)),
            ("hide-registration", bit(self.flags, 0x0000_0020)),
            ("url-protocol", bit(self.flags, 0x0000_0040)),
            ("file-is-uri", bit(self.flags, 0x0000_0080)),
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

/// Builds the `OAIF_` flag word from the validated options.
fn build_flags(options: &OpenWithOptions<'_>) -> u32 {
    let mut flags = 0u32;

    if options.allow_registration {
        flags |= 0x0000_0001;
    }
    if options.register_ext {
        flags |= 0x0000_0002;
    }
    if options.exec {
        flags |= 0x0000_0004;
    }
    if options.force_registration {
        flags |= 0x0000_0008;
    }
    if options.hide_registration {
        flags |= 0x0000_0020;
    }
    if options.url_protocol {
        flags |= 0x0000_0040;
    }
    if options.file_is_uri {
        flags |= 0x0000_0080;
    }

    flags | options.extra_flags
}

/// Displays the Windows "open with" dialog.
pub fn show_open_with(
    options: &OpenWithOptions<'_>
) -> Result<OpenWithResult> {
    let file = to_wide(options.file);
    let class = options.class.map(to_wide);
    let flags = build_flags(options);

    let request = OpenAsInfoW {
        pcszfile: file.as_ptr(),
        pcszclass: class
            .as_ref()
            .map(|buffer| buffer.as_ptr())
            .unwrap_or(std::ptr::null()),
        oaifinflags: flags,
    };

    let hr = unsafe { SHOpenWithDialog(0, &request) };

    if hr == CANCELLED {
        return Ok(OpenWithResult {
            cancelled: true,
            file: options.file.to_string(),
            class: options
                .class
                .unwrap_or_default()
                .to_string(),
            flags,
        });
    }

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "SHOpenWithDialog failed: {}",
            hresult_text(hr)
        ));
    }

    Ok(OpenWithResult {
        cancelled: false,
        file: options.file.to_string(),
        class: options
            .class
            .unwrap_or_default()
            .to_string(),
        flags,
    })
}
