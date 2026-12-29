use std::ffi::c_void;
use std::path::Path;

use anyhow::Result;
use clap::ValueEnum;

use super::{
    CLSID_FILE_OPEN_DIALOG, CLSID_FILE_SAVE_DIALOG, Guid,
    IID_I_FILE_DIALOG, IID_ISHELL_ITEM, Report, State, co_create,
    co_task_free, com_initialize, from_wide, hresult_text, to_wide,
};

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(lpopfn: *mut OpenFileNameW) -> i32;

    fn GetSaveFileNameW(lpopfn: *mut OpenFileNameW) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(
        pszpath: *const u16,
        pbc: *mut c_void,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

/// Which half of the file-dialog family is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Pick an existing file (`GetOpenFileNameW` / open dialog).
    Open,

    /// Pick a name for a new file (`GetSaveFileNameW` / save
    /// dialog).
    Save,
}

/// Which Windows entry point an `open` command should use.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum OpenApi {
    /// Call `GetOpenFileNameW`.
    #[value(
        name = "get-open-file-name",
        help = "Classic wide-character open dialog"
    )]
    GetOpenFileName,

    /// Call `IFileOpenDialog`.
    #[value(
        name = "file-open-dialog",
        help = "Modern Vista+ COM open dialog"
    )]
    FileOpenDialog,
}

/// Which Windows entry point a `save` command should use.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum SaveApi {
    /// Call `GetSaveFileNameW`.
    #[value(
        name = "get-save-file-name",
        help = "Classic wide-character save dialog"
    )]
    GetSaveFileName,

    /// Call `IFileSaveDialog`.
    #[value(
        name = "file-save-dialog",
        help = "Modern Vista+ COM save dialog"
    )]
    FileSaveDialog,
}

/// Internal selection of the classic or the modern implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    /// The `Get*FileNameW` pair from `comdlg32`.
    Classic,

    /// The `IFileDialog` pair from `shell32`.
    Modern,
}

/// One entry of the file-type filter list.
///
/// The command line spells a filter as `Name|*.ext;*.ext2`, which is
/// translated to the double-null buffer of the classic API and to a
/// `COMDLG_FILTERSPEC` pair of the modern API.
#[derive(Clone, Debug)]
pub struct Filter {
    /// Text shown in the filter drop-down.
    pub name: String,
    /// Semicolon-separated wildcard list.
    pub patterns: String,
}

impl Filter {
    /// Parses `Name|*.ext` (or just `Name`, which matches anything).
    pub fn parse(text: &str) -> Filter {
        match text.split_once('|') {
            Some((name, patterns)) => Filter {
                name: name.trim().to_string(),
                patterns: patterns.trim().to_string(),
            },
            None => Filter {
                name: text.trim().to_string(),
                patterns: "*".to_string(),
            },
        }
    }

    /// Returns the label shown by the classic dialog.
    ///
    /// Windows convention appends the patterns in parentheses unless
    /// the caller already did.
    fn display_name(&self) -> String {
        if self.name.contains('(') {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.patterns)
        }
    }
}

