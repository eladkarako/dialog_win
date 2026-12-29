mod bindings;

use std::process::ExitCode;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use bindings::color::{ColorOptions, Format, show_color};
use bindings::file::{
    Api as FileApi, FileOptions, Filter, Kind, OpenApi, SaveApi,
    show_file_dialog,
};
use bindings::find::{FindOptions, Mode, show_find};
use bindings::folder::{FolderApi, FolderOptions, show_folder};
use bindings::font::{FontOptions, FontSource, show_font};
use bindings::message::{
    Api as MessageApi, Buttons, DefaultButton, Icon, MessageOptions,
    show_message,
};
use bindings::openwith::{OpenWithOptions, show_open_with};
use bindings::pagesetup::{
    Margins, PageSetupOptions, show_page_setup,
};
use bindings::print::{
    PageRangeSpec, PrintApi, PrintOptions, show_print,
};
use bindings::propsheet::{PageSpec, SheetOptions, show_sheet};
use bindings::task::{
    Api as TaskApi, CommonButtons, TaskOptions, show_task,
};
use bindings::{State, emit};

/// Show native Unicode Windows dialogs.
///
/// Every command keeps stdout empty. The human-readable summary,
/// the `key:value` data lines and the final `state:ok`,
/// `state:cancel` or `state:error` line are all written to stderr,
/// so stdout can be redirected without losing anything and the data
/// can be filtered with `grep` or a string search.
///
/// Exit codes are `0` for a confirmed result, `3` when the user
/// cancelled, and `4` when Windows reported a failure.
///
/// # Supported dialogs
///
/// - `message`: `MessageBoxW`, `MessageBoxExW`, `MessageBoxIndirectW`.
/// - `task`: `TaskDialog`, `TaskDialogIndirect`.
/// - `open` / `save`: `GetOpenFileNameW`, `GetSaveFileNameW`,
///   `IFileOpenDialog`, `IFileSaveDialog`.
/// - `folder`: `SHBrowseForFolderW`, `IFileOpenDialog` folder mode.
/// - `color`: `ChooseColorW`.
/// - `font`: `ChooseFontW`.
/// - `find` / `replace`: `FindTextW`, `ReplaceTextW`.
/// - `print`: `PrintDlgW`, `PrintDlgExW`.
/// - `pagesetup`: `PageSetupDlgW`.
/// - `openwith`: `SHOpenWithDialogW`.
/// - `property-sheet`: `PropertySheetW`.
///
/// # Examples
///
/// ```text
/// win-dialog message --title "Confirm" --text "Continue?" --buttons yes-no
/// win-dialog open --filter "Text|*.txt" --multiselect
/// win-dialog color --initial "#336699" --format rgb
/// win-dialog property-sheet --title "Demo" --page "General|Hello"
/// ```
#[derive(Parser)]
#[command(name = "win-dialog", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Options shared by every dialog command.
#[derive(Args)]
struct CommonArgs {
    /// Owner window handle, decimal or `0x` hexadecimal.
    #[arg(long, value_parser = parse_isize, default_value_t = 0)]
    owner: isize,

    /// Extra flag bits OR-ed into the word passed to Windows.
    #[arg(long, value_parser = parse_flags, default_value_t = 0)]
    extra_flags: u32,
}

