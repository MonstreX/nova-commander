#!/bin/sh
# Adds Nova Commander to the desktop's application menu, for this user only (no root needed): a desktop
# entry that runs the program from this folder in a terminal, as far2l's `far2l-tty.desktop` does.
# `--remove` takes the entry away again.
set -e

here=$(cd "$(dirname "$0")" && pwd)
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
entry="$apps/nova-commander.desktop"

if [ "$1" = "--remove" ]; then
    rm -f "$entry"
    echo "Removed $entry"
    exit 0
fi

if [ ! -x "$here/nova-commander" ]; then
    echo "No nova-commander beside this script in $here" >&2
    exit 1
fi

# The desktop entry's quoting (the Desktop Entry Specification, "The Exec key"): a backslash written
# as four, a double quote, backquote and dollar sign after two, a per cent sign doubled.
program=$(printf '%s' "$here/nova-commander" |
    sed -e 's/\\/\\\\\\\\/g' -e 's/["`$]/\\\\&/g' -e 's/%/%%/g')
# A plain string's only escape: a backslash written as two.
icon=$(printf '%s' "$here/nova-commander.png" | sed -e 's/\\/\\\\/g')

mkdir -p "$apps"
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Nova Commander
GenericName=File manager
GenericName[ru]=Файловый менеджер
Comment=Two-panel console file manager in the style of FAR Manager
Comment[ru]=Двухпанельный консольный файловый менеджер в стиле FAR Manager
Exec="$program"
Icon=$icon
Terminal=true
Categories=Utility;FileManager;System;FileTools;
Keywords=files;manager;commander;far;
StartupNotify=true
EOF
chmod 644 "$entry"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps" >/dev/null 2>&1 || true
fi
echo "Added $entry"
