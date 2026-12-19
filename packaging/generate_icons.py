"""Generate original retro '98-style multi-resolution ICO & PNG icons for OctoKing.

Zero external dependencies: encodes pure PNGs (with zlib) and bundles
16x16, 32x32, 48x48, and 256x256 PNG-backed frames inside standard Windows .ico files.
"""

from __future__ import annotations

import os
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "icons"

# Classic retro 16/24-colour palette characters
PALETTE: dict[str, tuple[int, int, int, int]] = {
    ".": (0, 0, 0, 0),          # transparent
    "K": (0, 0, 0, 255),        # black outline
    "W": (255, 255, 255, 255),  # white
    "G": (192, 192, 192, 255),  # classic silver grey
    "D": (128, 128, 128, 255),  # dark grey shadow
    "L": (223, 223, 223, 255),  # light grey highlight
    "T": (0, 128, 128, 255),    # retro teal
    "N": (0, 0, 128, 255),      # navy blue
    "B": (16, 132, 208, 255),   # active title blue
    "C": (0, 200, 220, 255),    # cyan accent
    "R": (210, 48, 48, 255),    # red
    "Y": (245, 208, 40, 255),   # gold/yellow
    "O": (235, 135, 30, 255),   # orange
    "E": (56, 176, 84, 255),    # emerald green
    "P": (150, 72, 196, 255),   # octopus purple
    "V": (198, 132, 232, 255),  # light violet highlight
    "M": (106, 40, 142, 255),   # deep purple shadow
    "S": (224, 184, 120, 255),  # wood/tan
}

