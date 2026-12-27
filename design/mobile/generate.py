#!/usr/bin/env python3
"""Writes the phone and tablet apps' design constants from tokens.json and icons/:

  shellrs-android  app/src/main/java/com/shellrs/android/design/Tokens.kt, Lucide.kt
  shellrs-ios      ShellRS/Design/Tokens.swift, Lucide.swift
                   ShellRS/Assets.xcassets/AccentColor.colorset/Contents.json

  generate.py          writes them
  generate.py --check  says which are out of date instead, and fails if any is

  SHELLRS_ANDROID_DIR  the shellrs-android checkout, beside shell-rs unless set
  SHELLRS_IOS_DIR      the shellrs-ios checkout, beside shell-rs unless set

Both apps commit what this writes: a build of theirs does not need shell-rs's checkout for it.
"""
import json
import math
import os
import re
import sys
import xml.etree.ElementTree as ElementTree

HERE = os.path.dirname(os.path.abspath(__file__))
SIBLINGS = os.path.join(HERE, "..", "..", "..")
ANDROID = os.path.abspath(os.environ.get("SHELLRS_ANDROID_DIR", os.path.join(SIBLINGS, "shellrs-android")))
IOS = os.path.abspath(os.environ.get("SHELLRS_IOS_DIR", os.path.join(SIBLINGS, "shellrs-ios")))

NOTICE = "Written by shell-rs's design/mobile/generate.py from its tokens.json: change that, not this."
ICON_NOTICE = "Written by shell-rs's design/mobile/generate.py from its icons/: change those, not this."


# Tokens

def camel(name):
    """text-soft -> textSoft, ansi-10 -> ansi10"""
    first, *rest = name.split("-")
    return first + "".join(part.capitalize() for part in rest)


def argb(value):
    """A colour as 0xAARRGGBB."""
    if value.startswith("#"):
        return 0xFF000000 | int(value[1:], 16)
    r, g, b, a = re.fullmatch(r"rgba\((\d+), (\d+), (\d+), ([\d.]+)\)", value).groups()
    return round(float(a) * 255) << 24 | int(r) << 16 | int(g) << 8 | int(b)


def number(value):
    return re.fullmatch(r"([\d.]+)(px)?", value).group(1)


class Tokens:
    def __init__(self, path):
        with open(path, encoding="utf-8") as file:
            tokens = json.load(file)
        self.colors = [
            (camel(t["name"]), argb(t["value"]["light"]), argb(t["value"]["dark"])) for t in tokens["color"]["tokens"]
        ]
        self.styles = [
            (camel(s["name"].removeprefix("t-")), number(s["fontSize"]), number(s["lineHeight"]), s["fontWeight"],
             group["name"] != "界面")
            for group in tokens["type"]["groups"] for s in group["styles"]
        ]
        self.spaces = self.sizes(tokens, "spacing", "space-")
        self.radii = [r for r in self.sizes(tokens, "radius", "radius-") if r[0] != "full"]
        self.dimens = self.sizes(tokens, "size", "size-")
        self.opacities = self.sizes(tokens, "opacity", "opacity-")

    @staticmethod
    def sizes(tokens, group, prefix):
        return [(camel(t["name"].removeprefix(prefix)), number(t["value"])) for t in tokens[group]["tokens"]]


def kotlin_tokens(tokens):
    fields = "\n".join(f"    val {name}: Color," for name, _, _ in tokens.colors)
    palette = lambda index: "\n".join(f"    {c[0]} = Color(0x{c[index]:08X})," for c in tokens.colors)
    spaces = "\n".join(f"    val x{name} = {value}.dp" for name, value in tokens.spaces)
    radii = "\n".join(f"    val {name} = {value}.dp" for name, value in tokens.radii)
    dimens = "\n".join(f"    val {name} = {value}.dp" for name, value in tokens.dimens)
    opacities = "\n".join(f"    const val {name} = {value}f" for name, value in tokens.opacities)
    styles = "\n".join(
        f"    val {name} = style({size}, {line}, {weight}{', mono = true' if mono else ''})"
        for name, size, line, weight, mono in tokens.styles)
    return f"""package com.shellrs.android.design

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// {NOTICE}

/** The colours of one appearance: [LightPalette] or [DarkPalette]. */
@Immutable
class Palette(
    val isDark: Boolean,
{fields}
)

val LightPalette = Palette(
    isDark = false,
{palette(1)}
)

val DarkPalette = Palette(
    isDark = true,
{palette(2)}
)

/** The gaps between things. */
object Space {{
{spaces}
}}

/** The corners: the larger the thing, the larger. */
object Radius {{
{radii}
}}

/** The sizes of controls, rows and panes. */
object Dimens {{
{dimens}
}}

object Opacity {{
{opacities}
}}

/** The text styles: the system's font for people's words, JetBrains Mono for machines'. */
object Type {{
{styles}

    private fun style(size: Int, line: Int, weight: Int, mono: Boolean = false) = TextStyle(
        fontFamily = if (mono) Mono else null,
        fontSize = size.sp,
        lineHeight = line.sp,
        fontWeight = FontWeight(weight),
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}}
"""


