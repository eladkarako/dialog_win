# dialog_win

<img src="resources/logos/app.png" />

Native Unicode Windows dialogs from the command line.

Every command keeps stdout empty. The summary, `key:value` data lines, and final `state:ok`, `state:cancel`, or `state:error` line are written to stderr, so stdout can be redirected or piped safely. Exit codes are `0` for a confirmed result, `3` when the user cancelled, and `4` when Windows reported a failure.

## Supported dialogs

| Command | Windows entry point(s) |
| --- | --- |
| `message` | `MessageBoxW`, `MessageBoxExW`, `MessageBoxIndirectW` |
| `task` | `TaskDialog`, `TaskDialogIndirect` |
| `open` | `GetOpenFileNameW`, `IFileOpenDialog` |
| `save` | `GetSaveFileNameW`, `IFileSaveDialog` |
| `folder` | `SHBrowseForFolderW`, `IFileOpenDialog` folder mode |
| `color` | `ChooseColorW` |
| `font` | `ChooseFontW` |
| `find` | `FindTextW` |
| `replace` | `ReplaceTextW` |
| `print` | `PrintDlgW`, `PrintDlgExW` |
| `page-setup` | `PageSetupDlgW` |
| `open-with` | `SHOpenWithDialog` |
| `property-sheet` | `PropertySheetW` |

Run any command with `--help` for its full set of options.

> Screenshots were captured on Windows 11; the exact appearance depends on the Windows version, theme, and display settings.

## Message box

### Icon variations

#### No icon

```powershell
cargo run -- message --title "Notice" --text "No icon is shown." --buttons ok --icon none
```

![Message box with no icon](resources/screenshots/message-icon-none.png)

#### Information icon

```powershell
cargo run -- message --title "Information" --text "Your settings were saved." --buttons ok --icon information
```

![Message box with an information icon](resources/screenshots/message-icon-information.png)

#### Warning icon

```powershell
cargo run -- message --title "Warning" --text "Unsaved changes will be lost." --buttons yes-no-cancel --icon warning
```

![Message box with a warning icon](resources/screenshots/message-icon-warning.png)

#### Error icon

```powershell
cargo run -- message --title "Error" --text "The file could not be opened." --buttons ok --icon error
```

![Message box with an error icon](resources/screenshots/message-icon-error.png)

#### Question icon with the second button focused

```powershell
cargo run -- message --title "Confirm" --text "Continue?" --buttons yes-no --icon question --default-button two
```

![Confirm message box with a question icon and the second button focused](resources/screenshots/message-confirm-question.png)

### Right-to-left and alignment variations

#### Right-aligned text without RTL

```powershell
cargo run -- message --title "Warning" --text "Unsaved changes." --buttons yes-no-cancel --icon warning --right-align
```

![Warning message box with right-aligned text](resources/screenshots/message-right-align.png)

#### Right-to-left reading order

```powershell
cargo run -- message --title "Warning" --text "Unsaved changes." --buttons yes-no-cancel --icon warning --rtl
```

![Warning message box mirrored for right-to-left reading](resources/screenshots/message-rtl.png)

#### Right-to-left reading order with right-aligned text

```powershell
cargo run -- message --title "Warning" --text "Unsaved changes." --buttons yes-no-cancel --icon warning --rtl --right-align
```

![Warning message box mirrored and right-aligned for right-to-left reading](resources/screenshots/message-warning-rtl-right-align.png)

### API variations

#### `MessageBoxW`

```powershell
cargo run -- message --title "Saved" --text "Your changes were saved." --buttons ok --icon information --api w
```

![Saved message box shown through MessageBoxW](resources/screenshots/message-api-w.png)

#### `MessageBoxExW` with a language id

```powershell
cargo run -- message --title "Confirm" --text "Continue?" --api ex-w --language-id 1033
```

![Confirm message box shown through MessageBoxExW](resources/screenshots/message-confirm-ex-w.png)

#### `MessageBoxIndirectW` with an information icon

```powershell
cargo run -- message --title "Done" --text "Finished." --api indirect-w --icon information
```

![Done message box shown through MessageBoxIndirectW](resources/screenshots/message-done-indirect-w.png)

## Task dialog

```powershell
cargo run -- task --title "Update Ready" --main "A new version is available." --content "Install it now or wait until later." --icon information --common-buttons ok-cancel --footer "You can change this later."
```

![Task dialog with an information icon and a footer](resources/screenshots/task-update-ready.png)

## Open file

```powershell
cargo run -- open --title "Open File" --filter "Text files|*.txt;*.md" --filter "All files|*.*" --initial-dir "C:\Users\Elad\RustroverProjects\dialog_win" --filename "README.md"
```

![Modern open-file dialog](resources/screenshots/open-file-dialog.png)

## Save file

```powershell
cargo run -- save --title "Save File" --filter "Text files|*.txt;*.md" --filter "All files|*.*" --initial-dir "C:\Users\Elad\RustroverProjects\dialog_win" --filename "notes.txt" --default-ext "txt" --overwrite-prompt
```

![Modern save-file dialog](resources/screenshots/save-file-dialog.png)

## Folder picker

```powershell
cargo run -- folder --title "Choose a Folder" --initial-dir "C:\Users\Elad\RustroverProjects\dialog_win"
```

![Modern folder picker](resources/screenshots/folder-picker.png)

## Color picker

```powershell
cargo run -- color --initial "#336699" --format rgb --full-open --show-help --custom-color "#336699" --custom-color "#FF8800"
```

![Color dialog with the full palette and custom colors](resources/screenshots/color-picker.png)

## Font picker

```powershell
cargo run -- font --source screen --family "Segoe UI" --size 11 --effects --color "#336699" --show-help
```

![Font dialog with effects and color enabled](resources/screenshots/font-picker.png)

## Find dialog

```powershell
cargo run -- find --search "dialog" --match-case --whole-word --wrap-around
```

![Find dialog with match-case and whole-word enabled](resources/screenshots/find-dialog.png)

## Replace dialog

```powershell
cargo run -- replace --search "old" --replace "new" --match-case --wrap-around
```

![Replace dialog pre-filled with search and replacement text](resources/screenshots/replace-dialog.png)

## Print dialog

```powershell
cargo run -- print --api print-dlg --no-warning
```

![Classic Print dialog](resources/screenshots/print-dialog.png)

## Page setup dialog

```powershell
cargo run -- page-setup --margin 1000,1000,1000,1000 --no-warning
```

![Page Setup dialog with margins and paper settings](resources/screenshots/page-setup-dialog.png)

## Open with dialog

```powershell
cargo run -- open-with --file "C:\Users\Elad\RustroverProjects\dialog_win\README.md" --allow-registration
```

![Windows Open With dialog](resources/screenshots/open-with-dialog.png)

## Property sheet

```powershell
cargo run -- property-sheet --title "Demo" --page "General|Hello from the first page." --page "Details|More information here." --has-help
```

![Two-page property sheet with Help enabled](resources/screenshots/property-sheet.png)