# 16x16 crisp pixel-art sprites (upscaled cleanly with nearest-neighbour)
SPRITES: dict[str, list[str]] = {
    "octoking": [
        ".....KKKKKK.....",
        "....KYYYYYYK....",
        "....KYKYKYKK....",
        "...KKKKKKKKKK...",
        "...KVVPPPPPPK...",
        "..KVVPPPPPPPPM..",
        "..KVPPWKKPWPPK..",
        "..KPPPWKKPWPPK..",
        "..KPPPPPPPPPMK..",
        "...KMPPPPPPMK...",
        "..KKKMPPPPMKKK..",
        ".KPPK.KPPK.KPPK.",
        ".KPK.KPKKPK.KPK.",
        "KKK.KPK..KPK.KKK",
        "....KK....KK....",
        "................",
    ],
    "notepad": [
        "...KKKKKKKKKK...",
        "..KBBBBBBBBBBK..",
        "..KBWWWWWWWWBK..",
        "..KGGGGGGGGGGK..",
        "..KWWWWWWWWWWK..",
        "..KWKKKKKKKWWK..",
        "..KWWWWWWWWWWK..",
        "..KWKKKKKWWWWK..",
        "..KWWWWWWWWWWK..",
        "..KWKKKKKKKKWK..",
        "..KWWWWWWWWWWK..",
        "..KWKKKKWWWWWK..",
        "..KWWWWWWWWWWK..",
        "..KDDDDDDDDDDK..",
        "...KKKKKKKKKK...",
        "................",
    ],
    "paint": [
        ".....KKKKKK.....",
        "...KKLLLLLLKK...",
        "..KLWRRGGYYWLK..",
        ".KLWRRRGGYYWWLK.",
        ".KLWGGGGGGGGGBK.",
        ".KLWEEGGGGGBBBK.",
        ".KLWEEEGGK..KK..",
        "..KLWGGGWK.KSSK.",
        "...KKLLLLK.KSK..",
        ".....KKKK.KSSK..",
        ".........KSSK...",
        "........KSSK....",
        ".......KRRK.....",
        "......KRRK......",
        "......KKK.......",
        "................",
    ],
    "search": [
        "...KKKKKK.......",
        "..KBBBBBBK......",
        ".KBCCCCCCBK.....",
        ".KBCWWWWCBK.....",
        ".KBCWTTWCBK.....",
        ".KBCWWWWCBK.....",
        ".KBCCCCCCBK.....",
        "..KBBBBBBKK.....",
        "...KKKKKK.KK....",
        ".........KDDK...",
        "..........KDDK..",
        "...........KDDK.",
        "............KDDK",
        ".............KKK",
        "................",
        "................",
    ],
    "calc": [
        "..KKKKKKKKKKKK..",
        ".KLLLLLLLLLLLLK.",
        ".KLKKKKKKKKKKDK.",
        ".KLKEEEEEEEWKDK.",
        ".KLKWWWWWWWWKDK.",
        ".KLKKKKKKKKKKDK.",
        ".KLGGGGGGGGGGDK.",
        ".KLKGGKGGKRRKDK.",
        ".KLGGGGGGGGGGDK.",
        ".KLKGGKGGKNNKDK.",
        ".KLGGGGGGGGGGDK.",
        ".KLKGGKGGKNNKDK.",
        ".KLGGGGGGGGGGDK.",
        ".KDDDDDDDDDDDDK.",
        "..KKKKKKKKKKKK..",
        "................",
    ],
    "explorer": [
        ".KKKKKKKKKKKKKK.",
        ".KBBBBBBBBBBBBK.",
        ".KLLLLLLLLLLLLK.",
        ".KLKKKKSWWWWWWK.",
        ".KLKYYKSWDDDDWK.",
        ".KLKKKKKWWWWWWK.",
        ".KLKKKKSWDDDDWK.",
        ".KLKYYKSWWWWWWK.",
        ".KLKKKKKWDDDDWK.",
        ".KLKKKKSWWWWWWK.",
        ".KLKYYKSWDDDDWK.",
        ".KLKKKKKWWWWWWK.",
        ".KDDDDDDDDDDDDK.",
        ".KKKKKKKKKKKKKK.",
        "................",
        "................",
    ],
    "sound": [
        "................",
        ".......KK...K...",
        "......KGK..KC...",
        "....KKGGK.KCK.K.",
        "..KKGGGGK.KCKCK.",
        ".KLLLLGGK..KCKC.",
        ".KLLWWGGK.K.KCK.",
        ".KLLWWGGK.KCKCK.",
        ".KGGGGGGK..KCKC.",
        "..KKDDGGK.KCK.K.",
        "....KKDDK.KCK...",
        "......KDK..KC...",
        ".......KK...K...",
        "................",
        "................",
        "................",
    ],
    "image-viewer": [
        ".KKKKKKKKKKKKKK.",
        ".KLLLLLLLLLLLLK.",
        ".KLKKKKKKKKKKDK.",
        ".KLKCCCCCCCCKDK.",
        ".KLKCCYYCCCCKDK.",
        ".KLKCYYYYCCCKDK.",
        ".KLKCCYYCEEEKDK.",
        ".KLKCCCEEEECKDK.",
        ".KLKCEEEEEECKDK.",
        ".KLKEEEEEEEEKDK.",
        ".KLKBBBBBBBBKDK.",
        ".KLKKKKKKKKKKDK.",
        ".KDDDDDDDDDDDDK.",
        ".KKKKKKKKKKKKKK.",
        "................",
        "................",
    ],
    "archive": [
        "..KKKKKKKKKKKK..",
        ".KYYYYYYYYYYYYK.",
        ".KYYYYKWWKYYYYK.",
        ".KYYYYKKKKYYYYK.",
        ".KOOOOOKKOOOOOK.",
        ".KYYYYKWWKYYYYK.",
        ".KYYYYKKKKYYYYK.",
        ".KYYYYKWWKYYYYK.",
        ".KYYYYKKKKYYYYK.",
        ".KYYYYKGGKYYYYK.",
        ".KYYYYKGGKYYYYK.",
        ".KYYYYKKKKYYYYK.",
        ".KOOOOOOOOOOOOK.",
        "..KKKKKKKKKKKK..",
        "................",
        "................",
    ],
    "player": [
        "..KKKKKKKKKKKK..",
        ".KLLLLLLLLLLLLK.",
        ".KLKKKKKKKKKKDK.",
        ".KLKEEEEEEEEKDK.",
        ".KLKEYYEEYYEKDK.",
        ".KLKKKKKKKKKKDK.",
        ".KLKGGGGGGGGKDK.",
        ".KLKGKKGGKKGKDK.",
        ".KLKGKKKGKKGKDK.",
        ".KLKGKKKKGKGKDK.",
        ".KLKGKKKGKKGKDK.",
        ".KLKGKKGGKKGKDK.",
        ".KDDDDDDDDDDDDK.",
        "..KKKKKKKKKKKK..",
        "................",
        "................",
    ],
    "programs": [
        "......KKKK......",
        "......KEEK......",
        "......KEEK......",
        "...KKKKEEKKKK...",
        "....KEEEEEEK....",
        ".....KEEEEK.....",
        "......KEEK......",
        ".......KK.......",
        ".KKKKKKKKKKKKKK.",
        ".KSSSSSKKSSSSSK.",
        ".KSSSSSKKSSSSSK.",
        ".KSSSSSSSSSSSSK.",
        ".KOOOOOOOOOOOOK.",
        ".KKKKKKKKKKKKKK.",
        "................",
        "................",
    ],
    "minesweeper": [
        "..........KKKK..",
        ".........KRRRRK.",
        ".........KRRRRRK",
        ".....K...KRRRRK.",
        "..K..K...K..KK..",
        "...KKKKKKK.K....",
        "...KKWKKKKKK....",
        "..KKWWKKKKKKK...",
        ".KKKKKKKKKKKKK..",
        ".KKKKKKDDKKKKK..",
        "..KKKKKKKKKKK...",
        "...KKKDDKKKK....",
        "..K..KKKKK..K...",
        ".....K...K......",
        ".....K..........",
        "................",
    ],
    "solitaire": [
        ".KKKKKKK........",
        ".KBBBBBK.KKKKKK.",
        ".KBWWWBKKWWWWWWK",
        ".KBWBWBKWRRWRRWK",
        ".KBWWWBKRRRRRRRK",
        ".KBWBWBKRRRRRRRK",
        ".KBWWWBKWRRRRRWK",
        ".KBWBWBKWWRRRWWK",
        ".KBWWWBKWWWRWWWK",
        ".KBWBWBKWWWWWWWK",
        ".KBWWWBKWWWWWWWK",
        ".KBBBBBKWWWWWWWK",
        ".KKKKKKKWWWWWWWK",
        ".......KWWWWWWWK",
        "........KKKKKKK.",
        "................",
    ],
    "sudoku": [
        ".KKKKKKKKKKKKKK.",
        ".KWWWKBWWKWWBWK.",
        ".KWBWKKWWKWWBWK.",
        ".KWWWKWKWKWBBWK.",
        ".KKKKKKKKKKKKKK.",
        ".KWWWKBBWKWWKWK.",
        ".KWWWKWWWKWWKWK.",
        ".KWBWKWKWKWWKWK.",
        ".KKKKKKKKKKKKKK.",
        ".KBBWKWWWKWWKWK.",
        ".KWKWKWWWKWWBWK.",
        ".KWWWKWWBKWWKWK.",
        ".KKKKKKKKKKKKKK.",
        "................",
        "................",
        "................",
    ],
    "puzzles": [
        ".....KKKK.......",
        "....KYYYYK......",
        "....KYYYYK......",
        ".KKKKKKKKKKKK...",
        ".KYYYYYYYYYYK...",
        ".KYYWYYYYYYYK...",
        ".KYYYYYYYYYKK...",
        ".KYYYYYYYYK.....",
        ".KYYYYYYYYK.....",
        ".KYYYYYYYYYKK...",
        ".KYYYYYYYYYYK...",
        ".KOOOOOOOOOOK...",
        ".KKKKKKKKKKKK...",
        "................",
        "................",
        "................",
    ],
    "chess": [
        ".....KKKKK......",
        "....KYYYYKK.....",
        "...KPPPPPPMK....",
        "..KPPVPPPPPPM...",
        "..KPPPPPPPPPK...",
        "..KKKPPPPPPK....",
        "....KPPPPPPK....",
        "...KPPPPPPPK....",
        "...KPPPPPPMK....",
        "..KPPPPPPPMK....",
        "..KPPPPPPPMK....",
        "..KKKKKKKKKK....",
        ".KGGGGGGGGGGK...",
        ".KLLLLLLLLLLK...",
        ".KKKKKKKKKKKK...",
        "................",
    ],
    "reader": [
        "................",
        "................",
        "..KKKKK..KKKKK..",
        ".KWWWWWGKWWWWWK.",
        "KPWDDDWGKWWYOWPK",
        "KPWWWWWGKWWYOWPK",
        "KPWDDDWGKWWYOWPK",
        "KPWWWWWGKWWYOWPK",
        "KPWDDDWGKWWYOWPK",
        "KPWGGGWGKWWYOWPK",
        "KPWWWWWGKWWYOWPK",
        "KPPPPPPKKPPYOPPK",
        "KMMMMMMKKMMYOMMK",
        ".KKKKKKKKKKYOKK.",
        "..........KYOK..",
        "..........K..K..",
    ],
}


