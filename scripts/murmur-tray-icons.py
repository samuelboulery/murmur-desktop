"""Draws murmur's tray icons (five sound bars) into src-tauri/resources.

Standard library only. Run from the repository root:
    python3 scripts/murmur-tray-icons.py
"""
import struct
import zlib
from pathlib import Path

SIZE, SCALE = 64, 4  # final pixels, supersampling factor
BARS = [(8, 18), (19, 36), (30, 52), (41, 30), (52, 16)]  # centre x, height
BAR_WIDTH = 7
WHITE, DARK = (255, 255, 255), (27, 27, 27)
BLUE, RED, AMBER = (106, 163, 255), (255, 77, 77), (255, 176, 32)


def inside_bar(x, y, cx, height, flat):
    """Is the point in the rounded bar centred on (cx, 32)?"""
    half_w = BAR_WIDTH / 2
    half_h = max((BAR_WIDTH if flat else height) / 2, half_w)
    dx, dy = abs(x - cx), abs(y - SIZE / 2)
    if dx > half_w or dy > half_h:
        return False
    straight = half_h - half_w
    return dy <= straight or dx * dx + (dy - straight) ** 2 <= half_w * half_w


def render(colour, centre=None, flat=False, badge=False):
    rows = []
    for py in range(SIZE):
        row = bytearray([0])  # PNG filter type: none
        for px in range(SIZE):
            hits = {}
            for sy in range(SCALE):
                for sx in range(SCALE):
                    x, y = px + (sx + 0.5) / SCALE, py + (sy + 0.5) / SCALE
                    if badge and (x - 54) ** 2 + (y - 10) ** 2 <= 64:
                        hits[AMBER] = hits.get(AMBER, 0) + 1
                        continue
                    for index, (cx, height) in enumerate(BARS):
                        if inside_bar(x, y, cx, height, flat):
                            c = centre if centre and index == 2 else colour
                            hits[c] = hits.get(c, 0) + 1
                            break
            total = sum(hits.values())
            if not total:
                row += bytes(4)
                continue
            rgb = [round(sum(c[i] * n for c, n in hits.items()) / total) for i in range(3)]
            row += bytes(rgb + [round(255 * total / SCALE**2)])
        rows.append(bytes(row))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
        + chunk(b"IEND", b"")
    )


ICONS = {
    "tray_idle": dict(colour=WHITE),
    "tray_idle_dark": dict(colour=DARK),
    "tray_idle_warning": dict(colour=WHITE, badge=True),
    "tray_idle_warning_dark": dict(colour=DARK, badge=True),
    "tray_recording": dict(colour=WHITE, centre=RED),
    "tray_recording_dark": dict(colour=DARK, centre=RED),
    "tray_transcribing": dict(colour=WHITE, centre=BLUE, flat=True),
    "tray_transcribing_dark": dict(colour=DARK, centre=BLUE, flat=True),
    "murmur": dict(colour=WHITE, centre=BLUE),
    "murmur_warning": dict(colour=WHITE, centre=BLUE, badge=True),
    "recording": dict(colour=WHITE, centre=RED),
    "transcribing": dict(colour=WHITE, centre=BLUE, flat=True),
}

if __name__ == "__main__":
    out = Path(__file__).resolve().parent.parent / "src-tauri" / "resources"
    for name, options in ICONS.items():
        (out / f"{name}.png").write_bytes(render(**options))
        print("wrote", name)
