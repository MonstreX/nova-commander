# Changelog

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