/// Options passed to the safe file-dialog wrapper.
pub struct FileOptions<'a> {
    /// Open or save semantics.
    pub kind: Kind,
    /// Classic or modern implementation.
    pub api: Api,
    /// Name reported as `api:` on stderr.
    pub label: &'static str,
    /// Caption shown in the dialog title bar.
    pub title: Option<&'a str>,
    /// File-type filter list.
    pub filters: &'a [Filter],
    /// Initially selected filter, counted from one.
    pub filter_index: u32,
    /// Directory the dialog opens in.
    pub initial_dir: Option<&'a str>,
    /// File name the dialog starts with.
    pub filename: Option<&'a str>,
    /// Extension appended when the user omits one.
    pub default_ext: Option<&'a str>,
    /// Optional owner window handle (decimal or `0x` hexadecimal).
    pub owner: isize,
    /// Allow selecting more than one file.
    pub multiselect: bool,
    /// Pick a folder instead of a file (modern only).
    pub pick_folders: bool,
    /// Start with the read-only box checked (classic only).
    pub readonly: bool,
    /// Hide the read-only check box (classic only).
    pub hide_readonly: bool,
    /// Use the old non-explorer dialog (classic only).
    pub no_explorer: bool,
    /// Allow long file names only (classic only).
    pub no_long_names: bool,
    /// Force long file names (classic only).
    pub long_names: bool,
    /// Warn before overwriting an existing file.
    pub overwrite_prompt: bool,
    /// Prompt when the file does not exist.
    pub create_prompt: bool,
    /// Reject paths that do not exist.
    pub path_must_exist: bool,
    /// Reject names of files that do not exist.
    pub file_must_exist: bool,
    /// Keep the process working directory unchanged.
    pub no_change_dir: bool,
    /// Skip validation of file names.
    pub no_validate: bool,
    /// Continue when the network share is unavailable.
    pub share_aware: bool,
    /// Do not report read-only files as read-only.
    pub no_readonly_return: bool,
    /// Skip the test that creates the file first.
    pub no_test_file_create: bool,
    /// Return shortcuts instead of their targets.
    pub no_dereference_links: bool,
    /// Do not record the file in the recent list.
    pub dont_add_to_recent: bool,
    /// Include hidden and system files.
    pub force_show_hidden: bool,
    /// Restrict the dialog to the declared types (modern only).
    pub strict_file_types: bool,
    /// Only return items on the file system (modern only).
    pub force_filesystem: bool,
    /// Allow items that are not storage items (modern only).
    pub all_non_storage_items: bool,
    /// Hide the frequently-used list (modern only).
    pub hide_mru_places: bool,
    /// Hide the pinned list (modern only).
    pub hide_pinned_places: bool,
    /// Custom text of the OK button (modern only).
    pub ok_button_label: Option<&'a str>,
    /// Replace the computed flag word with this raw value.
    pub set_flags: Option<u32>,
    /// Additional flag bits OR-ed into the final word.
    pub extra_flags: u32,
}

/// Result returned after the user closes a file dialog.
#[derive(Debug)]
pub struct FileResult {
    /// Entry point that was called.
    pub api: &'static str,
    /// Selected path(s); one entry per selected file.
    pub paths: Vec<String>,
    /// Bare name of the first selection, without any directory.
    pub file_name: String,
    /// Directory that contains the selection.
    pub directory: String,
    /// Filter the user finally chose, counted from one.
    pub filter_index: u32,
    /// Filter label matching `filter_index`.
    pub filter_name: String,
}

impl Report for FileResult {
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
        if self.file_name.is_empty() {
            return format!(
                "dialog closed; api={}, selected={}",
                self.api,
                self.paths.len()
            );
        }

        format!(
            "dialog closed; api={}, file={}, selected={}",
            self.api,
            self.file_name,
            self.paths.len()
        )
    }

    fn data(&self) -> Vec<(&'static str, String)> {
        let mut lines = Vec::new();

        for path in &self.paths {
            lines.push(("path", path.clone()));
        }

        if !self.file_name.is_empty() {
            lines.push(("file-name", self.file_name.clone()));
        }

        lines.push(("count", self.paths.len().to_string()));
        lines.push(("directory", self.directory.clone()));
        lines.push(("filter", self.filter_index.to_string()));

        if !self.filter_name.is_empty() {
            lines.push(("filter-name", self.filter_name.clone()));
        }

        lines
    }
}

/// `OPENFILENAMEW`, the structure behind the classic pair.
#[repr(C)]
struct OpenFileNameW {
    cbsize: u32,
    hwndowner: isize,
    hinstance: isize,
    lpstrfilter: *const u16,
    lpstrcustomfilter: *mut u16,
    nmaxcustfilter: u32,
    nfilterindex: u32,
    lpstrfile: *mut u16,
    nmaxfile: u32,
    lpstrfiletitle: *mut u16,
    nmaxfiletitle: u32,
    lpstrinitialdir: *const u16,
    lpstrtitle: *const u16,
    flags: u32,
    nfileoffset: u16,
    nfileextension: u16,
    lpstrdefext: *const u16,
    lcustdata: isize,
    lpfnhook: usize,
    lptemplatename: *const u16,
    pvreserved: *mut c_void,
    dwreserved: u32,
    flagsex: u32,
}

/// `COMDLG_FILTERSPEC`, one filter entry of the modern dialog.
#[repr(C)]
struct FilterSpec {
    name: *const u16,
    spec: *const u16,
}

