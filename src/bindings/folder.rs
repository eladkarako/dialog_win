use std::ffi::c_void;

use anyhow::Result;
use clap::ValueEnum;

use super::file::{Api as FileApi, FileOptions, Kind, show_modern};
use super::{
    Report, State, co_task_free, com_initialize, from_wide,
    from_wide_n, hresult_text, to_wide,
};

#[link(name = "user32")]
unsafe extern "system" {
    fn SendMessageW(
        hwnd: isize,
        msg: u32,
        wparam: isize,
        lparam: isize,
    ) -> isize;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(lpi: *const BrowseInfoW) -> isize;

    fn SHGetPathFromIDListEx(
        pidl: *const c_void,
        path: *mut u16,
        cchpath: u32,
        opts: u32,
    ) -> i32;

    fn SHParseDisplayName(
        name: *const u16,
        pbc: *mut c_void,
        pidl: *mut *mut c_void,
        sfgao_in: u64,
        sfgao_out: *mut u64,
    ) -> i32;
}

/// Which Windows entry point a `folder` command should use.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum FolderApi {
    /// Call `SHBrowseForFolderW`.
    #[value(
        name = "browse-for-folder",
        help = "Classic shell folder browser"
    )]
    BrowseForFolder,

    /// Call `IFileOpenDialog` with `FOS_PICKFOLDERS`.
    #[value(
        name = "file-open-dialog",
        help = "Modern Vista+ folder picker"
    )]
    FileOpenDialog,
}

impl FolderApi {
    /// Returns the name reported as `api:` on stderr.
    pub fn as_str(self) -> &'static str {
        match self {
            FolderApi::BrowseForFolder => "browse-for-folder-w",
            FolderApi::FileOpenDialog => "file-open-dialog",
        }
    }
}

/// A callback the classic browser calls while it runs.
type BrowseCallback = unsafe extern "system" fn(
    hwnd: isize,
    message: u32,
    lparam: isize,
    data: isize,
) -> i32;

/// `BROWSEINFOW`, the structure behind
/// `SHBrowseForFolderW`.
#[repr(C)]
struct BrowseInfoW {
    hwndowner: isize,
    pidlroot: *const c_void,
    pszdisplayname: *mut u16,
    lptitle: *const u16,
    ulflags: u32,
    lpfn: Option<BrowseCallback>,
    lparam: isize,
    iimage: i32,
}

/// Context handed to the browse callback; it lives on the stack of
/// the calling function for as long as the dialog runs.
struct BrowseContext {
    status: *const u16,
}

/// `BFFM_INITIALIZED`: sent once the browse dialog is ready.
const BFFM_INITIALIZED: u32 = 0x0001;

/// `BFFM_SETSTATUSTEXT`: sets the text of the status bar.
const BFFM_SETSTATUSTEXT: u32 = 0x0046;

/// Places the requested status text in the browser status bar.
///
/// Registered through `BROWSEINFOW::lpfn`, so it only runs while the
/// modal dialog is on the stack and the context stays alive.
unsafe extern "system" fn browse_callback(
    hwnd: isize,
    message: u32,
    _lparam: isize,
    data: isize,
) -> i32 {
    if message == BFFM_INITIALIZED && data != 0 {
        // The callback runs inside the dialog's own stack frame,
        // so the context is still alive here.
        unsafe {
            let context = &*(data as *const BrowseContext);

            if !context.status.is_null() {
                SendMessageW(
                    hwnd,
                    BFFM_SETSTATUSTEXT,
                    0,
                    context.status as isize,
                );
            }
        }
    }

    0
}

