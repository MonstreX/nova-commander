# Changelog

## 0.1.0-alpha.26 - 2026-12-29

- **Windows 7 SP1 and Server 2008 R2 SP1 are enough now**, with no updates installed; before, Windows 10
  1809 was needed. Before Windows 10 the console shows 16 colours. Checked on Windows 7 SP1; Server 2012 R2
  and 2016 were not at hand.
- **On Windows a command runs in the program's own console, as in FAR**: it gets it whole, its output stays
  behind the panels (Ctrl+O, or Esc on an empty command line) and in the console's scrollback
  (Ctrl+Alt+Up / Down / PgUp / PgDn scroll it, the mouse selects there). Ctrl+Shift+Tab leaves the console to
  the running command and goes on in a new one.
- **The command line reads a line as FAR's**: `@` before a command, doskey's aliases, `if [not] exist` and
  `if [not] defined`, `set` with its list, `cls`, `pushd` and `popd`, the prompt's codes. Options > "Command
  line settings" has FAR's settings: persistent blocks, Del removes blocks, AutoComplete, the prompt's
  format, the home folder (`cd ~`).
- **Removed: the choice of a shell and the guest shell** (Alt+Shift+T, "Choose shell", "Shells..."). The
  command line is FAR's on Windows and far2l's on Linux; any shell can still be started by its name.
- **F8 in the viewer and the editor** goes through ANSI, OEM and UTF-8, then back to the code page the file was
  in at first.
- A program typed by its name alone is never taken from the folder Nova Commander was started in.
- The console's window closed by its X no longer loses the settings.
- A menu longer than the screen scrolls with its cursor.
- NetWay asks Windows itself about a server's certificate it does not know, before asking you.
- Mended: the pictures plugin could end the program when it was unloaded while a picture was read; before
  Windows 10 1607 temporary copies of read-only files stayed on the disk.

## 0.1.0-alpha.25 - 2026-12-26

- **Options > Panel settings has FAR's missing switches**: sort folder names by extension, show column
  titles, show the status line, show the files' total information, show the free size, show the number
  of background screens, show the sort mode letter, show ".." in root folders (Enter on it opens the
  drive menu), with FAR's texts and defaults.
- **The free space on plugins' panels, as in FAR** (with "Show free size" on): a phone's storage, an
  SFTP server's disk, the temporary panel's disk (empty too), and a network server's shares, which are
  real folders now as in FAR: Ctrl+F gives `\\SERVER\share`, Gray + and Gray * select shares.
- **F7 onto a name that cannot be made** says FAR's "Cannot create the folder" and why, with Retry /
  Skip / Skip all; a link that cannot be made says "Cannot create the link".
- **A read-only file moved to another disk is asked about** before its original is deleted (FAR's
  "The file is read only. Do you wish to delete it?"); skipped, it stays where it was.
- **An encrypted file copied to a USB stick** (FAT, exFAT) asks FAR's Decrypt question instead of
  failing.
- An empty copy target or `.` copies nothing and asks nothing, as in FAR; a list of separators only
  says "Incorrect target list".
- Shift+F4 with a folder's name says "It is impossible to edit the folder" instead of opening an
  editor that never finished.
- A mouse click closes the quick search (Alt+letter), as in FAR; the attributes dialog's date and time
  titles are in Russian in the Russian interface.
