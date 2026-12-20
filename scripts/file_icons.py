#!/usr/bin/env python3
"""Sort the file names Material Icon Theme (MIT) knows into the few types the
SFTP lists' color icons tell apart, and draw those icons.

The theme has an icon for every language and tool. ShellRS takes what it
knows of names and extensions, not its variety: a dozen of them in one list
say less than a few kinds do (issue #227). TYPES below says which of the
theme's icons stand for which type; anything else is a plain file. This
writes the lookup tables to src/explorer/file_icons_table.rs, formatted with
rustfmt, and the icons to assets/icons/files/, with the theme's license.
`code.svg` there is ShellRS's own and is not touched.

    npm pack material-icon-theme@<version>
    mkdir material && tar xzf material-icon-theme-<version>.tgz -C material
    python3 -I scripts/file_icons.py material/package

Run it again with a newer package to take the theme's new associations.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

# The theme's icons standing for each type (`FileType`).
TYPES = {
    "Script": ["console", "powershell", "exe", "dll", "lib"],
    "Code": [
        "python", "jupyter", "javascript", "typescript", "react", "react_ts",
        "vue", "html", "css", "sass", "less", "java", "javaclass", "kotlin",
        "scala", "go", "rust", "c", "cpp", "h", "hpp", "csharp", "php", "ruby",
        "lua", "perl", "r", "swift", "dart", "proto", "graphql", "jinja",
        "diff",
    ],
    "Config": [
        "settings", "tune", "json", "yaml", "toml", "xml", "lock", "hosts",
        "nginx", "systemd", "git", "vim", "editorconfig", "makefile",
        "cmake", "gradle", "maven", "nodejs", "npm", "yarn", "go-mod",
        "python-misc", "gemfile", "terraform", "hcl", "nix", "vagrant",
        "jenkins",
    ],
    # The one tool with an icon of its own: its whale is known at a glance.
    "Docker": ["docker"],
    "Archive": ["zip", "jar", "disc", "android"],
    "Image": ["image", "svg", "favicon"],
    "Media": ["audio", "video"],
    "Document": [
        "markdown", "readme", "license", "changelog", "authors",
        "contributing", "pdf", "word", "table", "powerpoint", "epub", "email",
    ],
    "Key": ["key", "certificate"],
    "Database": ["database"],
}

# What the theme leaves to VS Code's languages, and what it knows under an
# icon of another type. These win over the theme's own.
EXTRA_EXTENSIONS = {
    **{ext: "Config" for ext in [
        "service", "socket", "timer", "mount", "automount", "slice", "target",
    ]},
    "appimage": "Script",
    "class": "Code",
    "dex": "Code",
    "patch": "Code",
    "pyc": "Code",
    "smali": "Code",
    "egg": "Archive",
    # On a server, a disk image rather than a picture.
    "img": "Archive",
    "whl": "Archive",
}
EXTRA_NAMES = {
    "androidmanifest.xml": "Config",
    "gradlew": "Script",
    "gradlew.bat": "Script",
    "security": "Document",
    "security.md": "Document",
    "ssh_config": "Config",
    "sshd_config": "Config",
    **{name: "Key" for name in [
        "authorized_keys", "known_hosts", "id_rsa", "id_dsa", "id_ecdsa",
        "id_ed25519",
    ]},
    **{name: "Config" for name in [".vimrc", "_vimrc", ".gvimrc", ".exrc", ".viminfo"]},
}

# What the theme takes for something it seldom is on a server: a copy kept
# aside (.bak), a capture of network traffic (.cap), bytes of any kind.
EXCLUDED_EXTENSIONS = {"bak", "cap", "data", "enc", "raw"}
EXCLUDED_NAMES = {"celerybeat.pid", "cdp.pid", "security.txt", "yarn-error.log"}

# For each icon's file, the theme's icon it is drawn from
# and its one color. Yellow is the folder's alone, as in Windows, WinSCP and
# Xftp, so that folders and files are told apart at a glance.
COLOR_ICONS = {
    "folder": ("folder", "#ffca28"),
    "script": ("console", "#43a047"),
    "config": ("settings", "#78909c"),
    "docker": ("docker", "#0288d1"),
    "archive": ("zip", "#e0662f"),
    "image": ("image", "#26a69a"),
    "media": ("video", "#ab47bc"),
    "document": ("document", "#42a5f5"),
    "key": ("key", "#ef5350"),
    "database": ("database", "#7e57c2"),
    "other": ("file", "#90a4ae"),
}

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets" / "icons" / "files"
TABLE = ROOT / "src" / "explorer" / "file_icons_table.rs"


def main(package: Path) -> None:
    manifest = json.loads((package / "dist" / "material-icons.json").read_text())
    version = json.loads((package / "package.json").read_text())["version"]
    definitions = manifest["iconDefinitions"]
    type_of = {icon: kind for kind, icons in TYPES.items() for icon in icons}
    drawn = {icon for icon, _ in COLOR_ICONS.values()}
    missing = sorted((type_of.keys() | drawn) - definitions.keys())
    if missing:
        sys.exit(f"not in the theme: {', '.join(missing)}")

    names = {}
    for key, icon in manifest["fileNames"].items():
        key = key.lower()
        if icon in type_of and "/" not in key and key not in EXCLUDED_NAMES:
            kind = type_of[icon]
            # A language's own dot file (.luacheckrc) holds its settings.
            names[key] = "Config" if kind == "Code" and key.startswith(".") else kind
    extensions = {
        key.lower(): type_of[icon]
        for key, icon in manifest["fileExtensions"].items()
        if icon in type_of and "/" not in key and key.lower() not in EXCLUDED_EXTENSIONS
    }
    tables = {
        "FILE_NAMES": names | EXTRA_NAMES,
        "FILE_EXTENSIONS": extensions | EXTRA_EXTENSIONS,
    }

    ASSETS.mkdir(parents=True, exist_ok=True)
    for name, (icon, color) in COLOR_ICONS.items():
        source = (package / "dist" / definitions[icon]["iconPath"]).resolve()
        (ASSETS / f"{name}.svg").write_text(drawn_in(color, sized(source.read_text())))
    (ASSETS / "LICENSE").write_text((package / "LICENSE").read_text())

    TABLE.write_text(rust_tables(version, tables))
    subprocess.run(["rustfmt", "--edition", "2024", str(TABLE)], check=True)
    print(
        f"{len(COLOR_ICONS)} icons, {len(tables['FILE_NAMES'])} names and "
        f"{len(tables['FILE_EXTENSIONS'])} extensions from Material Icon Theme {version}"
    )


def sized(svg: str) -> str:
    """The icon drawn at 16 px. GPUI renders an SVG image at twice its own
    size, so a 16-px icon is sharp on a 2× screen and halves cleanly on a 1×
    one, whatever its view box."""
    svg = svg.strip()
    match = re.match(r"<svg\b([^>]*)>", svg)
    if not match:
        sys.exit("not an SVG")
    attributes = re.sub(r'\s(width|height)="[^"]*"', "", match.group(1))
    return f'<svg width="16" height="16"{attributes}>{svg[match.end():]}\n'


def drawn_in(color: str, svg: str) -> str:
    """The icon in `color` alone."""
    svg, count = re.subn(r'fill="#[0-9a-fA-F]{3,8}"', f'fill="{color}"', svg)
    if count == 0:
        sys.exit("an icon has no color to change")
    return svg


def rust_tables(version: str, tables: dict) -> str:
    lines = [
        f"//! Generated by `scripts/file_icons.py` from Material Icon Theme {version}",
        "//! (MIT, assets/icons/files/LICENSE). Do not edit by hand.",
        "//!",
        "//! Keys are lowercase, sorted for a binary search. What is in neither",
        "//! table is a plain file.",
        "",
        "use super::file_icons::FileType::{self, *};",
        "",
    ]
    for name, table in tables.items():
        lines.append(f"pub(super) const {name}: &[(&str, FileType)] = &[")
        lines += [
            f"    ({json.dumps(key, ensure_ascii=False)}, {kind}),"
            for key, kind in sorted(table.items())
        ]
        lines += ["];", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