/// Options passed to the safe folder-picker wrapper.
pub struct FolderOptions<'a> {
    /// Classic or modern implementation.
    pub api: FolderApi,
    /// Caption shown in the dialog title bar.
    pub title: Option<&'a str>,
    /// Directory the browser starts in; `None` opens the desktop.
    pub root: Option<&'a str>,
    /// Status-bar text of the classic browser.
    pub status: Option<&'a str>,
    /// `BIF_EDITBOX`: edit box instead of a label.
    pub editbox: bool,
    /// `BIF_NEWDIALOGSTYLE`: explorer-style dialog.
    pub new_dialog_style: bool,
    /// `BIF_NONEWFOLDERBUTTON`: hide the New Folder button.
    pub none_new_folder_button: bool,
    /// `BIF_DONTGOBELOWDOMAIN`: stay in the domain.
    pub dont_go_below_domain: bool,
    /// `BIF_RETURNFSANCESTORS`: allow file-system ancestors.
    pub return_fs_ancestors: bool,
    /// `BIF_NOTRANSLATETARGETS`: do not resolve shortcuts.
    pub notranslate_targets: bool,
    /// `BIF_BROWSEINCLUDEFILES`: files appear in the list.
    pub browse_include_files: bool,
    /// `BIF_UAHINT`: show a hint instead of the status bar.
    pub uahint: bool,
    /// `BIF_SHAREABLE`: browse network shares only.
    pub shareable: bool,
    /// `BIF_BROWSEFORCOMPUTER`: only computers are accepted.
    pub browse_for_computer: bool,
    /// `BIF_BROWSEFORPRINTER`: only printers are accepted.
    pub browse_for_printer: bool,
    /// `BIF_BROWSEINCLUDEURLS`: URLs appear in the list.
    pub browse_include_urls: bool,
    /// `BIF_BROWSEFILEJUNCTIONS`: file junctions appear.
    pub browse_file_junctions: bool,
    /// `BIF_VALIDATE`: validate what the user typed.
    pub validate: bool,
    /// `BIF_RETURNONLYFSDIRS`: only real directories.
    pub return_only_fs_dirs: bool,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Additional `BIF_` bits OR-ed into the flags.
    pub extra_flags: u32,
    /// Allow selecting more than one folder (modern only).
    pub multiselect: bool,
    /// Directory the modern picker starts in (modern only).
    pub initial_dir: Option<&'a str>,
    /// Additional `FOS_` bits OR-ed into the modern flags.
    pub extra_modern_flags: u32,
}

impl FolderOptions<'_> {
    /// Builds the `BIF_` flag word for the classic browser.
    fn browse_flags(&self) -> u32 {
        let mut flags = 0u32;

        if self.return_only_fs_dirs {
            flags |= 0x0000_0001;
        }
        if self.dont_go_below_domain {
            flags |= 0x0000_0002;
        }
        if self.status.is_some() {
            flags |= 0x0000_0004;
        }
        if self.return_fs_ancestors {
            flags |= 0x0000_0008;
        }
        if self.editbox {
            flags |= 0x0000_0010;
        }
        if self.validate {
            flags |= 0x0000_0020;
        }
        if self.new_dialog_style {
            flags |= 0x0000_0040;
        }
        if self.browse_include_urls {
            flags |= 0x0000_0080;
        }
        if self.uahint {
            flags |= 0x0000_0100;
        }
        if self.none_new_folder_button {
            flags |= 0x0000_0200;
        }
        if self.notranslate_targets {
            flags |= 0x0000_0400;
        }
        if self.browse_for_computer {
            flags |= 0x0000_1000;
        }
        if self.browse_for_printer {
            flags |= 0x0000_2000;
        }
        if self.browse_include_files {
            flags |= 0x0000_4000;
        }
        if self.shareable {
            flags |= 0x0000_8000;
        }
        if self.browse_file_junctions {
            flags |= 0x0001_0000;
        }

        flags | self.extra_flags
    }
}

/// Result returned after the user picks a folder.
#[derive(Debug)]
pub struct FolderResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// Chosen folder path(s).
    pub paths: Vec<String>,
    /// Name the classic browser wrote to `pszDisplayName`.
    pub display_name: String,
}

impl Report for FolderResult {
    fn api(&self) -> &'static str {
        self.api
    }

    fn state(&self) -> State {
        if self.paths.is_empty() {
            State::Cancel
        } else {
            State::Ok
        }
    }

    fn value(&self) -> String {
        self.paths.join("\n")
    }

    fn info(&self) -> String {
        format!(
            "dialog closed; api={}, selected={}",
            self.api,
            self.paths.len()
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let mut lines = Vec::new();

        for path in &self.paths {
            lines.push(("path", path.clone()));
        }

        if !self.display_name.is_empty() {
            lines.push(("display-name", self.display_name.clone()));
        }

        lines
    }
}

/// Resolves a starting directory into a shell item id list.
///
/// `None` means the desktop root, which the classic API takes as a
/// null pointer. The caller owns the returned list and must free it.
fn root_pidl(root: Option<&str>) -> Result<Option<*mut c_void>> {
    let Some(path) = root else {
        return Ok(None);
    };

    let wide = to_wide(path);
    let mut pidl: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        SHParseDisplayName(
            wide.as_ptr(),
            std::ptr::null_mut(),
            &mut pidl,
            0,
            std::ptr::null_mut(),
        )
    };

    if hr < 0 || pidl.is_null() {
        return Err(anyhow::anyhow!(
            "SHParseDisplayName('{}') failed: {}",
            path,
            hresult_text(hr)
        ));
    }

    Ok(Some(pidl))
}