/// Available dialog commands.
#[derive(Subcommand)]
enum Command {
    /// Display a native Windows message box.
    Message {
        /// Dialog caption shown in the title bar.
        #[arg(long)]
        title: String,

        /// Message text shown in the dialog body.
        #[arg(long)]
        text: String,

        /// Predefined set of buttons.
        ///
        /// One of `ok`, `ok-cancel`, `abort-retry-ignore`,
        /// `yes-no-cancel`, `yes-no`, `retry-cancel`,
        /// `cancel-try-continue`.
        #[arg(long, value_enum, default_value_t = Buttons::Ok)]
        buttons: Buttons,

        /// Icon shown next to the text.
        ///
        /// One of `none`, `information`, `warning`, `error`,
        /// `question`.
        #[arg(long, value_enum, default_value_t = Icon::None)]
        icon: Icon,

        /// Button that receives keyboard focus.
        ///
        /// One of `one`, `two`, `three`, `four`.
        #[arg(
            long,
            value_enum,
            default_value_t = DefaultButton::One
        )]
        default_button: DefaultButton,

        /// Read the text right to left.
        #[arg(long)]
        rtl: bool,

        /// Align the text to the right edge.
        #[arg(long)]
        right_align: bool,

        /// Keep the dialog above other windows.
        #[arg(long)]
        topmost: bool,

        /// Add a Help button.
        #[arg(long)]
        help_button: bool,

        /// Bring the dialog to the foreground.
        #[arg(long)]
        set_foreground: bool,

        /// Use the default desktop as the owner.
        #[arg(long)]
        default_desktop_only: bool,

        /// Make every window in the thread modal.
        #[arg(long)]
        task_modal: bool,

        /// Make the dialog modal for the whole system.
        #[arg(long)]
        system_modal: bool,

        /// Do not take the focus away from the owner.
        #[arg(long)]
        no_focus: bool,

        /// Service notification style message box.
        #[arg(long)]
        service_notification: bool,

        /// Message-box entry point.
        ///
        /// `w` calls `MessageBoxW`, `ex-w` calls `MessageBoxExW`,
        /// `indirect-w` calls `MessageBoxIndirectW`.
        #[arg(long, value_enum, default_value_t = MessageApi::ExW)]
        api: MessageApi,

        /// Language identifier for `ex-w` and `indirect-w`.
        #[arg(long)]
        language_id: Option<u16>,

        /// Icon resource name or `.ico` path for `indirect-w`.
        #[arg(long)]
        user_icon: Option<String>,

        /// Help context id for `indirect-w`.
        #[arg(long, default_value_t = 0)]
        context_id: u32,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display a Windows task dialog.
    Task {
        /// Dialog caption.
        #[arg(long)]
        title: Option<String>,

        /// Bold first line of the body.
        #[arg(long)]
        main: Option<String>,

        /// Remaining body text.
        #[arg(long)]
        content: Option<String>,

        /// Predefined common buttons.
        ///
        /// One of `none`, `ok`, `cancel`, `ok-cancel`, `yes-no`,
        /// `yes-no-cancel`, `retry-cancel`, `close`,
        /// `cancel-close`.
        #[arg(
            long,
            value_enum,
            default_value_t = CommonButtons::None
        )]
        common_buttons: CommonButtons,

        /// Main icon: `none`, `warning`, `error`, `information`,
        /// `shield`, or a path to an `.ico` file.
        #[arg(long, default_value = "none")]
        icon: String,

        /// Footer icon: the same choices as `--icon`.
        #[arg(long)]
        footer_icon: Option<String>,

        /// Custom button as `id=text`; repeatable.
        #[arg(
            long = "button",
            value_name = "ID=TEXT",
            value_parser = parse_button
        )]
        custom_buttons: Vec<(String, i32)>,

        /// Render custom buttons as command links.
        #[arg(long)]
        command_links: bool,

        /// Render command links without their icons.
        #[arg(long)]
        command_links_no_icon: bool,

        /// Id of the button that starts focused.
        #[arg(long, default_value_t = 0)]
        default_button: i32,

        /// Radio button as `id=text`; repeatable.
        #[arg(
            long = "radio",
            value_name = "ID=TEXT",
            value_parser = parse_button
        )]
        radio_buttons: Vec<(String, i32)>,

        /// Id of the radio button selected at start.
        #[arg(long, default_value_t = 0)]
        default_radio: i32,

        /// Text of the verification check box.
        #[arg(long)]
        verify_text: Option<String>,

        /// Start with the verification box checked.
        #[arg(long)]
        verify_checked: bool,

        /// Extra text behind the expando button.
        #[arg(long)]
        expanded_info: Option<String>,

        /// Label of the expando button when expanded.
        #[arg(long)]
        expanded_control: Option<String>,

        /// Label of the expando button when collapsed.
        #[arg(long)]
        collapsed_control: Option<String>,

        /// Start with the expando button expanded.
        #[arg(long)]
        expanded_by_default: bool,

        /// Footer text.
        #[arg(long)]
        footer: Option<String>,

        /// Dialog width in pixels; `0` uses the default.
        #[arg(long, default_value_t = 0)]
        width: u32,

        /// Allow the dialog to be cancelled.
        #[arg(long)]
        allow_cancel: bool,

        /// Treat `www.` and `http://` as links.
        #[arg(long)]
        enable_hyperlinks: bool,

        /// Position relative to the owner window.
        #[arg(long)]
        position_relative: bool,

        /// Read the dialog right to left.
        #[arg(long)]
        rtl: bool,

        /// Do not select a radio button initially.
        #[arg(long)]
        no_default_radio: bool,

        /// Allow the dialog to be minimised.
        #[arg(long)]
        can_be_minimized: bool,

        /// Do not force the dialog to the foreground.
        #[arg(long)]
        no_set_foreground: bool,

        /// Resize the dialog to fit its text.
        #[arg(long)]
        size_to_content: bool,

        /// Show a determinate progress bar.
        #[arg(long)]
        show_progress_bar: bool,

        /// Show an indeterminate progress bar.
        #[arg(long)]
        show_marquee_progress_bar: bool,

        /// Ask for `TDT_TIMER` callbacks.
        #[arg(long)]
        callback_timer: bool,

        /// Task-dialog entry point.
        ///
        /// `task` calls `TaskDialog`, `indirect` calls
        /// `TaskDialogIndirect`.
        #[arg(long, value_enum, default_value_t = TaskApi::Indirect)]
        api: TaskApi,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the open-file dialog.
    Open {
        /// Entry point used to show the dialog.
        #[arg(
            long,
            value_enum,
            default_value_t = OpenApi::FileOpenDialog
        )]
        api: OpenApi,

        #[command(flatten)]
        file: FileArgs,
    },

    /// Display the save-file dialog.
    Save {
        /// Entry point used to show the dialog.
        #[arg(
            long,
            value_enum,
            default_value_t = SaveApi::FileSaveDialog
        )]
        api: SaveApi,

        #[command(flatten)]
        file: FileArgs,
    },

    /// Display a folder picker.
    Folder {
        /// Entry point used to show the dialog.
        ///
        /// `browse-for-folder` calls `SHBrowseForFolderW`,
        /// `file-open-dialog` uses `IFileOpenDialog` with
        /// `FOS_PICKFOLDERS`.
        #[arg(
            long,
            value_enum,
            default_value_t = FolderApi::FileOpenDialog
        )]
        api: FolderApi,

        /// Prompt shown above the tree or in the title bar.
        #[arg(long)]
        title: Option<String>,

        /// Starting folder, parsed with `SHParseDisplayName`.
        #[arg(long)]
        root: Option<String>,

        /// Status bar text for `browse-for-folder`.
        #[arg(long)]
        status: Option<String>,

        /// Show the edit box (`BIF_EDITBOX`).
        #[arg(long)]
        editbox: bool,

        /// Use the new dialog style (`BIF_NEWDIALOGSTYLE`).
        #[arg(long)]
        new_dialog_style: bool,

        /// Hide the New Folder button.
        #[arg(long)]
        none_new_folder_button: bool,

        /// Stay above the domain (`BIF_DONTGOBELOWDOMAIN`).
        #[arg(long)]
        dont_go_below_domain: bool,

        /// Return file-system ancestors only.
        #[arg(long)]
        return_fs_ancestors: bool,

        /// Do not translate the targets (`BIF_NOTRANSLATETARGETS`).
        #[arg(long)]
        notranslate_targets: bool,

        /// List files as well as folders.
        #[arg(long)]
        browse_include_files: bool,

        /// Show the hint in the upper-left corner.
        #[arg(long)]
        uahint: bool,

        /// Allow network shares to be shared again.
        #[arg(long)]
        shareable: bool,

        /// Restrict the tree to computers.
        #[arg(long)]
        browse_for_computer: bool,

        /// Restrict the tree to printers.
        #[arg(long)]
        browse_for_printer: bool,

        /// Include URL namespaces.
        #[arg(long)]
        browse_include_urls: bool,

        /// Include file junctions.
        #[arg(long)]
        browse_file_junctions: bool,

        /// Validate the selection (`BIF_VALIDATE`).
        #[arg(long)]
        validate: bool,

        /// Return file-system directories only.
        #[arg(long)]
        return_only_fs_dirs: bool,

        /// Allow several folders to be picked (modern only).
        #[arg(long)]
        multiselect: bool,

        /// Starting folder for the modern dialog.
        #[arg(long)]
        initial_dir: Option<String>,

        /// Additional `FOS_` bits for the modern dialog.
        #[arg(long, value_parser = parse_flags, default_value_t = 0)]
        extra_modern_flags: u32,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the colour picker.
    Color {
        /// Colour the dialog starts on.
        ///
        /// Accepts `#RRGGBB`, `RRGGBB`, `0x00BBGGRR`,
        /// `0xRRGGBB`, or `r,g,b`.
        #[arg(long)]
        initial: Option<String>,

        /// Output format chosen before the dialog opens.
        ///
        /// One of `hex` (`#RRGGBB`), `hex6` (`RRGGBB`), `win`
        /// (`0x00BBGGRR`), `rgb` (`r,g,b`), `rrggbb`.
        #[arg(long, value_enum, default_value_t = Format::Hex)]
        format: Format,

        /// Open with the full colour palette expanded.
        #[arg(long)]
        full_open: bool,

        /// Prevent the full palette from being expanded.
        #[arg(long)]
        prevent_full_open: bool,

        /// Add a Help button.
        #[arg(long)]
        show_help: bool,

        /// Only offer solid colours.
        #[arg(long)]
        solid_color: bool,

        /// Offer every available colour.
        #[arg(long)]
        any_color: bool,

        /// Start from the RGB value of `--initial`.
        #[arg(long)]
        rgb_init: bool,

        /// Preset slot as `#RRGGBB`; repeatable, up to 16.
        #[arg(long = "custom-color")]
        custom_colors: Vec<String>,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the font picker.
    Font {
        /// Which device the font list comes from.
        ///
        /// One of `screen`, `printer`, `both`.
        #[arg(long, value_enum, default_value_t = FontSource::Both)]
        source: FontSource,

        /// Typeface the dialog starts on.
        #[arg(long)]
        family: Option<String>,

        /// Starting size in points.
        #[arg(long)]
        size: Option<f64>,

        /// Starting size in logical units; overrides `--size`.
        #[arg(long)]
        height: Option<i32>,

        /// Starting weight, for example `400` or `700`.
        #[arg(long)]
        weight: Option<i32>,

        /// Start with the italic style.
        #[arg(long)]
        italic: bool,

        /// Start with the underline style.
        #[arg(long)]
        underline: bool,

        /// Start with the strikeout style.
        #[arg(long)]
        strike_out: bool,

        /// Character set, for example `0` for ANSI.
        #[arg(long)]
        charset: Option<u8>,

        /// Output precision byte of `LOGFONTW`.
        #[arg(long)]
        out_precision: Option<u8>,

        /// Clipping precision byte of `LOGFONTW`.
        #[arg(long)]
        clip_precision: Option<u8>,

        /// Quality byte of `LOGFONTW`.
        #[arg(long)]
        quality: Option<u8>,

        /// Pitch and family byte of `LOGFONTW`.
        #[arg(long)]
        pitch_and_family: Option<u8>,

        /// Escapement of `LOGFONTW` in tenths of a degree.
        #[arg(long)]
        escapement: Option<i32>,

        /// Orientation of `LOGFONTW` in tenths of a degree.
        #[arg(long)]
        orientation: Option<i32>,

        /// Average width of `LOGFONTW`.
        #[arg(long)]
        width: Option<i32>,

        /// Enable the strikeout and underline effects.
        #[arg(long)]
        effects: bool,

        /// Text colour as `#RRGGBB` (needs `--effects`).
        #[arg(long)]
        color: Option<String>,

        /// Add a Help button.
        #[arg(long)]
        show_help: bool,

        /// Exclude vector fonts (`CF_NOVECTORFONTS`).
        #[arg(long)]
        no_vector_fonts: bool,

        /// Exclude simulated fonts (`CF_NOSIMULATIONS`).
        #[arg(long)]
        no_simulations: bool,

        /// Only scalable fonts (`CF_SCALABLEONLY`).
        #[arg(long)]
        scalable_only: bool,

        /// Only TrueType fonts (`CF_TTONLY`).
        #[arg(long)]
        ttonly: bool,

        /// Only fixed-pitch fonts (`CF_FIXEDPITCHONLY`).
        #[arg(long)]
        fixed_pitch_only: bool,

        /// What-you-see-is-what-you-get (`CF_WYSIWYG`).
        #[arg(long)]
        wysiwyg: bool,

        /// Fail when the font does not exist (`CF_FORCEFONTEXIST`).
        #[arg(long)]
        force_font_exist: bool,

        /// Only ANSI character sets (`CF_ANSIONLY`).
        #[arg(long)]
        ansi_only: bool,

        /// Restrict the size range to `--size-min`/`--size-max`.
        #[arg(long)]
        limit_size: bool,

        /// Smallest size in tenths of a point.
        #[arg(long)]
        size_min: Option<i32>,

        /// Largest size in tenths of a point.
        #[arg(long)]
        size_max: Option<i32>,

        /// Hide the typeface list (`CF_NOFACESEL`).
        #[arg(long)]
        no_face_sel: bool,

        /// Hide the style list (`CF_NOSTYLESEL`).
        #[arg(long)]
        no_style_sel: bool,

        /// Hide the size list (`CF_NOSIZESEL`).
        #[arg(long)]
        no_size_sel: bool,

        /// Exclude vertical fonts (`CF_NOVERTFONTS`).
        #[arg(long)]
        no_vert_fonts: bool,

        /// Use the style edit box (`CF_USESTYLE`).
        #[arg(long)]
        use_style: bool,

        /// Style string used with `--use-style`.
        #[arg(long)]
        style: Option<String>,

        /// Apply the change to the owner's font (`CF_APPLY`).
        #[arg(long)]
        apply: bool,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the find dialog.
    Find {
        /// Text to search for.
        #[arg(long)]
        search: String,

        #[command(flatten)]
        options: FindArgs,
    },

    /// Display the replace dialog.
    Replace {
        /// Text to search for.
        #[arg(long)]
        search: String,

        /// Replacement text.
        #[arg(long, default_value = "")]
        replace: String,

        #[command(flatten)]
        options: FindArgs,
    },

    /// Display the print dialog.
    Print {
        /// Entry point used to show the dialog.
        ///
        /// `print-dlg` calls `PrintDlgW`, `print-dlg-ex` calls
        /// `PrintDlgExW`.
        #[arg(
            long,
            value_enum,
            default_value_t = PrintApi::PrintDlgEx
        )]
        api: PrintApi,

        /// Enable the Page numbers range control.
        #[arg(long)]
        page_nums: bool,

        /// Enable the Selection control.
        #[arg(long)]
        selection: bool,

        /// Enable the Pages control.
        #[arg(long)]
        current_page: bool,

        /// Disable the Page numbers control.
        #[arg(long)]
        no_page_nums: bool,

        /// Disable the Selection control.
        #[arg(long)]
        no_selection: bool,

        /// Disable the Pages control.
        #[arg(long)]
        no_current_page: bool,

        /// Offer the Print to file option.
        #[arg(long)]
        print_to_file: bool,

        /// Hide the Print to file option.
        #[arg(long)]
        hide_print_to_file: bool,

        /// Disable the Print to file option.
        #[arg(long)]
        disable_print_to_file: bool,

        /// Start with collation enabled.
        #[arg(long)]
        collate: bool,

        /// Suppress the missing-printer warning.
        #[arg(long)]
        no_warning: bool,

        /// Hide the network button.
        #[arg(long)]
        no_network_button: bool,

        /// Add a Help button.
        #[arg(long)]
        show_help: bool,

        /// Honour `--copies` through `DEVMODE`.
        #[arg(long)]
        use_devmode_copies: bool,

        /// Return a device context instead of a printer context.
        #[arg(long)]
        return_dc: bool,

        /// Return an information context.
        #[arg(long)]
        return_ic: bool,

        /// Skip the dialog and return the default printer.
        #[arg(long)]
        return_default: bool,

        /// Open on the printer-setup panel.
        #[arg(long)]
        print_setup: bool,

        /// Apply `--exclusion-mask` as the exclusion flags.
        #[arg(long)]
        exclusion_flags: bool,

        /// Bits excluded from the page controls.
        #[arg(long, value_parser = parse_flags, default_value_t = 0)]
        exclusion_mask: u32,

        /// First page of the default range.
        #[arg(long, default_value_t = 1)]
        from_page: u32,

        /// Last page of the default range.
        #[arg(long, default_value_t = 1)]
        to_page: u32,

        /// Smallest selectable page.
        #[arg(long, default_value_t = 1)]
        min_page: u32,

        /// Largest selectable page.
        #[arg(long, default_value_t = 9999)]
        max_page: u32,

        /// Number of copies.
        #[arg(long, default_value_t = 1)]
        copies: u32,

        /// Extra page range as `from-to`; repeatable (ex only).
        #[arg(long = "page-range", value_name = "FROM-TO")]
        page_ranges: Vec<String>,

        /// First property page shown (ex only).
        #[arg(long, default_value_t = 0)]
        start_page: u32,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the page-setup dialog.
    PageSetup {
        /// Margin box as `left,top,right,bottom`.
        #[arg(
            long,
            value_name = "L,T,R,B",
            value_parser = parse_margins
        )]
        margin: Option<Margins>,

        /// Smallest allowed margins as `left,top,right,bottom`.
        #[arg(
            long,
            value_name = "L,T,R,B",
            value_parser = parse_margins
        )]
        min_margin: Option<Margins>,

        /// Express margins in 0.01 mm.
        #[arg(long)]
        in_hundredths_mm: bool,

        /// Express margins in 0.001 inch.
        #[arg(long)]
        in_thousandths_inches: bool,

        /// Lock the margin controls.
        #[arg(long)]
        disable_margins: bool,

        /// Lock the orientation controls.
        #[arg(long)]
        disable_orientation: bool,

        /// Lock the paper controls.
        #[arg(long)]
        disable_paper: bool,

        /// Lock the printer button.
        #[arg(long)]
        disable_printer: bool,

        /// Skip the missing-printer warning.
        #[arg(long)]
        no_warning: bool,

        /// Add a Help button.
        #[arg(long)]
        show_help: bool,

        /// Skip the dialog and return the default printer.
        #[arg(long)]
        return_default: bool,

        /// Hide the network button.
        #[arg(long)]
        no_network_button: bool,

        /// Skip the page preview.
        #[arg(long)]
        disable_page_painting: bool,

        /// Starting paper size as `width,height`.
        #[arg(
            long,
            value_name = "W,H",
            value_parser = parse_pair
        )]
        paper_size: Option<(i32, i32)>,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display the "open with" dialog.
    OpenWith {
        /// File the dialog acts on.
        #[arg(long)]
        file: String,

        /// ProgId of an already known class.
        #[arg(long)]
        class: Option<String>,

        /// Offer unknown programs (`OAIF_ALLOW_REGISTRATION`).
        #[arg(long)]
        allow_registration: bool,

        /// Register the chosen extension (`OAIF_REGISTER_EXT`).
        #[arg(long)]
        register_ext: bool,

        /// Run the chosen program (`OAIF_EXEC`).
        #[arg(long)]
        exec: bool,

        /// Always register the choice (`OAIF_FORCE_REGISTRATION`).
        #[arg(long)]
        force_registration: bool,

        /// Hide the register check box (`OAIF_HIDE_REGISTRATION`).
        #[arg(long)]
        hide_registration: bool,

        /// The name is a URL protocol (`OAIF_URL_PROTOCOL`).
        #[arg(long)]
        url_protocol: bool,

        /// The name is a URI (`OAIF_FILE_IS_URI`).
        #[arg(long)]
        file_is_uri: bool,

        #[command(flatten)]
        common: CommonArgs,
    },

    /// Display a multi-page property sheet.
    PropertySheet {
        /// Caption of the sheet.
        #[arg(long)]
        title: Option<String>,

        /// Page as `title|body|header|subtitle`.
        ///
        /// Repeatable. Every part after the first is optional;
        /// when no page is given the sheet shows a two-tab
        /// default.
        #[arg(long = "page", value_name = "SPEC")]
        pages: Vec<String>,

        /// Index of the page shown first.
        #[arg(long, default_value_t = 0)]
        start_page: u32,

        /// Use the caption as a property title.
        #[arg(long)]
        prop_title: bool,

        /// Path of an `.ico` used as the sheet icon.
        #[arg(long)]
        icon: Option<String>,

        /// Path of a `.bmp` used as the wizard watermark.
        #[arg(long)]
        watermark: Option<String>,

        /// Path of a `.bmp` used as the wizard header.
        #[arg(long)]
        header: Option<String>,

        /// Stretch the watermark to fit.
        #[arg(long)]
        stretch_watermark: bool,

        /// Hide the Apply button.
        #[arg(long)]
        no_apply_now: bool,

        /// Show the Help button.
        #[arg(long)]
        has_help: bool,

        /// Open without blocking the caller.
        #[arg(long)]
        modeless: bool,

        /// Lay the sheet out right to left.
        #[arg(long)]
        rtl_reading: bool,

        /// Use the wizard layout (`PSH_WIZARD`).
        #[arg(long)]
        wizard: bool,

        /// Use the older two-band wizard (`PSH_WIZARD97`).
        #[arg(long)]
        wizard97: bool,

        /// Use the light wizard (`PSH_WIZARD_LITE`).
        #[arg(long)]
        wizard_lite: bool,

        /// Use the Aero wizard (`PSH_AEROWIZARD`).
        #[arg(long)]
        aero_wizard: bool,

        /// Give the wizard a Finish button.
        #[arg(long)]
        wizard_has_finish: bool,

        /// Show the wizard's question-mark button.
        #[arg(long)]
        wizard_context_help: bool,

        /// Hide the question-mark button.
        #[arg(long)]
        no_context_help: bool,

        /// Let pages fill the sheet (`PSH_NOMARGIN`).
        #[arg(long)]
        no_margin: bool,

        /// Allow the sheet to be resized.
        #[arg(long)]
        resizable: bool,

        /// Set `PSP_HASHELP` on every page.
        #[arg(long)]
        page_has_help: bool,

        /// Set `PSP_HIDEHEADER` on every page.
        #[arg(long)]
        page_hide_header: bool,

        /// Set `PSP_RTLREADING` on every page.
        #[arg(long)]
        page_rtl: bool,

        /// Extra `PSP_` bits for every page.
        #[arg(long, value_parser = parse_flags, default_value_t = 0)]
        extra_page_flags: u32,

        #[command(flatten)]
        common: CommonArgs,
    },
}