def swift_tokens(tokens):
    colors = "\n".join(
        f"    static let {name} = adaptive(light: 0x{light:08X}, dark: 0x{dark:08X})" if light != dark
        else f"    static let {name} = fixed(0x{light:08X})"
        for name, light, dark in tokens.colors)
    spaces = "\n".join(f"    static let x{name}: CGFloat = {value}" for name, value in tokens.spaces)
    radii = "\n".join(f"    static let {name}: CGFloat = {value}" for name, value in tokens.radii)
    dimens = "\n".join(f"    static let {name}: CGFloat = {value}" for name, value in tokens.dimens)
    opacities = "\n".join(f"    static let {name} = {value}" for name, value in tokens.opacities)
    weights = {400: ".regular", 500: ".medium", 600: ".semibold", 700: ".bold"}
    styles = "\n".join(
        f"    static let {name} = TypeStyle(\n        size: {size}, line: {line}, weight: {weights[weight]}{', mono: true' if mono else ''})"
        for name, size, line, weight, mono in tokens.styles)
    return f"""import SwiftUI

// {NOTICE}

/// The colours, each following the appearance around it.
enum Palette {{
{colors}
}}

/// The gaps between things.
enum Space {{
{spaces}
}}

/// The corners: the larger the thing, the larger.
enum Radius {{
{radii}
}}

/// The sizes of controls, rows and panes.
enum Dimens {{
{dimens}
}}

enum Opacity {{
{opacities}
}}

/// The text styles: the system's font for people's words, JetBrains Mono for
/// machines'.
extension TypeStyle {{
{styles}
}}
"""


def accent_color(tokens):
    """The asset the system's own controls take their tint from."""
    light, dark = next((light, dark) for name, light, dark in tokens.colors if name == "accent")

    def entry(value, appearance=None):
        parts = {"alpha": "1.000", "blue": f"0x{value & 0xFF:02X}", "green": f"0x{value >> 8 & 0xFF:02X}",
                 "red": f"0x{value >> 16 & 0xFF:02X}"}
        color = {"color": {"color-space": "srgb", "components": parts}, "idiom": "universal"}
        if appearance:
            color["appearances"] = [{"appearance": "luminosity", "value": appearance}]
        return color

    contents = {"colors": [entry(light), entry(dark, "dark")], "info": {"author": "xcode", "version": 1}}
    return json.dumps(contents, indent=2, sort_keys=True).replace('":', '" :') + "\n"


# Icons

def arc(x1, y1, rx, ry, turn, large, sweep, x2, y2):
    """An SVG arc as Bézier curves (the spec's appendix B.2.4)."""
    if (x1, y1) == (x2, y2):
        return []
    if rx == 0 or ry == 0:
        return [("L", x2, y2)]
    phi = math.radians(turn)
    cos, sin = math.cos(phi), math.sin(phi)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    px, py = cos * dx + sin * dy, -sin * dx + cos * dy
    rx, ry = abs(rx), abs(ry)
    scale = math.sqrt(max(1, (px / rx) ** 2 + (py / ry) ** 2))
    rx, ry = rx * scale, ry * scale
    under = (rx * py) ** 2 + (ry * px) ** 2
    root = math.sqrt(max(0, ((rx * ry) ** 2 - under) / under)) * (-1 if large == sweep else 1)
    qx, qy = root * rx * py / ry, -root * ry * px / rx
    cx, cy = cos * qx - sin * qy + (x1 + x2) / 2, sin * qx + cos * qy + (y1 + y2) / 2
    start = math.atan2((py - qy) / ry, (px - qx) / rx)
    span = math.atan2((-py - qy) / ry, (-px - qx) / rx) - start
    if sweep and span < 0:
        span += 2 * math.pi
    elif not sweep and span > 0:
        span -= 2 * math.pi
    pieces = max(1, math.ceil(abs(span) / (math.pi / 2) - 1e-9))
    step = span / pieces
    pull = 4 / 3 * math.tan(step / 4)

    def at(x, y):
        return cos * rx * x - sin * ry * y + cx, sin * rx * x + cos * ry * y + cy

    curves = []
    for piece in range(pieces):
        a, b = start + piece * step, start + (piece + 1) * step
        first = at(math.cos(a) - pull * math.sin(a), math.sin(a) + pull * math.cos(a))
        second = at(math.cos(b) + pull * math.sin(b), math.sin(b) - pull * math.cos(b))
        end = (x2, y2) if piece == pieces - 1 else at(math.cos(b), math.sin(b))
        curves.append(("C", *first, *second, *end))
    return curves