/// `IUnknown` as a typed vtable, used to release COM objects.
#[repr(C)]
struct UnknownVTable {
    query_interface: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

/// `IFileDialog` (inherits `IModalWindow::Show`).
#[repr(C)]
struct FileDialogVTable {
    query_interface: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    show: unsafe extern "system" fn(*mut c_void, isize) -> i32,
    set_file_types: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const FilterSpec,
    ) -> i32,
    set_file_type_index:
        unsafe extern "system" fn(*mut c_void, u32) -> i32,
    get_file_type_index:
        unsafe extern "system" fn(*mut c_void, *mut u32) -> i32,
    advise: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *mut u32,
    ) -> i32,
    unadvise: unsafe extern "system" fn(*mut c_void, u32) -> i32,
    set_options: unsafe extern "system" fn(*mut c_void, u32) -> i32,
    get_options:
        unsafe extern "system" fn(*mut c_void, *mut u32) -> i32,
    set_default_folder:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
    set_folder:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
    get_folder: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
    get_current_selection: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
    set_file_name:
        unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_file_name:
        unsafe extern "system" fn(*mut c_void, *mut u16) -> i32,
    set_title:
        unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    set_ok_button_label:
        unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    set_file_name_label:
        unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_result: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
    add_place: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
    ) -> i32,
    set_default_extension:
        unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    close: unsafe extern "system" fn(*mut c_void, i32) -> i32,
    set_client_guid:
        unsafe extern "system" fn(*mut c_void, *const Guid) -> i32,
    clear_client_data: unsafe extern "system" fn(*mut c_void) -> i32,
    set_filter:
        unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
}

/// `IFileOpenDialog` extends `IFileDialog` with the result list.
#[repr(C)]
struct FileOpenDialogVTable {
    /// The inherited `IFileDialog` slots.
    base: FileDialogVTable,
    get_results: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
    get_selected_items: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
}

/// `IShellItem`: one selected namespace item.
#[repr(C)]
struct ShellItemVTable {
    query_interface: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    bind_to_handler: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    get_parent: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
    get_display_name: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *mut *mut u16,
    ) -> i32,
    get_attributes:
        unsafe extern "system" fn(*mut c_void, u64, *mut u64) -> i32,
    compare: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
        *mut i32,
    ) -> i32,
}

/// `IShellItemArray`: the multi-selection result.
#[repr(C)]
struct ShellItemArrayVTable {
    query_interface: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    bind_to_handler: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    get_property_store: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *const Guid,
        *mut *mut c_void,
    ) -> i32,
    get_property_description_list: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        *const Guid,
        *mut *mut c_void,
    )
        -> i32,
    get_attributes: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u64,
        *mut u64,
    ) -> i32,
    get_count:
        unsafe extern "system" fn(*mut c_void, *mut u32) -> i32,
    get_at: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *mut *mut c_void,
    ) -> i32,
    enum_items: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut c_void,
    ) -> i32,
}