/// Options shared by the find and the replace dialog.
#[derive(Args)]
struct FindArgs {
    /// Search upwards instead of downwards.
    #[arg(long)]
    up: bool,

    /// Match whole words only.
    #[arg(long)]
    whole_word: bool,

    /// Match case.
    #[arg(long)]
    match_case: bool,

    /// Hide the direction buttons.
    #[arg(long)]
    hide_up_down: bool,

    /// Hide the match-case button.
    #[arg(long)]
    hide_match_case: bool,

    /// Hide the whole-word button.
    #[arg(long)]
    hide_whole_word: bool,

    /// Disable the direction buttons.
    #[arg(long)]
    no_up_down: bool,

    /// Disable the match-case button.
    #[arg(long)]
    no_match_case: bool,

    /// Disable the whole-word button.
    #[arg(long)]
    no_whole_word: bool,

    /// Add a Help button.
    #[arg(long)]
    show_help: bool,

    /// Wrap the search around the ends.
    #[arg(long)]
    wrap_around: bool,

    /// Show the wrap-around button.
    #[arg(long)]
    show_wrap_around: bool,

    /// Hide the wrap-around button.
    #[arg(long)]
    no_wrap_around: bool,

    /// Use locale-aware matching.
    #[arg(long)]
    match_aware: bool,