def encode_png(width: int, height: int, rgba: bytes) -> bytes:
    """Encode raw RGBA bytes into a standard PNG byte stream."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw_rows = bytearray()
    stride = width * 4
    for y in range(height):
        raw_rows.append(0)  # filter type 0
        raw_rows.extend(rgba[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw_rows), 9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", idat)
        + chunk(b"IEND", b"")
    )


def render_sprite(sprite: list[str], target_size: int) -> bytes:
    """Render a 16x16 ASCII sprite into nearest-neighbour RGBA of target_size."""
    src_h = len(sprite)
    src_w = len(sprite[0])
    out = bytearray(target_size * target_size * 4)
    for y in range(target_size):
        sy = (y * src_h) // target_size
        row = sprite[sy]
        for x in range(target_size):
            sx = (x * src_w) // target_size
            r, g, b, a = PALETTE.get(row[sx], (0, 0, 0, 0))
            idx = (y * target_size + x) * 4
            out[idx : idx + 4] = bytes((r, g, b, a))
    return bytes(out)


def build_ico(sprite: list[str], sizes: list[int]) -> bytes:
    """Build a Windows .ico file containing PNG-encoded frames for each size."""
    png_frames = [(sz, encode_png(sz, sz, render_sprite(sprite, sz))) for sz in sizes]
    header = struct.pack("<HHH", 0, 1, len(png_frames))
    offset = 6 + 16 * len(png_frames)
    entries = bytearray()
    payload = bytearray()

    for sz, png in png_frames:
        dim_byte = 0 if sz >= 256 else sz
        entries.extend(
            struct.pack("<BBBBHHII", dim_byte, dim_byte, 0, 0, 1, 32, len(png), offset)
        )
        payload.extend(png)
        offset += len(png)

    return header + bytes(entries) + bytes(payload)


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    sizes = [16, 32, 48, 256]
    for name, sprite in SPRITES.items():
        ico_path = OUT_DIR / f"{name}.ico"
        png_path = OUT_DIR / f"{name}_64.png"
        ico_bytes = build_ico(sprite, sizes)
        png_bytes = encode_png(64, 64, render_sprite(sprite, 64))
        ico_path.write_bytes(ico_bytes)
        png_path.write_bytes(png_bytes)
        print(f"Generated {ico_path.name} and {png_path.name}")
        if name == "octoking":
            (OUT_DIR / "octopus.ico").write_bytes(ico_bytes)
        elif name == "calc":
            (OUT_DIR / "calculator.ico").write_bytes(ico_bytes)


if __name__ == "__main__":
    main()