- For plugin authors: API 25 (the panel's free size, real names, raw selection, a name made by a mask);
  plugins built for an earlier API must be rebuilt.

## 0.1.0-alpha.24 - 2026-12-25

- **Masks in the copy and move target, as in FAR**: F6 with `*.old` renames `Folder` to `Folder.old`,
  F5 of several files with `*.bak` gives each its own copy (FAR's `ConvertWildcards`, far2l's rules on
  Linux). Typed before, the mask reached Windows as a name: "The filename, directory name, or volume
  label syntax is incorrect (os error 123)".
- **A target ending with `\` is a folder**: `newdir\` makes the folder and copies into it (it made a file
  `newdir` before), and the folders missing on the way to a new name are made. Several items for a name
  that is not there ask FAR's "Does it specify a folder name or file name?".
- **Environment variables are expanded** in the copy and move target (`%TEMP%\x`, `$HOME/x` on Linux),
  in F7's name, Shift+F4's name and the editor's "Save as", as in FAR.
- **Copy to `nul`** (`/dev/null` on Linux) reads every file and writes nothing: FAR's check that
  everything can be read.
- **The mouse works in every window over the editor and the viewer**: the editor's "File has been
  modified. Save?" and the other dialogs there took no click.
- **"Preserve all timestamps" is kept** in the copy and move dialog (F5 / F6) as you last left it, in
  the settings too, as in FAR: tick it once to keep the creation time and the folders' dates on every
  copy.
- A rename or a move within one disk asks Windows for what FAR asks: no write-through any more. Some
  disks refused it.

## 0.1.0-alpha.23 - 2026-12-22

- **Commands > Compare folders**: marks the files found only in one panel or newer there, as in FAR;
  on a FAT disk times a second or two apart count as the same. On Linux it compares as far2l does:
  every file, names case-sensitive.
- **Commands > Plugin commands** (F11) is in the menu again.
- **A folder that cannot be entered says why**: the folder, what is wrong with it ("The link leads to a
  folder that does not exist" and where it led, or which part of the path is gone), and FAR's "Jump to
  the nearest existing folder?". Before, only the system's text was shown. On Linux: Ignore / Retry, as
  in far2l.

## 0.1.0-alpha.22 - 2026-12-22

- **Photos straight from a phone**: Enter or F3 on a picture on a phone's panel opens it in the
  pictures' window, and PgDn / PgUp page through the folder's other pictures.
- **Enter on a file of a phone or a server** opens it as on a disk: the file is copied to a temporary
  folder, then opened by its association, a plugin (an archive as a panel) or the system. Before,
  Enter did nothing there.
- **F3 on a picture shows the picture** from the start, on disks too; Ctrl+Shift+F3 opens the viewer
  as before, and the pictures plugin's "View" setting turns it off.
- Fixed: moving a folder within one disk could stop at "Access denied" and go through on Retry. The
  program was counting the folder's files while moving it; such a move counts nothing now, as in FAR.

## 0.1.0-alpha.21 - 2026-12-21

- **New plugin `phones`**: an Android phone plugged in by USB as a panel, on Windows and Linux - its
  storages with their free room, folders and files. Open it from the drive menu, F11 or `phone:` on the
  command line; with one phone and one storage it opens at the storage. F3, F4 and the quick view work
  on its files; F5 / F6 copy and move both ways with the files' dates, over what is there safely (a
  whole copy first); F7, F8 and Shift+F6 work on the phone. The phone must be set to "File transfer".
- **The same phone over ADB**: with USB debugging on and Android's `adb` installed, the phone is shown
  a second time, marked "(ADB)" - faster, reading and writing at once, and its file system as far as
  Android lets one look.
- On Linux a phone the desktop opened first (GNOME, KDE) is taken over once you agree; any other
  program that holds it is named.
- Plugins: API 23 - a copy tells a plugin's panel a file's size, date and origin before it is written.

## 0.1.0-alpha.20 - 2026-12-17

- **Pictures from archives**: F3 and the quick view (Ctrl+Q) on a picture inside an archive show it as
  one on a disk, and the picture's window pages through the archive's neighbours (they are copied
  behind the screen and deleted with the window). Ctrl+Shift+F3 still opens the viewer.
- **Links in the drive menu** (Alt+F1 / Alt+F2; on Linux the location menu): your own links under
  "Links" - a folder (with environment variables), a special folder wherever the system keeps it, a
  plugin's command, on Windows a path read from a registry value, or a submenu of more links. Ctrl+L
  adds one for the panel's folder; Ins, F4, Del and Ctrl+Up / Ctrl+Down edit them.
- **New plugin `jsonxml`**: a JSON or XML document as a read-only panel - objects and elements as
  folders, values as files with the value beside them. Enter or Ctrl+PgDn on the file, `json:` /
  `xml:` on the command line, or JSON from the clipboard (F11); big documents are read in the
  background with progress and Esc. Ctrl+F puts the path (JSON pointer, XPath) on the command line.
- **New plugin `registry`** (Windows): the registry as a panel - keys as folders, values as files.
  F4 edits a value by its type, Shift+F4 makes one, F7 a key, Shift+F6 renames, F8 deletes (always
  asked), F5 / F6 copy and move between keys or to the disk as a `.reg` file, a `.reg` file is
  imported from F11; Shift+F3 shows the 32-bit view. What your rights refuse is offered as
  administrator. `reg:` opens a key from the command line.
- **New plugin `torrent`**: Enter on a `.torrent` shows the files it names with their sizes and a text
  of the rest - trackers, info hashes, the magnet link (Alt+Shift+Ins copies it), pieces, dates,
  comment.

## 0.1.0-alpha.19 - 2026-12-12

- **Order**: a release of tidying, not of features - the code regrouped and its duplicates merged,
  the documents brought up to date; the program works as in alpha.18.
- The temporary files the program leaves for a moment carry its own name now: a plugin's working copy
  `.<plugin>.nc-...` (the old `.vc-...` ones left by an earlier version are cleaned away too) and a
  file being saved `.nc-save-...`.
- **NetWay**: a WebDAV login by Digest never sends an empty client nonce, even where the system's
  random source fails.
- **Pictures** on Linux: the terminal's answer about sixel is taken the same way, now without any
  Linux-only path through the program (no change to what you see).
- README: the status points to this change log; how to build on Linux; where Linux keeps the settings.
  The third-party notices name Colorer's syntax schemes shipped in `hrc`.

## 0.1.0-alpha.18 - 2026-12-12

- **Pictures**: Esc over the whole monitor closes the picture and brings the panels back at once, as
  PictureView does; before, it came back to the picture's window first and a second Esc was needed.
  The middle mouse button still goes back to the window.
- **Pictures** on Linux: a terminal that draws sixel but names itself by no variable - Ubuntu's GNOME
  Terminal and Ptyxis, Konsole, xterm as a VT340 - now shows pictures in real pixels instead of
  squares: the program asks the terminal what it draws as it starts.

## 0.1.0-alpha.17 - 2026-12-10

- **Pictures**: a camera's RAW file (CR2, CR3, NEF, ARW, DNG, ORF, RW2, RAF, PEF and others) is shown:
  its embedded preview at once, then on Windows the full picture by Windows' codecs where they are
  installed; on Linux the largest preview the camera put in the file.
- **Pictures**: faster - a picture's pixels are made by every core of the processor, the pictures shown
  before stay decoded so going back is instant, and switching to the next one keeps the old picture on
  the screen until the new one is ready instead of a black window.
- **Pictures**: Ctrl+C / Ctrl+Ins copy the picture shown to the clipboard as a picture, to paste it in a
  chat as a screenshot; the middle mouse button shows it over the whole monitor in a window without
  frames (on Linux where there is a display, X11 or Wayland), and back by the button again or Esc.
- The command line's completion list no longer flickers while typing.
- A command's output starts at the bottom of the screen by the command line and scrolls up from there,
  as in FAR - before, with the panels hidden, it started at the top of an empty screen.
- Windows' `C:\Documents and Settings` opens as in FAR, showing `C:\Users`.
- A folder you may not read (another account's profile) opens as in FAR: the "Access denied" question,
  and Ok reads it with administrator rights; run as an administrator, the program reads it at once.
- The ` →` after a link's name in the panels is now a switch, **Show an arrow after link names** in
  Options > Panel settings, off by default as FAR shows none; the status line still names the link's
  target.

## 0.1.0-alpha.16 - 2026-12-09

- **NetWay**: sessions imported from NetBox's export files keep their settings as written in NetBox:
  a remote directory with Cyrillic letters, a folder with spaces or a key's path with backslashes no
  longer comes over encoded (such as "%EF%BB%BF/1%D0%A1" for "/1С"). Sessions imported before keep the
  encoded text: import the file again.
- **NetWay**: a session whose remembered remote directory no longer exists on the server connects and
  opens the home folder, as WinSCP does, instead of failing with "Failed to change directory"; a folder
  named in the address is still required.

## 0.1.0-alpha.15 - 2026-12-08

- **Updates**: the release's notes are wrapped to the width their list shows, so no line ends cut off
  with `»`; the window is as wide as the screen allows, up to 100 columns.
- A file name with a letter written as a base letter and a combining mark (such as "й" as
  "и" + U+0306) no longer shifts the rest of its screen row in the Windows console: the letter is
  shown composed, and the panels' frames stay in place.

## 0.1.0-alpha.14 - 2026-12-04

- **Updates**: the window shows the release's notes in a list of their own that scrolls (Tab or the
  mouse goes into it; the arrows, PgUp/PgDn and the wheel scroll it), nothing cut off; the release's
  page is in a line Ctrl+Ins copies, and **Open the page** opens it in the browser.
- **Updates**: the report before the update comes before the notes, so no item of it goes under the
  buttons on a short console; when GitHub's web pages cannot be read, the check says so instead of
  "the newest version".
- The mouse wheel scrolls a list in any dialog.
- **Pictures**: the quick view's picture no longer covers the command line's completion list.

## 0.1.0-alpha.13 - 2026-12-04

- **Updates**: when this version is the newest, the check tells the day it was released, its notes and
  where all releases are; a newer release offered tells its day too.

## 0.1.0-alpha.12 - 2026-12-04

- **Updates**: when GitHub refuses the check (status 403: it answers 60 checks an hour from one address,
  used up behind a VPN or a provider's shared address), the releases are read from GitHub's web pages,
  which have no such limit; if that fails too, the message says what happened and when to try again.
- **Updates**: before the update a report shows what it needs, each item marked: the package for this
  system and its size, its checksum, the program's folder writable, free space. Update is offered only
  when all are met; otherwise the report says what to put right. The release's notes read without
  markdown's marks and are wrapped to the window; a failed check or update says which and why.
- The first start is in **English**, as FAR's (it followed the system's language); Options > Languages
  changes it as before.
- **Pictures**: the quick view (Ctrl+Q) shows pictures in real pixels as PictureView's does, and
  "Decoding..." while a big one decodes; a phone's photo stands as its EXIF says; half transparent
  pixels are laid over the background in real pixels; icons whose PNG images are not RGBA open; a file
  named as a picture that is none goes on to the program on Enter. Plugin API 20.

## 0.1.0-alpha.11 - 2026-12-03

- **Pictures in real pixels in Windows' classic console**, as FAR's PictureView draws them: the picture
  is painted in a window of the program's own over the console's cells (the mouse passes through it to
  the console), hidden under menus and dialogs, and it follows Alt+F9. The Pictures plugin's "Display
  module" has "Window" for it; "Auto" chooses it in the classic console by itself. The program now
  carries a manifest naming Windows 8 and later (such a window needs it). Plugin API 19.
- **Alt+F9** no longer leaves a sideways scroll bar after the second press: the console is maximized to
  the cells its window shows whole, its vertical scroll bar counted.
- The key bar shows "Video" for Alt+F9 in the panels, the viewer, the editor, the quick view, the info
  panel and the help, as FAR does.
- **DBF tables** open in the code page their header names (the language driver's byte: 866 or 437 as
  DOS', 1251 or 1252 as Windows'), so a DOS table is no longer garbled until F8; the configuration's
  "Default coding" is for tables that name none.

## 0.1.0-alpha.10 - 2026-12-03

- **DBF tables** (a new plugin after FAR's LookDBF): F3 or Enter on a `.dbf` file opens the table in a
  window of its own - dBase III / IV / 5, FoxPro and Visual FoxPro with their memo files, code pages,
  null flags and variable-length fields. LookDBF's keys: moving, hiding, narrowing and renaming
  columns, marking records, sums of the numeric fields, the structure (F2); editing a field or a
  record, deleting and restoring, packing; search with masks and by up to two conditions, replace;
  export to text, HTML or a new DBF table, sorted by up to three fields, and import of another table;
  templates beside the table, the `dbf:` prefix with LookDBF's options, help in English and Russian.
- **Pictures** (a new plugin after FAR's PictureView): BMP, GIF, JPEG, PNG and APNG, WebP, TIFF with
  its pages, ICO, TGA, QOI, PNM, DDS, HDR, EXR and farbfeld open in a window of their own, decoded in
  the background; animations play. Drawn in character cells with 24-bit colours everywhere, and in real
  pixels where the terminal draws them (sixel in Windows Terminal, foot, mlterm, mintty; kitty's
  protocol in kitty, WezTerm, Ghostty). PictureView's keys and mouse: the panel's next and previous
  pictures, fit / fill / 100% / zoom, scrolling and dragging, marking files, full screen, the title and
  quick view templates; quick view (Ctrl+Q) shows pictures too. Settings under PictureView's names,
  help in English and Russian.
- **Alt+F9** maximizes the console's window or gives it back its size, as in FAR, from any window
  (Commands > Video mode too); in Windows Terminal its window is maximized.
- Shift+Enter on ".." opens the panel's own folder in Explorer, as in FAR.
- A file a plugin opens in the viewer or the editor shows the plugin's title and code page, and the
  editor's question about a read-only file no longer leaves the plugin waiting.
- Plugins are built for plugin API 18 (a plugin's own window, its view of a file in F3 and quick view,
  real pixels).

## 0.1.0-alpha.9 - 2026-12-03

- **NetWay copies like the disks**: F5 / F6 on a connected session (SFTP, FTP, SCP, WebDAV, S3) go
  through the program's own copy dialog and engine - one progress window with Background and Pause,
  the same questions, "Retry skipped", filters and several targets. The copy dialog's "Transfer
  settings..." opens NetBox's transfer settings (with "Use same settings next time"), and their line
  shows what they change; the copy applies them as WinSCP does: file names' case and the characters
  Windows refuses, text mode by masks, the rights an upload gets, timestamps kept or not, read-only and
  archive marks, the speed limit, and resume through `.filepart` (an interrupted copy goes on where it
  stopped). NetBox's own copy dialog and "Transfer on background" are gone.
- **"Verify the copies" on a server** compares the server's own sum of the file (SHA-256 over SSH by
  `sha256sum`, over FTP by `HASH` or `XSHA256`) with the disk's, so nothing is read back over the
  network; where the server counts none, the copy is read back.
- Server copies through the engine are as fast as NetWay's own copy was (measured with many small files
  and a big one each way over SFTP); with "Use same settings next time" NetBox's settings are kept for
  the next copy, the other direction's own (an upload's permissions, a download's read-only) included.
  On Linux the text mode leaves the lines as they are (the disk's LF is the server's).
- A copy into a server's root folder over FTP or SCP no longer fails.
- The program's version is shown at the start of the user screen and in the help's contents, as FAR
  shows its own.
- A plugin's Alt+letter keys work in any keyboard layout (NetWay's Alt+Shift+W with a Russian layout).
- Plugins are built for plugin API 16.

## 0.1.0-alpha.8 - 2026-12-02

- **Updates from the releases**: Options > "Check for updates" reads the program's releases on GitHub
  and offers a newer version with its notes. "Update" downloads the package for this system (Esc stops
  it), checks its SHA-256 against the one the release gives, and puts its files in place of the
  program's (the running program and plugins renamed, everything put back if one file cannot be
  replaced); the new version runs from the next start. System settings > "Check for updates once a day"
  (off by default) does it at the first start of a day. Only the program's name and version are sent.
  Downloads go through the system: WinHTTP on Windows, curl or wget on Linux.
- **Checksums plugin**, after FAR's Integrity Checker (F11 > Checksums): generate CRC32, MD5, SHA1,
  SHA-256, SHA-512 or SHA3-512 lists (one list, one per file or one per folder, or onto the screen),
  validate files against a list, compare the panels' files or a file with the clipboard's sum, verify
  Windows' digital signatures, and a benchmark of the sums.
- **NetWay**: "Calculate checksum" (Alt+Shift+W) computes the selected remote files' sums on the server
  (over SSH by `sha256sum` and its kin, over FTP by `HASH` or `XSHA256` and the like); FAR's NetBox
  sessions can be imported.
- The console's title follows the window in front (the active panel's folder, the viewer's or the
  editor's file), as FAR's.

## 0.1.0-alpha.7 - 2026-12-02

- **Error messages show the whole reason**: the system's text is wrapped over several lines (as FAR's)
  instead of being cut in the middle; Ctrl+C / Ctrl+Ins copy the message, and the error questions of
  copying, deleting and attributes have a "Copy" button that puts the whole text into the clipboard.
- **Process list**: Ctrl+F7 switches between the process tree and a flat list.
- **Confirmations > Copy and Move** as FAR's: switched off, an existing file is replaced without a
  question (plugins' background copies too); "Overwrite and delete R/O files" sets the copy dialog's
  "Also ask on R/O files".
- **Dialogs' autocomplete as FAR's**: an empty first line stands for what is typed, Enter goes to the
  dialog with the line chosen, a click on a line takes it; a plugin's path line with no history
  completes files too.
- **Long menu lines** shift each only until its end shows (the editor's "All" list together), as FAR's.
- Fixes found by a review: an extraction cancelled over a file keeps the old file; the help no longer
  reads a user's help file again on Back; Esc stops the Recycle Bin check of a big folder; the history's
  save lock is the system's; on Linux `cd /folder` on a plugin's panel asks the disk off the screen's
  thread and symbolic links in archives are extracted as links.

## 0.1.0-alpha.6 - 2026-12-02

- **Autocomplete in dialogs**, as FAR's: typing in an edit line with a history lists its lines
  starting with the text; the path lines (the copy's target, F7, Shift+F4, "Save as", folder
  shortcuts, the plugins' path lines) list the files and folders too. Dialog settings > "AutoComplete
  in edit controls" turns it off.
- **Long menu lines shift** as in FAR (Alt+Left / Alt+Right, Ctrl+Alt by twenty, Alt+Home / Alt+End)
  in the histories, the plugins' menus, the user menu, the filters, the folder shortcuts and the edited
  lists.
- **F12 over a task's progress or Find's results** opens the Screens list, as FAR's.
- F5's "With symlinks" choice is remembered (far2l's); a copy onto or into itself is reported with
  FAR's help topic on F1.
- **Safer deletion and settings**: a folder bigger than the Recycle Bin is asked about instead of being
  deleted for good; two copies of the program no longer overwrite each other's history; settings files
  carry a version, so a changed default reaches older files (the deletion's total bar is on again).
- **Linux**: only the system's `sudo` (owned by root, setuid) gets the password; the guest shell's
  script folders of a program that crashed are removed at the next start; Shift+F9 and Alt+Shift+F9 in
  the Location menu reach the plugins.

## 0.1.0-alpha.5 - 2026-12-01

- **The plugins' help** in English and Russian, as FAR's plugins': F1 on a plugin's panel, menu or
  dialog opens its topic, Shift+F1 in the plugins' menus the item's plugin's help, Shift+F2 in the help
  lists the loaded plugins' help; a wrong command of the command prefixes or `arc:` shows its topic.
- **HlfViewer** as a plugin: the help opens a `.hlf` file itself and shows the topic being edited.
- **Fixes that lost data**: the editor's save into a folder it may not write, extraction's modes and
  overwrites, names that differ only by case, a move into an archive deleting only what went in, links
  put into archives as links, NetWay's overwrite through a `.filepart` file.
- **FAR's keys**: Ctrl+Shift+F3 / F4 (the internal viewer and editor), Alt+Shift+F9 (the current
  plugin's settings) on the panels and in the drive menu, Shift+F9 there; the help's F7 and middle
  button.
- Plugins' temporary files private to the user; nothing read from the disk on the screen's thread for a
  user's help file; the copy's failures in the language chosen; on Linux F1 in sudo's password dialog,
  Ctrl+A's walk stopping at mounts, a typed `/folder` leaving a plugin's panel.
- Fixes found by a review of the whole program.

## 0.1.0-alpha.4 - 2026-12-01

- **Help (F1)** for the whole program, in English and Russian, as FAR's: the panels and their modes,
  the menus and every settings dialog, file operations, find, the histories, tasks and screens, the user
  menu, associations, shortcuts and filters, the viewer and the editor with their dialogs, regular
  expressions, themes, languages, the guest shell and the user screen. F1 opens the topic of the panel,
  dialog, menu or question in front.
- **Linux**: started from the desktop (a launcher, a file manager's double click) with no terminal, the
  program opens itself in your terminal emulator (`$TERMINAL`, `x-terminal-emulator`, `gnome-terminal`,
  `konsole`, `xfce4-terminal`, `xterm`...) instead of ending with nothing shown, and says so when none is
  found. The package has `install-desktop-entry.sh`, which adds the program to the application menu.
- A test fix for Linux builds.

## 0.1.0-alpha.3 - 2026-11-30

- **Linux**, following far2l where Linux differs from Windows: the panels with permissions, owners and
  groups, links, change times and folders watched by inotify; the terminal behind the panels and the
  guest shells; far2l's Location menu instead of the drive menu (mounts,
  its options and templates); Unix attributes in the attributes dialog; the freedesktop Trash; the
  process list (Ctrl+W); elevation through `sudo` with the program asking for the password; the shipped
  plugins, archives through the system's 7-Zip (`7z.so`). Packaged as a `.tar.gz` folder.
- **Languages**: the interface in English or Russian (Options > Languages), the plugins' texts too, in
  FAR's `.lng` files beside the program; other languages are added as files of their own.
- **Help (F1)** as FAR's help window: its files beside the program in English and Russian, links,
  Alt+F1 / BS back, F7's search, F5's full screen; the first topics are the keyboard reference, the
  command line, the service commands, fast find and the sort modes, and F1 in fast find, the sort menu
  and on a failed command opens their own. The other topics come next.
- Fixes found by a review of the Linux port and by daily use.

## 0.1.0-alpha.2 - 2026-11-22

- The program's own icon and version information in its executable.
- A command left running when its screen closed (the program exited with a command in the background, a
  background command removed) no longer stays behind: what the program waits for ends with it, while
  what a command started to go on running (`start notepad`) still does.
- Built with Rust 1.100; the dependencies on their latest versions.
- Linux (in progress, not released yet): local dates, permissions as far2l shows them, links to folders,
  change times and folders watched by inotify in the panels.
- CI on GitHub Actions.

## 0.1.0-alpha.1 - 2026-11-22

The first public build.

- Two FAR-style panels with FAR's view modes, sorting, highlighting, the drive menu, the user menu,
  associations, shortcuts, histories, Find file / Find folder, the tree panel, quick view, the info panel.
- File operations on worker threads with FAR's dialogs, progress and questions.
- The embedded terminal (ConPTY) and the guest shells.
- The viewer and the editor for files of any size: code pages, search and replace, bookmarks, vertical
  blocks, Colorer's syntax highlighting, hex editing, the "Code editing mode".
- Plugins through the C ABI (API 11): archive (7-Zip), netway (SFTP, SCP, FTP(S), WebDAV, S3),
  tmppanel, network, proclist, compare, emenu, commands, samefolder, filecase and the editor plugins.