    /// Match Arabic kashida forms.
    #[arg(long)]
    match_kashida: bool,

    /// Match Arabic diacritics.
    #[arg(long)]
    match_diac: bool,

    /// Treat the text as raw characters.
    #[arg(long)]
    raw: bool,

    /// Extra `FR_` bits OR-ed into the flag word.
    #[arg(long, value_parser = parse_flags, default_value_t = 0)]
    extra_flags: u32,
}

/// Options shared by the open and the save dialog.
#[derive(Args)]
struct FileArgs {
    /// Dialog caption.
    #[arg(long)]
    title: Option<String>,

    /// Filter as `Name|*.ext;*.ext2`; repeatable.
    #[arg(long = "filter", value_name = "NAME|PATTERNS")]
    filters: Vec<String>,

    /// Filter selected at start, counted from one.
    #[arg(long, default_value_t = 1)]
    filter_index: u32,

    /// Folder the dialog opens in.
    #[arg(long)]
    initial_dir: Option<String>,

    /// File name the dialog starts with.
    #[arg(long)]
    filename: Option<String>,

    /// Extension appended when the user types none.
    #[arg(long)]
    default_ext: Option<String>,

    /// Allow several files to be picked.
    #[arg(long)]
    multiselect: bool,

    /// Allow folders to be picked (`FOS_PICKFOLDERS`).
    #[arg(long)]
    pick_folders: bool,