ARGUMENTS = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}


def path(data):
    """Path data as absolute M, L, C and Z alone, which is all the apps have to read."""
    # An arc's two flags may be written without a space after them.
    tokens = []
    for command, rest in re.findall(r"([MLHVCSQTAZmlhvcsqtaz])([^MLHVCSQTAZmlhvcsqtaz]*)", data):
        tokens.append(command)
        while rest := rest.lstrip(" ,\n\t"):
            count = sum(1 for _ in iter_arguments(tokens))
            flag = command in "Aa" and count % 7 in (3, 4)
            found = re.match(r"[01]" if flag else r"[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?", rest)
            tokens.append(float(found.group()))
            rest = rest[found.end():]
    out, x, y, start, last = [], 0.0, 0.0, (0.0, 0.0), None
    index = 0
    while index < len(tokens):
        command = tokens[index]
        index += 1
        first = True
        while first or (index < len(tokens) and not isinstance(tokens[index], str)):
            kind, relative = command.upper(), command.islower()
            if not first and kind == "M":
                kind = "L"
            a = tokens[index:index + ARGUMENTS[kind]]
            index += ARGUMENTS[kind]
            first = False
            if relative and kind in "MLCSQT":
                a = [v + (x, y)[i % 2] for i, v in enumerate(a)]
            if kind == "Z":
                out.append(("Z",))
                x, y = start
            elif kind in "ML":
                out.append((kind, *a))
                x, y = a
                if kind == "M":
                    start = (x, y)
            elif kind == "H":
                x = a[0] + (x if relative else 0)
                out.append(("L", x, y))
            elif kind == "V":
                y = a[0] + (y if relative else 0)
                out.append(("L", x, y))
            elif kind in "CS":
                if kind == "S":
                    mirror = (2 * x - last[1][0], 2 * y - last[1][1]) if last and last[0] == "C" else (x, y)
                    a = [*mirror, *a]
                out.append(("C", *a))
                x, y = a[4:]
                last = ("C", a[2:4])
                continue
            elif kind in "QT":
                if kind == "T":
                    mirror = (2 * x - last[1][0], 2 * y - last[1][1]) if last and last[0] == "Q" else (x, y)
                    a = [*mirror, *a]
                qx, qy, ex, ey = a
                out.append(("C", x + 2 / 3 * (qx - x), y + 2 / 3 * (qy - y), ex + 2 / 3 * (qx - ex),
                            ey + 2 / 3 * (qy - ey), ex, ey))
                x, y = ex, ey
                last = ("Q", (qx, qy))
                continue
            elif kind == "A":
                ex, ey = (a[5] + x, a[6] + y) if relative else a[5:]
                out += arc(x, y, a[0], a[1], a[2], bool(a[3]), bool(a[4]), ex, ey)
                x, y = ex, ey
            last = None
            if kind == "Z":
                break
    return out


def iter_arguments(tokens):
    """The numbers since the last command."""
    for token in reversed(tokens):
        if isinstance(token, str):
            return
        yield token


def ellipse(cx, cy, rx, ry):
    return [("M", cx - rx, cy), *arc(cx - rx, cy, rx, ry, 0, False, True, cx + rx, cy),
            *arc(cx + rx, cy, rx, ry, 0, False, True, cx - rx, cy), ("Z",)]


def rect(x, y, width, height, rx, ry):
    if not rx:
        return [("M", x, y), ("L", x + width, y), ("L", x + width, y + height), ("L", x, y + height), ("Z",)]
    right, bottom = x + width, y + height
    corner = lambda x1, y1, x2, y2: arc(x1, y1, rx, ry, 0, False, True, x2, y2)
    return [("M", x + rx, y), ("L", right - rx, y), *corner(right - rx, y, right, y + ry), ("L", right, bottom - ry),
            *corner(right, bottom - ry, right - rx, bottom), ("L", x + rx, bottom),
            *corner(x + rx, bottom, x, bottom - ry), ("L", x, y + ry), *corner(x, y + ry, x + rx, y), ("Z",)]