/// Turns an item id list into a file-system path.
fn pidl_path(pidl: *const c_void) -> Result<String> {
    let mut buffer = vec![0u16; 4096];
    let accepted = unsafe {
        SHGetPathFromIDListEx(
            pidl,
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    };

    if accepted == 0 {
        return Err(anyhow::anyhow!(
            "SHGetPathFromIDListEx failed: {}",
            super::os_error_text()
        ));
    }

    Ok(from_wide(buffer.as_ptr()))
}

/// Runs the classic `SHBrowseForFolderW`.
fn show_browse(options: &FolderOptions<'_>) -> Result<FolderResult> {
    // The explorer-style browser needs an apartment.
    let _guard = com_initialize()?;

    let root = root_pidl(options.root)?;
    let title = options.title.map(to_wide);
    let status = options.status.map(to_wide);
    let mut display_name = vec![0u16; 260];

    let context = BrowseContext {
        status: status
            .as_ref()
            .map(|buffer| buffer.as_ptr())
            .unwrap_or(std::ptr::null()),
    };

    let request = BrowseInfoW {
        hwndowner: options.owner,
        pidlroot: root
            .map(|pidl| pidl as *const c_void)
            .unwrap_or(std::ptr::null()),
        pszdisplayname: display_name.as_mut_ptr(),
        lptitle: title
            .as_ref()
            .map(|buffer| buffer.as_ptr())
            .unwrap_or(std::ptr::null()),
        ulflags: options.browse_flags(),
        lpfn: if options.status.is_some() {
            Some(browse_callback)
        } else {
            None
        },
        lparam: &context as *const BrowseContext as isize,
        iimage: 0,
    };

    let pidl = unsafe { SHBrowseForFolderW(&request) };

    if let Some(root) = root {
        co_task_free(root);
    }

    if pidl == 0 {
        return Ok(FolderResult {
            api: options.api.as_str(),
            paths: Vec::new(),
            display_name: String::new(),
        });
    }

    let path = pidl_path(pidl as *const c_void);
    co_task_free(pidl as *mut c_void);

    let path = path?;
    let name =
        from_wide_n(display_name.as_ptr(), display_name.len());

    Ok(FolderResult {
        api: options.api.as_str(),
        paths: vec![path],
        display_name: name,
    })
}

/// Builds the modern picker options from the folder options.
fn modern_file_options<'a>(
    options: &'a FolderOptions<'_>
) -> FileOptions<'a> {
    FileOptions {
        kind: Kind::Open,
        api: FileApi::Modern,
        label: options.api.as_str(),
        title: options.title,
        filters: &[],
        filter_index: 0,
        initial_dir: options.initial_dir.or(options.root),
        filename: None,
        default_ext: None,
        owner: options.owner,
        multiselect: options.multiselect,
        pick_folders: true,
        readonly: false,
        hide_readonly: false,
        no_explorer: false,
        no_long_names: false,
        long_names: false,
        overwrite_prompt: false,
        create_prompt: false,
        path_must_exist: false,
        file_must_exist: false,
        no_change_dir: false,
        no_validate: false,
        share_aware: false,
        no_readonly_return: false,
        no_test_file_create: false,
        no_dereference_links: false,
        dont_add_to_recent: false,
        force_show_hidden: false,
        strict_file_types: false,
        force_filesystem: true,
        all_non_storage_items: false,
        hide_mru_places: false,
        hide_pinned_places: false,
        ok_button_label: None,
        set_flags: None,
        extra_flags: options.extra_modern_flags,
    }
}

/// Runs the modern `IFileOpenDialog` in folder mode.
fn show_modern_folder(
    options: &FolderOptions<'_>
) -> Result<FolderResult> {
    let file_options = modern_file_options(options);
    let result = show_modern(&file_options)?;

    Ok(FolderResult {
        api: options.api.as_str(),
        paths: result.paths,
        display_name: String::new(),
    })
}

/// Displays the folder picker selected by `options`.
pub fn show_folder(
    options: &FolderOptions<'_>
) -> Result<FolderResult> {
    match options.api {
        FolderApi::BrowseForFolder => show_browse(options),
        FolderApi::FileOpenDialog => show_modern_folder(options),
    }
}