    /// Start with the read-only box checked.
    #[arg(long)]
    readonly: bool,

    /// Hide the read-only box.
    #[arg(long)]
    hide_readonly: bool,

    /// Use the old non-explorer style.
    #[arg(long)]
    no_explorer: bool,

    /// Use short file names (`OFN_NOINTEGRATEDSTRIP`).
    #[arg(long)]
    no_long_names: bool,

    /// Use long file names.
    #[arg(long)]
    long_names: bool,

    /// Warn before overwriting an existing file.
    #[arg(long)]
    overwrite_prompt: bool,

    /// Warn before creating a new file.
    #[arg(long)]
    create_prompt: bool,

    /// Require the path to exist.
    #[arg(long)]
    path_must_exist: bool,

    /// Require the selected file to exist.
    #[arg(long)]
    file_must_exist: bool,

    /// Do not change the working directory.
    #[arg(long)]
    no_change_dir: bool,

    /// Skip the invalid-name check.
    #[arg(long)]
    no_validate: bool,

    /// Enable network sharing awareness.
    #[arg(long)]
    share_aware: bool,

    /// Do not return a read-only selection.
    #[arg(long)]
    no_readonly_return: bool,

    /// Do not test file creation.
    #[arg(long)]
    no_test_file_create: bool,

    /// Do not resolve symbolic links.
    #[arg(long)]
    no_dereference_links: bool,