def shapes(file):
    """What an icon draws, in one path."""
    root = ElementTree.parse(file).getroot()
    out = []
    for element in root.iter():
        tag = element.tag.split("}")[-1]
        value = lambda name, other="0": float(element.get(name, other))
        if tag == "path":
            out += path(element.get("d"))
        elif tag == "line":
            out += [("M", value("x1"), value("y1")), ("L", value("x2"), value("y2"))]
        elif tag == "circle":
            out += ellipse(value("cx"), value("cy"), value("r"), value("r"))
        elif tag == "ellipse":
            out += ellipse(value("cx"), value("cy"), value("rx"), value("ry"))
        elif tag == "rect":
            rx = element.get("rx") or element.get("ry") or "0"
            out += rect(value("x"), value("y"), value("width"), value("height"), float(rx),
                        float(element.get("ry") or rx))
        elif tag in ("polyline", "polygon"):
            points = [float(v) for v in re.split(r"[ ,]+", element.get("points").strip())]
            out += [("M" if i == 0 else "L", points[i], points[i + 1]) for i in range(0, len(points), 2)]
            if tag == "polygon":
                out.append(("Z",))
        elif tag not in ("svg", "title", "g"):
            sys.exit(f"{file}: <{tag}> is not read here")
    box = [float(v) for v in root.get("viewBox").split()]
    scale = 24 / max(box[2], box[3])
    dx, dy = (24 - box[2] * scale) / 2 - box[0] * scale, (24 - box[3] * scale) / 2 - box[1] * scale
    return [(kind, *(v * scale + (dx, dy)[i % 2] for i, v in enumerate(a))) for kind, *a in out]


def words(commands):
    text = lambda v: f"{v:.3f}".rstrip("0").rstrip(".") if round(v, 3) else "0"
    return " ".join(" ".join([kind, *(text(v) for v in a)]) for kind, *a in commands)


def icons():
    folder = os.path.join(HERE, "icons")
    for name in sorted(os.listdir(folder)):
        if name.endswith(".svg"):
            with open(os.path.join(folder, name), encoding="utf-8") as file:
                solid = 'fill="none"' not in file.read()
            yield name[:-4], words(shapes(os.path.join(folder, name))), solid


def kotlin_icons(icons):
    entries = "\n".join(
        f'    {name.replace("-", "_").upper()}("{data}"{", solid = true" if solid else ""}),' for name, data, solid in icons)
    return f"""package com.shellrs.android.design

// {ICON_NOTICE}

/**
 * The icons, from Lucide (ISC), as path data on a 24 by 24 grid: lines, but for the [solid] ones.
 * What each is for is in shell-rs's design/mobile/components.md.
 */
enum class Lucide(val data: String, val solid: Boolean = false) {{
{entries}
}}
"""


def swift_icons(icons):
    entries = "\n".join(
        f'    static let {camel(name)} = Lucide(\n        "{data}"{", solid: true" if solid else ""})' for name, data, solid in icons)
    names = "\n".join(f'        ("{name}", {camel(name)}),' for name, _, _ in icons)
    return f"""// {ICON_NOTICE}

/// The icons, from Lucide (ISC), as path data on a 24 by 24 grid: lines, but
/// for the solid ones. What each is for is in shell-rs's
/// design/mobile/components.md.
extension Lucide {{
{entries}

    static let all: [(name: String, icon: Lucide)] = [
{names}
    ]
}}
"""


def main():
    tokens = Tokens(os.path.join(HERE, "tokens.json"))
    drawn = list(icons())
    kotlin = os.path.join(ANDROID, "app/src/main/java/com/shellrs/android/design")
    swift = os.path.join(IOS, "ShellRS/Design")
    files = {
        os.path.join(kotlin, "Tokens.kt"): kotlin_tokens(tokens),
        os.path.join(kotlin, "Lucide.kt"): kotlin_icons(drawn),
        os.path.join(swift, "Tokens.swift"): swift_tokens(tokens),
        os.path.join(swift, "Lucide.swift"): swift_icons(drawn),
        os.path.join(IOS, "ShellRS/Assets.xcassets/AccentColor.colorset/Contents.json"): accent_color(tokens),
    }
    stale = []
    for file, text in files.items():
        current = open(file, encoding="utf-8").read() if os.path.exists(file) else None
        if current == text:
            continue
        stale.append(file)
        if "--check" not in sys.argv:
            os.makedirs(os.path.dirname(file), exist_ok=True)
            with open(file, "w", encoding="utf-8") as out:
                out.write(text)
    for file in stale:
        print(("out of date: " if "--check" in sys.argv else "wrote ") + file)
    if "--check" in sys.argv and stale:
        sys.exit(1)


if __name__ == "__main__":
    main()
