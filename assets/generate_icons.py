"""生成 MultiDesk 的程序图标与托盘运行图标（仅使用 Python 标准库）。

设计语义：三层错位叠放的「桌面窗口」+ 双向切换箭头，表达虚拟桌面与热键切换；
托盘运行图标在相同视觉基础上增加一个绿色「运行中」状态点，便于小尺寸辨认。

输出：
  - assets/multidesk.ico       程序图标（Explorer / 任务栏 / 窗口标题栏）
  - assets/multidesk-tray.ico  托盘运行图标（通知区域）
  - assets/multidesk.png       256x256 预览图
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

LOGICAL = 256.0
OUT_DIR = Path(__file__).resolve().parent


def sd_round_rect(px: float, py: float, x: float, y: float, w: float, h: float, r: float) -> float:
    """圆角矩形有符号距离（负值表示在内部）。"""
    cx = x + w * 0.5
    cy = y + h * 0.5
    qx = abs(px - cx) - (w * 0.5 - r)
    qy = abs(py - cy) - (h * 0.5 - r)
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def sd_segment(px: float, py: float, x1: float, y1: float, x2: float, y2: float) -> float:
    dx = x2 - x1
    dy = y2 - y1
    t = ((px - x1) * dx + (py - y1) * dy) / (dx * dx + dy * dy)
    t = 0.0 if t < 0.0 else (1.0 if t > 1.0 else t)
    return math.hypot(px - (x1 + t * dx), py - (y1 + t * dy))


def lerp_color(top: tuple[int, int, int], bottom: tuple[int, int, int], py: float, y0: float, h: float):
    t = max(0.0, min(1.0, (py - y0) / h))
    return (
        top[0] + (bottom[0] - top[0]) * t,
        top[1] + (bottom[1] - top[1]) * t,
        top[2] + (bottom[2] - top[2]) * t,
    )


def shapes_for(size: int, tray: bool):
    """返回按顺序绘制的图形列表，针对小尺寸简化几何以增强可读性。"""
    simple = size <= 24

    def card(x, y, w, h, r, top, bottom, border, bw, name):
        return dict(
            kind="card",
            x=x,
            y=y,
            w=w,
            h=h,
            r=r,
            top=top,
            bottom=bottom,
            border=border,
            bw=bw,
            name=name,
        )

    if simple:
        cards = [
            card(84, 28, 148, 116, 16, (29, 78, 216), (37, 99, 235), (147, 197, 253, 0.55), 2.5, "back"),
            card(20, 76, 176, 136, 18, (59, 130, 246), (6, 182, 212), (255, 255, 255, 0.95), 3.5, "front"),
        ]
        chevrons = [
            (92, 118, 58, 146, 92, 174),
            (124, 118, 158, 146, 124, 174),
        ]
        stroke = 15.0
    else:
        cards = [
            card(78, 24, 158, 118, 18, (30, 64, 175), (29, 78, 216), (147, 197, 253, 0.55), 2.5, "back"),
            card(50, 54, 158, 118, 18, (37, 99, 235), (59, 130, 246), (191, 219, 254, 0.72), 2.5, "mid"),
            card(22, 88, 178, 132, 20, (59, 130, 246), (6, 182, 212), (255, 255, 255, 0.92), 3.5, "front"),
        ]
        chevrons = [
            (100, 132, 76, 154, 100, 176),
            (122, 132, 146, 154, 122, 176),
        ]
        stroke = 13.0

    out = list(cards)
    if size <= 16:
        # 16px 托盘尺寸：双向切换箭头比双尖括号更易辨认
        out.append(dict(kind="arrow", x1=64, x2=152, y=146, head=22, stroke=13.0))
    else:
        for x1, y1, x2, y2, x3, y3 in chevrons:
            out.append(dict(kind="chevron", x1=x1, y1=y1, x2=x2, y2=y2, x3=x3, y3=y3, stroke=stroke))
    if tray:
        r_out = 32.0 if simple else 27.0
        r_in = 23.0 if simple else 19.0
        out.append(dict(kind="disc", cx=194, cy=62, r=r_out, color=(255, 255, 255, 1.0)))
        out.append(dict(kind="disc", cx=194, cy=62, r=r_in, color=(34, 197, 94, 1.0)))
    return out


def render_icon(size: int, tray: bool = False) -> bytes:
    """以 4x 以上超采样绘制并返回 size x size 的 RGBA 字节。"""
    ss = max(4, 512 // size)
    ss = min(ss, 8 if size >= 128 else ss)
    dim = size * ss
    step = LOGICAL / dim
    shapes = shapes_for(size, tray)

    # 预计算每个图形的外接框，减少无谓的距离计算
    boxes = []
    for sh in shapes:
        if sh["kind"] == "card":
            pad = sh["bw"] + 2
            boxes.append((sh["x"] - pad, sh["y"] - pad, sh["x"] + sh["w"] + pad, sh["y"] + sh["h"] + pad))
        elif sh["kind"] == "chevron":
            pad = sh["stroke"] * 0.5 + 2
            boxes.append(
                (
                    min(sh["x1"], sh["x2"], sh["x3"]) - pad,
                    min(sh["y1"], sh["y2"], sh["y3"]) - pad,
                    max(sh["x1"], sh["x2"], sh["x3"]) + pad,
                    max(sh["y1"], sh["y2"], sh["y3"]) + pad,
                )
            )
        elif sh["kind"] == "arrow":
            pad = sh["stroke"] * 0.5 + 2
            boxes.append((sh["x1"] - pad, sh["y"] - sh["head"] - pad, sh["x2"] + pad, sh["y"] + sh["head"] + pad))
        else:
            pad = sh["r"] + 2
            boxes.append((sh["cx"] - pad, sh["cy"] - pad, sh["cx"] + pad, sh["cy"] + pad))

    acc = [0.0] * (dim * dim * 4)
    aa_width = step * 0.75  # 亚像素边缘过渡

    def coverage(d: float) -> float:
        if d <= -aa_width:
            return 1.0
        if d >= aa_width:
            return 0.0
        return 0.5 - d / (2.0 * aa_width)

    for iy in range(dim):
        py = (iy + 0.5) * step
        row = iy * dim
        for ix in range(dim):
            px = (ix + 0.5) * step
            pr = pg = pb = pa = 0.0
            for sh, (x0, y0, x1, y1) in zip(shapes, boxes):
                if px < x0 or px > x1 or py < y0 or py > y1:
                    continue
                kind = sh["kind"]
                if kind == "card":
                    d = sd_round_rect(px, py, sh["x"], sh["y"], sh["w"], sh["h"], sh["r"])
                    a = coverage(d)
                    if a <= 0.0:
                        continue
                    cr, cg, cb = lerp_color(sh["top"], sh["bottom"], py, sh["y"], sh["h"])
                    # 先绘制边框色，再在内部收缩绘制渐变填充
                    br, bg, bb, _ = sh["border"]
                    pr = br * a + pr * (1.0 - a)
                    pg = bg * a + pg * (1.0 - a)
                    pb = bb * a + pb * (1.0 - a)
                    pa = a + pa * (1.0 - a)
                    bw = sh["bw"]
                    d2 = sd_round_rect(
                        px, py, sh["x"] + bw, sh["y"] + bw, sh["w"] - 2 * bw, sh["h"] - 2 * bw, sh["r"] - bw
                    )
                    a2 = coverage(d2)
                    if a2 > 0.0:
                        pr = cr * a2 + pr * (1.0 - a2)
                        pg = cg * a2 + pg * (1.0 - a2)
                        pb = cb * a2 + pb * (1.0 - a2)
                        pa = a2 + pa * (1.0 - a2)
                elif kind == "chevron":
                    d = min(
                        sd_segment(px, py, sh["x1"], sh["y1"], sh["x2"], sh["y2"]),
                        sd_segment(px, py, sh["x2"], sh["y2"], sh["x3"], sh["y3"]),
                    ) - sh["stroke"] * 0.5
                    a = coverage(d) * 1.0
                    if a > 0.0:
                        pr = 255.0 * a + pr * (1.0 - a)
                        pg = 255.0 * a + pg * (1.0 - a)
                        pb = 255.0 * a + pb * (1.0 - a)
                        pa = a + pa * (1.0 - a)
                elif kind == "arrow":
                    x1, x2, y, head = sh["x1"], sh["x2"], sh["y"], sh["head"]
                    d = min(
                        sd_segment(px, py, x1, y, x2, y),
                        sd_segment(px, py, x1 + head, y - head, x1, y),
                        sd_segment(px, py, x1, y, x1 + head, y + head),
                        sd_segment(px, py, x2 - head, y - head, x2, y),
                        sd_segment(px, py, x2, y, x2 - head, y + head),
                    ) - sh["stroke"] * 0.5
                    a = coverage(d)
                    if a > 0.0:
                        pr = 255.0 * a + pr * (1.0 - a)
                        pg = 255.0 * a + pg * (1.0 - a)
                        pb = 255.0 * a + pb * (1.0 - a)
                        pa = a + pa * (1.0 - a)
                else:
                    d = math.hypot(px - sh["cx"], py - sh["cy"]) - sh["r"]
                    a = coverage(d) * sh["color"][3]
                    if a > 0.0:
                        cr, cg, cb, _ = sh["color"]
                        pr = cr * a + pr * (1.0 - a)
                        pg = cg * a + pg * (1.0 - a)
                        pb = cb * a + pb * (1.0 - a)
                        pa = a + pa * (1.0 - a)
            idx = (row + ix) * 4
            acc[idx] = pr
            acc[idx + 1] = pg
            acc[idx + 2] = pb
            acc[idx + 3] = pa

    # 下采样（面积平均）并反预乘得到直通 RGBA
    out = bytearray(size * size * 4)
    n = ss * ss
    for oy in range(size):
        for ox in range(size):
            ar = ag = ab = aa = 0.0
            for sy in range(ss):
                base = ((oy * ss + sy) * dim + ox * ss) * 4
                for sx in range(ss):
                    i = base + sx * 4
                    ar += acc[i]
                    ag += acc[i + 1]
                    ab += acc[i + 2]
                    aa += acc[i + 3]
            o = (oy * size + ox) * 4
            if aa > 1e-6:
                out[o] = round(min(255.0, ar / aa))
                out[o + 1] = round(min(255.0, ag / aa))
                out[o + 2] = round(min(255.0, ab / aa))
                out[o + 3] = round(min(255.0, aa / n * 255.0))
    return bytes(out)


def png_chunk(tag: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def encode_png(rgba: bytes, width: int, height: int) -> bytes:
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)  # filter type 0
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + png_chunk(b"IEND", b"")
    )


def write_ico(path: Path, images: list[tuple[int, bytes]]) -> None:
    """images: [(size, png_bytes)]，写入 PNG 压缩的 ICO。"""
    count = len(images)
    header = struct.pack("<HHH", 0, 1, count)
    entries = bytearray()
    offset = 6 + 16 * count
    for size, png in images:
        entries.extend(
            struct.pack(
                "<BBBBHHII",
                0 if size == 256 else size,
                0 if size == 256 else size,
                0,
                0,
                1,
                32,
                len(png),
                offset,
            )
        )
        offset += len(png)
    path.write_bytes(header + bytes(entries) + b"".join(png for _, png in images))


def main() -> None:
    main_sizes = [16, 24, 32, 48, 64, 128, 256]
    tray_sizes = [16, 24, 32]
    main_images = []
    for size in main_sizes:
        png = encode_png(render_icon(size, tray=False), size, size)
        main_images.append((size, png))
        print(f"main {size}x{size}: {len(png)} bytes")
    tray_images = []
    for size in tray_sizes:
        png = encode_png(render_icon(size, tray=True), size, size)
        tray_images.append((size, png))
        print(f"tray {size}x{size}: {len(png)} bytes")
    write_ico(OUT_DIR / "multidesk.ico", main_images)
    write_ico(OUT_DIR / "multidesk-tray.ico", tray_images)
    (OUT_DIR / "multidesk.png").write_bytes(main_images[-1][1])
    print("已生成 assets/multidesk.ico, assets/multidesk-tray.ico, assets/multidesk.png")


if __name__ == "__main__":
    main()