    /// Do not add the file to Recent Documents.
    #[arg(long)]
    dont_add_to_recent: bool,

    /// Show hidden and system files.
    #[arg(long)]
    force_show_hidden: bool,

    /// Validate the typed extension (`OFN_STRICTFILETYPES`).
    #[arg(long)]
    strict_file_types: bool,

    /// Stay in the file-system namespace (`FOS_FORCEFILESYSTEM`).
    #[arg(long)]
    force_filesystem: bool,

    /// Allow any storage item (`FOS_ALLNONSTORAGEITEMS`).
    #[arg(long)]
    all_non_storage_items: bool,

    /// Hide the recent places list.
    #[arg(long)]
    hide_mru_places: bool,

    /// Hide the pinned places list.
    #[arg(long)]
    hide_pinned_places: bool,

    /// Label of the OK button (modern only).
    #[arg(long)]
    ok_button_label: Option<String>,

    /// Replace the whole flag word instead of OR-ing into it.
    #[arg(long, value_parser = parse_flags)]
    set_flags: Option<u32>,

    #[command(flatten)]
    common: CommonArgs,
}

/// Stack room given to the worker thread.
///
/// clap's derive builds the whole command tree as one deeply
/// nested expression, which overflows the 1 MiB stack Windows
/// hands `main` in unoptimised builds.
const STACK_SIZE: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    let worker = std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(entry);

    match worker {
        Ok(handle) => match handle.join() {
            Ok(code) => code,
            Err(_) => fail("worker thread panicked"),
        },
        Err(error) => fail(&error.to_string()),
    }
}

/// Reports a failure before the dialog could even start.
fn fail(message: &str) -> ExitCode {
    eprintln!("dialog failed");
    eprintln!("error:{message}");
    eprintln!("state:{}", State::Error.as_str());
    ExitCode::from(4)
}

/// Parses the command line and shows the requested dialog.
fn entry() -> ExitCode {
    let cli = Cli::parse();

    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("dialog failed");
            eprintln!("error:{error:#}");
            eprintln!("state:{}", State::Error.as_str());
            ExitCode::from(4)
        }
    }
}