/// `SIGDN_FILESYSPATH`: request the full file-system path.
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`: the modern dialog was
/// dismissed.
const CANCELLED: i32 = 0x8007_04C7u32 as i32;

/// Number of UTF-16 units the classic dialog may write.
const BUFFER_UNITS: usize = 32 * 1024;

/// Returns the typed vtable of a COM object.
fn vtable<'a, V>(object: *mut c_void) -> &'a V {
    unsafe { &**(object as *const *const V) }
}

/// Releases a COM object when it is not null.
fn release(object: *mut c_void) {
    if object.is_null() {
        return;
    }

    unsafe {
        let table = &**(object as *const *const UnknownVTable);
        (table.release)(object);
    }
}

/// Reads a display name from a shell item as a file-system path.
///
/// The item is released on every path, so callers hand ownership
/// over completely.
fn item_path(item: *mut c_void) -> Result<String> {
    let mut name: *mut u16 = std::ptr::null_mut();
    let hr = unsafe {
        (vtable::<ShellItemVTable>(item).get_display_name)(
            item,
            SIGDN_FILESYSPATH,
            &mut name,
        )
    };

    if hr < 0 {
        release(item);
        return Err(anyhow::anyhow!(
            "GetDisplayName failed: {}",
            hresult_text(hr)
        ));
    }

    let path = from_wide(name);
    co_task_free(name as *mut c_void);
    release(item);

    Ok(path)
}

/// Builds the classic filter buffer: pairs of label and pattern
/// strings ended by an extra nul.
///
/// An empty list produces an empty buffer so the caller can pass a
/// null filter instead of a malformed one.
fn build_filter_buffer(filters: &[Filter]) -> Vec<u16> {
    if filters.is_empty() {
        return Vec::new();
    }

    let mut buffer = Vec::new();

    for filter in filters {
        buffer.extend(to_wide(&filter.display_name()));
        buffer.extend(to_wide(&filter.patterns));
    }

    buffer.push(0);
    buffer
}

/// Joins a directory and a file name with a Windows separator.
fn join_path(
    directory: &str,
    name: &str,
) -> String {
    if directory.ends_with('\\')
        || directory.ends_with('/')
        || directory.is_empty()
    {
        format!("{directory}{name}")
    } else {
        format!("{directory}\\{name}")
    }
}

/// Splits the classic dialog result buffer into full paths.
///
/// Explorer-style results separate the directory and the file names
/// with nuls; the classic style keeps one space-separated string and
/// marks the first file with `nfileoffset`.
fn parse_selection(
    buffer: &[u16],
    nfileoffset: u16,
    multiselect: bool,
) -> Vec<String> {
    let head_end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());

    if !multiselect || head_end == 0 {
        if head_end == 0 {
            return Vec::new();
        }

        return vec![String::from_utf16_lossy(&buffer[..head_end])];
    }

    let has_more =
        head_end + 1 < buffer.len() && buffer[head_end + 1] != 0;

    if has_more {
        let mut paths = Vec::new();
        let directory =
            String::from_utf16_lossy(&buffer[..head_end]);
        let mut start = head_end + 1;

        while start < buffer.len() && buffer[start] != 0 {
            let end = buffer[start..]
                .iter()
                .position(|unit| *unit == 0)
                .map(|offset| start + offset)
                .unwrap_or(buffer.len());
            let name = String::from_utf16_lossy(&buffer[start..end]);
            paths.push(join_path(&directory, &name));
            start = end + 1;
        }

        if !paths.is_empty() {
            return paths;
        }
    }

    if nfileoffset > 0 {
        let cut = (nfileoffset as usize).min(head_end);

        if cut > 1 {
            let directory =
                String::from_utf16_lossy(&buffer[..cut - 1]);
            let rest =
                String::from_utf16_lossy(&buffer[cut..head_end]);
            let names: Vec<&str> = rest
                .split(' ')
                .filter(|name| !name.is_empty())
                .collect();

            if !names.is_empty() {
                return names
                    .into_iter()
                    .map(|name| join_path(&directory.trim(), name))
                    .collect();
            }
        }
    }

    vec![String::from_utf16_lossy(&buffer[..head_end])]
}

/// Composes the classic `OFN_` flag word.
fn classic_flags(options: &FileOptions<'_>) -> u32 {
    let mut flags = if options.no_explorer {
        0
    } else {
        0x0008_0000 | 0x0080_0000
    };

    if options.readonly {
        flags |= 0x0000_0001;
    }
    if options.overwrite_prompt {
        flags |= 0x0000_0002;
    }
    if options.hide_readonly {
        flags |= 0x0000_0004;
    }
    if options.no_change_dir {
        flags |= 0x0000_0008;
    }
    if options.no_validate {
        flags |= 0x0000_0100;
    }
    if options.multiselect {
        flags |= 0x0000_0200;
    }
    if options.path_must_exist {
        flags |= 0x0000_0800;
    }
    if options.file_must_exist {
        flags |= 0x0000_1000;
    }
    if options.create_prompt {
        flags |= 0x0000_2000;
    }
    if options.share_aware {
        flags |= 0x0000_4000;
    }
    if options.no_readonly_return {
        flags |= 0x0000_8000;
    }
    if options.no_test_file_create {
        flags |= 0x0001_0000;
    }
    if options.no_long_names {
        flags |= 0x0004_0000;
    }
    if options.long_names {
        flags |= 0x0020_0000;
    }
    if options.no_dereference_links {
        flags |= 0x0010_0000;
    }
    if options.dont_add_to_recent {
        flags |= 0x0200_0000;
    }
    if options.force_show_hidden {
        flags |= 0x1000_0000;
    }

    match options.set_flags {
        Some(raw) => raw | options.extra_flags,
        None => flags | options.extra_flags,
    }
}

/// Returns the modern `FOS_` bits the caller asked for.
fn modern_bits(options: &FileOptions<'_>) -> u32 {
    let mut bits = 0u32;

    if options.multiselect {
        bits |= 0x0000_0200;
    }
    if options.pick_folders {
        bits |= 0x0000_0020;
    }
    if options.overwrite_prompt {
        bits |= 0x0000_0002;
    }
    if options.no_change_dir {
        bits |= 0x0000_0008;
    }
    if options.strict_file_types {
        bits |= 0x0000_0004;
    }
    if options.force_filesystem {
        bits |= 0x0000_0040;
    }
    if options.all_non_storage_items {
        bits |= 0x0000_0080;
    }
    if options.no_validate {
        bits |= 0x0000_0100;
    }
    if options.path_must_exist {
        bits |= 0x0000_0800;
    }
    if options.file_must_exist {
        bits |= 0x0000_1000;
    }
    if options.create_prompt {
        bits |= 0x0000_2000;
    }
    if options.share_aware {
        bits |= 0x0000_4000;
    }
    if options.no_readonly_return {
        bits |= 0x0000_8000;
    }
    if options.no_test_file_create {
        bits |= 0x0001_0000;
    }
    if options.hide_mru_places {
        bits |= 0x0002_0000;
    }
    if options.hide_pinned_places {
        bits |= 0x0004_0000;
    }
    if options.no_dereference_links {
        bits |= 0x0010_0000;
    }
    if options.dont_add_to_recent {
        bits |= 0x0200_0000;
    }
    if options.force_show_hidden {
        bits |= 0x1000_0000;
    }

    bits
}

/// Creates a shell item from a path, used to seed the initial
/// directory of the modern dialog.
fn shell_item(path: &str) -> Result<*mut c_void> {
    let wide = to_wide(path);
    let mut item: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        SHCreateItemFromParsingName(
            wide.as_ptr(),
            std::ptr::null_mut(),
            &IID_ISHELL_ITEM,
            &mut item,
        )
    };

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "SHCreateItemFromParsingName('{}') failed: {}",
            path,
            hresult_text(hr)
        ));
    }

    Ok(item)
}

/// Reads the chosen filter label for the result.
fn filter_name(
    filters: &[Filter],
    index: u32,
) -> String {
    if index == 0 {
        return String::new();
    }

    filters
        .get((index - 1) as usize)
        .map(|filter| filter.name.clone())
        .unwrap_or_default()
}

/// Derives the containing directory of the first selected path.
fn directory_of(paths: &[String]) -> String {
    paths
        .first()
        .map(|path| {
            Path::new(path)
                .parent()
                .map(|parent| parent.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

/// Derives the bare file name of the first selected path.
///
/// `GetOpenFileNameW` reports the same value through `nFileOffset`,
/// but deriving it from the path keeps the classic and the modern
/// dialog on one code path.
fn file_name_of(paths: &[String]) -> String {
    paths
        .first()
        .map(|path| {
            Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

/// Builds an empty (cancelled) result for the given entry point.
fn cancelled(label: &'static str) -> FileResult {
    FileResult {
        api: label,
        paths: Vec::new(),
        file_name: String::new(),
        directory: String::new(),
        filter_index: 0,
        filter_name: String::new(),
    }
}

/// Runs the classic `GetOpenFileNameW` or `GetSaveFileNameW`.
fn show_classic(options: &FileOptions<'_>) -> Result<FileResult> {
    let mut buffer = vec![0u16; BUFFER_UNITS];

    if let Some(name) = options.filename {
        let wide = to_wide(name);
        let length = wide.len().min(BUFFER_UNITS - 1);
        buffer[..length].copy_from_slice(&wide[..length]);
    }

    let filter_buffer = build_filter_buffer(options.filters);
    let title = options.title.map(to_wide);
    let initial_dir = options.initial_dir.map(to_wide);
    let default_ext = options.default_ext.map(to_wide);

    let mut request = OpenFileNameW {
        cbsize: std::mem::size_of::<OpenFileNameW>() as u32,
        hwndowner: options.owner,
        hinstance: 0,
        lpstrfilter: if filter_buffer.is_empty() {
            std::ptr::null()
        } else {
            filter_buffer.as_ptr()
        },
        lpstrcustomfilter: std::ptr::null_mut(),
        nmaxcustfilter: 0,
        nfilterindex: options.filter_index,
        lpstrfile: buffer.as_mut_ptr(),
        nmaxfile: buffer.len() as u32,
        lpstrfiletitle: std::ptr::null_mut(),
        nmaxfiletitle: 0,
        lpstrinitialdir: initial_dir
            .as_ref()
            .map(|value| value.as_ptr())
            .unwrap_or(std::ptr::null()),
        lpstrtitle: title
            .as_ref()
            .map(|value| value.as_ptr())
            .unwrap_or(std::ptr::null()),
        flags: classic_flags(options),
        nfileoffset: 0,
        nfileextension: 0,
        lpstrdefext: default_ext
            .as_ref()
            .map(|value| value.as_ptr())
            .unwrap_or(std::ptr::null()),
        lcustdata: 0,
        lpfnhook: 0,
        lptemplatename: std::ptr::null(),
        pvreserved: std::ptr::null_mut(),
        dwreserved: 0,
        flagsex: 0,
    };

    let accepted = unsafe {
        match options.kind {
            Kind::Open => GetOpenFileNameW(&mut request),
            Kind::Save => GetSaveFileNameW(&mut request),
        }
    };

    if accepted == 0 {
        return match super::comm_dialog_cancelled() {
            Some(message) => Err(anyhow::anyhow!(message)),
            None => Ok(cancelled(options.label)),
        };
    }

    let paths = parse_selection(
        &buffer,
        request.nfileoffset,
        options.multiselect,
    );
    let file_name = file_name_of(&paths);
    let directory = directory_of(&paths);
    let index = request.nfilterindex;

    Ok(FileResult {
        api: options.label,
        paths,
        file_name,
        directory,
        filter_index: index,
        filter_name: filter_name(options.filters, index),
    })
}

/// Applies every requested setting to an open dialog before it is
/// shown; the first failure aborts with the API name attached.
fn configure(
    dialog: *mut c_void,
    options: &FileOptions<'_>,
) -> Result<()> {
    let table = vtable::<FileDialogVTable>(dialog);

    if !options.filters.is_empty() {
        let names: Vec<Vec<u16>> = options
            .filters
            .iter()
            .map(|filter| to_wide(&filter.name))
            .collect();
        let patterns: Vec<Vec<u16>> = options
            .filters
            .iter()
            .map(|filter| to_wide(&filter.patterns))
            .collect();
        let specs: Vec<FilterSpec> = options
            .filters
            .iter()
            .enumerate()
            .map(|(index, _)| FilterSpec {
                name: names[index].as_ptr(),
                spec: patterns[index].as_ptr(),
            })
            .collect();

        let hr = unsafe {
            (table.set_file_types)(
                dialog,
                specs.len() as u32,
                specs.as_ptr(),
            )
        };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetFileTypes failed: {}",
                hresult_text(hr)
            ));
        }

        if options.filter_index > 0 {
            let hr = unsafe {
                (table.set_file_type_index)(
                    dialog,
                    options.filter_index,
                )
            };

            if hr < 0 {
                return Err(anyhow::anyhow!(
                    "SetFileTypeIndex failed: {}",
                    hresult_text(hr)
                ));
            }
        }
    }

    let requested = modern_bits(options);
    let mut current = 0u32;
    unsafe { (table.get_options)(dialog, &mut current) };

    let next = match options.set_flags {
        Some(raw) => raw | options.extra_flags,
        None => current | requested | options.extra_flags,
    };
    let hr = unsafe { (table.set_options)(dialog, next) };

    if hr < 0 {
        return Err(anyhow::anyhow!(
            "SetOptions failed: {}",
            hresult_text(hr)
        ));
    }

    if let Some(text) = options.title {
        let wide = to_wide(text);
        let hr = unsafe { (table.set_title)(dialog, wide.as_ptr()) };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetTitle failed: {}",
                hresult_text(hr)
            ));
        }
    }

    if let Some(text) = options.ok_button_label {
        let wide = to_wide(text);
        let hr = unsafe {
            (table.set_ok_button_label)(dialog, wide.as_ptr())
        };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetOkButtonLabel failed: {}",
                hresult_text(hr)
            ));
        }
    }

    if let Some(name) = options.filename {
        let wide = to_wide(name);
        let hr =
            unsafe { (table.set_file_name)(dialog, wide.as_ptr()) };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetFileName failed: {}",
                hresult_text(hr)
            ));
        }
    }

    if let Some(ext) = options.default_ext {
        let wide = to_wide(ext);
        let hr = unsafe {
            (table.set_default_extension)(dialog, wide.as_ptr())
        };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetDefaultExtension failed: {}",
                hresult_text(hr)
            ));
        }
    }

    if let Some(dir) = options.initial_dir {
        let item = shell_item(dir)?;
        let hr = unsafe { (table.set_folder)(dialog, item) };
        release(item);

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "SetFolder failed: {}",
                hresult_text(hr)
            ));
        }
    }

    Ok(())
}

/// Collects the paths the modern dialog returned.
fn collect(
    dialog: *mut c_void,
    options: &FileOptions<'_>,
) -> Result<Vec<String>> {
    let table = vtable::<FileDialogVTable>(dialog);
    let mut paths = Vec::new();

    if options.multiselect {
        let open = vtable::<FileOpenDialogVTable>(dialog);
        let mut array: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { (open.get_results)(dialog, &mut array) };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "GetResults failed: {}",
                hresult_text(hr)
            ));
        }

        if !array.is_null() {
            let list = vtable::<ShellItemArrayVTable>(array);
            let mut count = 0u32;
            let hr = unsafe { (list.get_count)(array, &mut count) };

            if hr < 0 {
                release(array);
                return Err(anyhow::anyhow!(
                    "GetCount failed: {}",
                    hresult_text(hr)
                ));
            }

            for index in 0..count {
                let mut item: *mut c_void = std::ptr::null_mut();
                let hr = unsafe {
                    (list.get_at)(array, index, &mut item)
                };

                if hr >= 0 && !item.is_null() {
                    if let Ok(path) = item_path(item) {
                        paths.push(path);
                    }
                }
            }
        }

        release(array);
    } else {
        let mut item: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { (table.get_result)(dialog, &mut item) };

        if hr < 0 {
            return Err(anyhow::anyhow!(
                "GetResult failed: {}",
                hresult_text(hr)
            ));
        }

        if !item.is_null() {
            if let Ok(path) = item_path(item) {
                paths.push(path);
            }
        }
    }

    Ok(paths)
}

/// Runs the modern `IFileOpenDialog` or `IFileSaveDialog`.
pub fn show_modern(options: &FileOptions<'_>) -> Result<FileResult> {
    let _guard = com_initialize()?;

    if options.multiselect && options.kind == Kind::Save {
        return Err(anyhow::anyhow!(
            "--multiselect is not supported by \
             --api file-save-dialog"
        ));
    }

    let clsid = match options.kind {
        Kind::Open => &CLSID_FILE_OPEN_DIALOG,
        Kind::Save => &CLSID_FILE_SAVE_DIALOG,
    };
    let dialog = co_create(clsid, &IID_I_FILE_DIALOG)?;

    if let Err(error) = configure(dialog, options) {
        release(dialog);
        return Err(error);
    }

    let table = vtable::<FileDialogVTable>(dialog);
    let hr = unsafe { (table.show)(dialog, options.owner) };

    if hr == CANCELLED {
        release(dialog);
        return Ok(cancelled(options.label));
    }

    if hr < 0 {
        release(dialog);
        return Err(anyhow::anyhow!(
            "IFileDialog::Show failed: {}",
            hresult_text(hr)
        ));
    }

    let paths = match collect(dialog, options) {
        Ok(paths) => paths,
        Err(error) => {
            release(dialog);
            return Err(error);
        }
    };

    let mut index = 0u32;
    unsafe {
        (table.get_file_type_index)(dialog, &mut index);
    }

    release(dialog);

    let directory = directory_of(&paths);
    let file_name = file_name_of(&paths);

    Ok(FileResult {
        api: options.label,
        paths,
        file_name,
        directory,
        filter_index: index,
        filter_name: filter_name(options.filters, index),
    })
}

/// Displays the file dialog selected by `options`.
///
/// Both implementations share one result type, so the command layer
/// does not care which entry point was used.
pub fn show_file_dialog(
    options: &FileOptions<'_>
) -> Result<FileResult> {
    match options.api {
        Api::Classic => show_classic(options),
        Api::Modern => show_modern(options),
    }
}