fn run(cli: Cli) -> Result<u8> {
    // Every shell and COM dialog needs an apartment on this
    // thread; the guard releases it again when the command ends.
    let _com = bindings::com_initialize()?;

    match cli.command {
        Command::Message {
            title,
            text,
            buttons,
            icon,
            default_button,
            rtl,
            right_align,
            topmost,
            help_button,
            set_foreground,
            default_desktop_only,
            task_modal,
            system_modal,
            no_focus,
            service_notification,
            api,
            language_id,
            user_icon,
            context_id,
            common,
        } => {
            let options = MessageOptions {
                title: &title,
                text: &text,
                buttons,
                icon,
                default_button,
                rtl,
                right_align,
                topmost,
                help_button,
                set_foreground,
                default_desktop_only,
                task_modal,
                system_modal,
                no_focus,
                service_notification,
                api,
                language_id,
                owner: common.owner,
                user_icon: user_icon.as_deref(),
                context_id,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_message(&options)?) as u8)
        }

        Command::Task {
            title,
            main,
            content,
            common_buttons,
            icon,
            footer_icon,
            custom_buttons,
            command_links,
            command_links_no_icon,
            default_button,
            radio_buttons,
            default_radio,
            verify_text,
            verify_checked,
            expanded_info,
            expanded_control,
            collapsed_control,
            expanded_by_default,
            footer,
            width,
            allow_cancel,
            enable_hyperlinks,
            position_relative,
            rtl,
            no_default_radio,
            can_be_minimized,
            no_set_foreground,
            size_to_content,
            show_progress_bar,
            show_marquee_progress_bar,
            callback_timer,
            api,
            common,
        } => {
            let options = TaskOptions {
                title: title.as_deref(),
                main: main.as_deref(),
                content: content.as_deref(),
                common_buttons,
                icon: &icon,
                footer_icon: footer_icon.as_deref(),
                custom_buttons: &custom_buttons,
                command_links,
                command_links_no_icon,
                default_button,
                radio_buttons: &radio_buttons,
                default_radio,
                verify_text: verify_text.as_deref(),
                verify_checked,
                expanded_info: expanded_info.as_deref(),
                expanded_control: expanded_control.as_deref(),
                collapsed_control: collapsed_control.as_deref(),
                expanded_by_default,
                footer: footer.as_deref(),
                width,
                allow_cancel,
                enable_hyperlinks,
                position_relative,
                rtl,
                no_default_radio,
                can_be_minimized,
                no_set_foreground,
                size_to_content,
                show_progress_bar,
                show_marquee_progress_bar,
                callback_timer,
                api,
                owner: common.owner,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_task(&options)?) as u8)
        }

        Command::Open { api, file } => {
            let (api, label) = match api {
                OpenApi::GetOpenFileName => {
                    (FileApi::Classic, "get-open-file-name")
                }
                OpenApi::FileOpenDialog => {
                    (FileApi::Modern, "file-open-dialog")
                }
            };

            run_file(Kind::Open, api, label, file)
        }

        Command::Save { api, file } => {
            let (api, label) = match api {
                SaveApi::GetSaveFileName => {
                    (FileApi::Classic, "get-save-file-name")
                }
                SaveApi::FileSaveDialog => {
                    (FileApi::Modern, "file-save-dialog")
                }
            };

            run_file(Kind::Save, api, label, file)
        }

        Command::Folder {
            api,
            title,
            root,
            status,
            editbox,
            new_dialog_style,
            none_new_folder_button,
            dont_go_below_domain,
            return_fs_ancestors,
            notranslate_targets,
            browse_include_files,
            uahint,
            shareable,
            browse_for_computer,
            browse_for_printer,
            browse_include_urls,
            browse_file_junctions,
            validate,
            return_only_fs_dirs,
            multiselect,
            initial_dir,
            extra_modern_flags,
            common,
        } => {
            let options = FolderOptions {
                api,
                title: title.as_deref(),
                root: root.as_deref(),
                status: status.as_deref(),
                editbox,
                new_dialog_style,
                none_new_folder_button,
                dont_go_below_domain,
                return_fs_ancestors,
                notranslate_targets,
                browse_include_files,
                uahint,
                shareable,
                browse_for_computer,
                browse_for_printer,
                browse_include_urls,
                browse_file_junctions,
                validate,
                return_only_fs_dirs,
                owner: common.owner,
                extra_flags: common.extra_flags,
                multiselect,
                initial_dir: initial_dir.as_deref(),
                extra_modern_flags,
            };

            Ok(emit(&show_folder(&options)?) as u8)
        }

        Command::Color {
            initial,
            format,
            full_open,
            prevent_full_open,
            show_help,
            solid_color,
            any_color,
            rgb_init,
            custom_colors,
            common,
        } => {
            let options = ColorOptions {
                initial: initial.as_deref(),
                full_open,
                prevent_full_open,
                show_help,
                solid_color,
                any_color,
                rgb_init,
                owner: common.owner,
                format,
                custom_colors: &custom_colors,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_color(&options)?) as u8)
        }

        Command::Font {
            source,
            family,
            size,
            height,
            weight,
            italic,
            underline,
            strike_out,
            charset,
            out_precision,
            clip_precision,
            quality,
            pitch_and_family,
            escapement,
            orientation,
            width,
            effects,
            color,
            show_help,
            no_vector_fonts,
            no_simulations,
            scalable_only,
            ttonly,
            fixed_pitch_only,
            wysiwyg,
            force_font_exist,
            ansi_only,
            limit_size,
            size_min,
            size_max,
            no_face_sel,
            no_style_sel,
            no_size_sel,
            no_vert_fonts,
            use_style,
            style,
            apply,
            common,
        } => {
            let options = FontOptions {
                source,
                family: family.as_deref(),
                size,
                height,
                weight,
                italic,
                underline,
                strike_out,
                charset,
                out_precision,
                clip_precision,
                quality,
                pitch_and_family,
                escapement,
                orientation,
                width,
                effects,
                color: color.as_deref(),
                show_help,
                no_vector_fonts,
                no_simulations,
                scalable_only,
                ttonly,
                fixed_pitch_only,
                wysiwyg,
                force_font_exist,
                ansi_only,
                limit_size,
                size_min,
                size_max,
                no_face_sel,
                no_style_sel,
                no_size_sel,
                no_vert_fonts,
                use_style,
                style: style.as_deref(),
                apply,
                owner: common.owner,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_font(&options)?) as u8)
        }

        Command::Find { search, options } => {
            run_find(Mode::Find, &search, "", options)
        }

        Command::Replace {
            search,
            replace,
            options,
        } => run_find(Mode::Replace, &search, &replace, options),

        Command::Print {
            api,
            page_nums,
            selection,
            current_page,
            no_page_nums,
            no_selection,
            no_current_page,
            print_to_file,
            hide_print_to_file,
            disable_print_to_file,
            collate,
            no_warning,
            no_network_button,
            show_help,
            use_devmode_copies,
            return_dc,
            return_ic,
            return_default,
            print_setup,
            exclusion_flags,
            exclusion_mask,
            from_page,
            to_page,
            min_page,
            max_page,
            copies,
            page_ranges,
            start_page,
            common,
        } => {
            let ranges = page_ranges
                .iter()
                .map(|text| parse_page_range(text))
                .collect::<Result<Vec<PageRangeSpec>, String>>()
                .map_err(anyhow::Error::msg)?;

            let options = PrintOptions {
                api,
                page_nums,
                selection,
                current_page,
                no_page_nums,
                no_selection,
                no_current_page,
                print_to_file,
                hide_print_to_file,
                disable_print_to_file,
                collate,
                no_warning,
                no_network_button,
                show_help,
                use_devmode_copies,
                return_dc,
                return_ic,
                return_default,
                print_setup,
                exclusion_flags,
                exclusion_mask,
                from_page,
                to_page,
                min_page,
                max_page,
                copies,
                page_ranges: &ranges,
                start_page,
                owner: common.owner,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_print(&options)?) as u8)
        }

        Command::PageSetup {
            margin,
            min_margin,
            in_hundredths_mm,
            in_thousandths_inches,
            disable_margins,
            disable_orientation,
            disable_paper,
            disable_printer,
            no_warning,
            show_help,
            return_default,
            no_network_button,
            disable_page_painting,
            paper_size,
            common,
        } => {
            let options = PageSetupOptions {
                margins: margin,
                min_margins: min_margin,
                in_hundredths_mm,
                in_thousandths_inches,
                disable_margins,
                disable_orientation,
                disable_paper,
                disable_printer,
                no_warning,
                show_help,
                return_default,
                no_network_button,
                disable_page_painting,
                paper_size,
                owner: common.owner,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_page_setup(&options)?) as u8)
        }

        Command::OpenWith {
            file,
            class,
            allow_registration,
            register_ext,
            exec,
            force_registration,
            hide_registration,
            url_protocol,
            file_is_uri,
            common,
        } => {
            let options = OpenWithOptions {
                file: &file,
                class: class.as_deref(),
                allow_registration,
                register_ext,
                exec,
                force_registration,
                hide_registration,
                url_protocol,
                file_is_uri,
                extra_flags: common.extra_flags,
            };

            Ok(emit(&show_open_with(&options)?) as u8)
        }

        Command::PropertySheet {
            title,
            pages,
            start_page,
            prop_title,
            icon,
            watermark,
            header,
            stretch_watermark,
            no_apply_now,
            has_help,
            modeless,
            rtl_reading,
            wizard,
            wizard97,
            wizard_lite,
            aero_wizard,
            wizard_has_finish,
            wizard_context_help,
            no_context_help,
            no_margin,
            resizable,
            page_has_help,
            page_hide_header,
            page_rtl,
            extra_page_flags,
            common,
        } => {
            let options = SheetOptions {
                title,
                pages: pages
                    .iter()
                    .map(|text| PageSpec::parse(text))
                    .collect(),
                start_page,
                prop_title,
                icon,
                watermark,
                header,
                stretch_watermark,
                no_apply_now,
                has_help,
                modeless,
                rtl_reading,
                wizard,
                wizard97,
                wizard_lite,
                aero_wizard,
                wizard_has_finish,
                wizard_context_help,
                no_context_help,
                no_margin,
                resizable,
                page_has_help,
                page_hide_header,
                page_rtl,
                owner: common.owner,
                extra_flags: common.extra_flags,
                extra_page_flags,
            };

            Ok(emit(&show_sheet(&options)?) as u8)
        }
    }
}

/// Runs an open or a save dialog; the two share every option.
fn run_file(
    kind: Kind,
    api: FileApi,
    label: &'static str,
    file: FileArgs,
) -> Result<u8> {
    let filters: Vec<Filter> = file
        .filters
        .iter()
        .map(|text| Filter::parse(text))
        .collect();

    let options = FileOptions {
        kind,
        api,
        label,
        title: file.title.as_deref(),
        filters: &filters,
        filter_index: file.filter_index,
        initial_dir: file.initial_dir.as_deref(),
        filename: file.filename.as_deref(),
        default_ext: file.default_ext.as_deref(),
        owner: file.common.owner,
        multiselect: file.multiselect,
        pick_folders: file.pick_folders,
        readonly: file.readonly,
        hide_readonly: file.hide_readonly,
        no_explorer: file.no_explorer,
        no_long_names: file.no_long_names,
        long_names: file.long_names,
        overwrite_prompt: file.overwrite_prompt,
        create_prompt: file.create_prompt,
        path_must_exist: file.path_must_exist,
        file_must_exist: file.file_must_exist,
        no_change_dir: file.no_change_dir,
        no_validate: file.no_validate,
        share_aware: file.share_aware,
        no_readonly_return: file.no_readonly_return,
        no_test_file_create: file.no_test_file_create,
        no_dereference_links: file.no_dereference_links,
        dont_add_to_recent: file.dont_add_to_recent,
        force_show_hidden: file.force_show_hidden,
        strict_file_types: file.strict_file_types,
        force_filesystem: file.force_filesystem,
        all_non_storage_items: file.all_non_storage_items,
        hide_mru_places: file.hide_mru_places,
        hide_pinned_places: file.hide_pinned_places,
        ok_button_label: file.ok_button_label.as_deref(),
        set_flags: file.set_flags,
        extra_flags: file.common.extra_flags,
    };

    Ok(emit(&show_file_dialog(&options)?) as u8)
}

/// Runs a find or a replace dialog; only the mode differs.
fn run_find(
    mode: Mode,
    search: &str,
    replace: &str,
    args: FindArgs,
) -> Result<u8> {
    let options = FindOptions {
        mode,
        search,
        replace,
        whole_word: args.whole_word,
        match_case: args.match_case,
        hide_up_down: args.hide_up_down,
        hide_match_case: args.hide_match_case,
        hide_whole_word: args.hide_whole_word,
        no_up_down: args.no_up_down,
        no_match_case: args.no_match_case,
        no_whole_word: args.no_whole_word,
        show_help: args.show_help,
        wrap_around: args.wrap_around,
        show_wrap_around: args.show_wrap_around,
        no_wrap_around: args.no_wrap_around,
        match_aware: args.match_aware,
        match_kashida: args.match_kashida,
        match_diac: args.match_diac,
        raw: args.raw,
        down: !args.up,
        extra_flags: args.extra_flags,
    };

    Ok(emit(&show_find(&options)?) as u8)
}

/// Parses a window handle as decimal or `0x` hexadecimal.
fn parse_isize(text: &str) -> Result<isize, String> {
    let value = text.trim();

    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        return isize::from_str_radix(hex, 16)
            .map_err(|_| format!("invalid handle '{text}'"));
    }

    value
        .parse::<isize>()
        .map_err(|_| format!("invalid handle '{text}'"))
}

/// Parses a flag word: `0x` prefixed values are hexadecimal,
/// plain values are decimal, and anything else is read as
/// hexadecimal so `ff` works too.
fn parse_flags(text: &str) -> Result<u32, String> {
    let value = text.trim();

    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        return u32::from_str_radix(hex, 16)
            .map_err(|_| format!("invalid flags '{text}'"));
    }

    if let Ok(number) = value.parse::<u32>() {
        return Ok(number);
    }

    u32::from_str_radix(value, 16)
        .map_err(|_| format!("invalid flags '{text}'"))
}

/// Parses `from-to` into a page range for `PrintDlgExW`.
fn parse_page_range(text: &str) -> Result<PageRangeSpec, String> {
    let (from, to) = text
        .split_once('-')
        .ok_or_else(|| format!("expected from-to, got '{text}'"))?;

    Ok(PageRangeSpec {
        from_page: parse_number(from)?,
        to_page: parse_number(to)?,
    })
}

/// Parses one unsigned number, rejecting empty input.
fn parse_number<T>(text: &str) -> Result<T, String>
where
    T: std::str::FromStr,
{
    text.trim()
        .parse::<T>()
        .map_err(|_| format!("invalid number '{text}'"))
}

/// Parses `id=text` into the `(text, id)` pair the task dialog
/// expects, so the command line reads in the order Windows shows
/// the button.
fn parse_button(text: &str) -> Result<(String, i32), String> {
    let (id, label) = text
        .split_once('=')
        .ok_or_else(|| format!("expected id=text, got '{text}'"))?;

    let id = parse_number::<i32>(id)?;

    Ok((label.trim().to_string(), id))
}

/// Parses `left,top,right,bottom` into a margin box.
fn parse_margins(text: &str) -> Result<Margins, String> {
    let parts: Vec<&str> = text.split(',').map(str::trim).collect();

    if parts.len() != 4 {
        return Err(format!(
            "expected left,top,right,bottom, got '{text}'"
        ));
    }

    Ok(Margins {
        left: parse_number(parts[0])?,
        top: parse_number(parts[1])?,
        right: parse_number(parts[2])?,
        bottom: parse_number(parts[3])?,
    })
}

/// Parses `width,height` into a size pair.
fn parse_pair(text: &str) -> Result<(i32, i32), String> {
    let (width, height) = text.split_once(',').ok_or_else(|| {
        format!("expected width,height, got '{text}'")
    })?;

    Ok((parse_number(width)?, parse_number(height)?))
}
