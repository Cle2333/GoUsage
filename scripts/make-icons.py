#!/usr/bin/env python3
"""生成应用图标与托盘图标。

纯标准库实现，输出 RGBA PNG：
  assets/app-icon.png        1024x1024，深色圆底 + 绿色弧线与圆点，
                             作为 `npx tauri icon` 的输入
  assets/tray.png            128x128，纯黑 + alpha，供 macOS 菜单栏 template 图标
  src-tauri/icons/tray.png   同上，应用通过 include_bytes! 内嵌的就是这份

托盘图标直接写进 src-tauri/icons/，不需要再手工复制。

用法：python3 scripts/make-icons.py
"""

import math
import struct
import zlib
from pathlib import Path

APP_BG = (27, 27, 29, 255)
ACCENT = (123, 227, 164, 255)


def blend(dst, src):
    """src over dst，两者都是 (r, g, b, a) 且 a 取 0..255。"""
    sa = src[3] / 255.0
    da = dst[3] / 255.0
    out_a = sa + da * (1 - sa)
    if out_a <= 0:
        return (0, 0, 0, 0)
    out = []
    for i in range(3):
        value = (src[i] * sa + dst[i] * da * (1 - sa)) / out_a
        out.append(max(0, min(255, int(round(value)))))
    return (out[0], out[1], out[2], int(round(out_a * 255)))


def _draw_round_caps(canvas, cx, cy, radius, stroke, start, sweep, color):
    """圆弧两端的圆头端点（WPF 的 LineCap.Round 效果）。"""
    for angle in (start, start + sweep):
        radians = math.radians(angle)
        cap_x = cx + radius * math.cos(radians)
        cap_y = cy + radius * math.sin(radians)
        canvas.coverage_fill(
            lambda x, y, ex=cap_x, ey=cap_y: (x - ex) ** 2 + (y - ey) ** 2 <= stroke * stroke,
            color,
        )


class Canvas:
    def __init__(self, size):
        self.size = size
        self.pixels = [[(0, 0, 0, 0) for _ in range(size)] for _ in range(size)]

    def put(self, x, y, color):
        if 0 <= x < self.size and 0 <= y < self.size:
            self.pixels[y][x] = blend(self.pixels[y][x], color)

    def coverage_fill(self, inside, color, supersample=4):
        """对每个像素做 supersample 次采样，得到抗锯齿覆盖率。"""
        step = 1.0 / supersample
        total = supersample * supersample
        for y in range(self.size):
            for x in range(self.size):
                hits = 0
                for sy in range(supersample):
                    for sx in range(supersample):
                        px = x + (sx + 0.5) * step
                        py = y + (sy + 0.5) * step
                        if inside(px, py):
                            hits += 1
                if hits:
                    alpha = int(round(color[3] * hits / total))
                    self.put(x, y, (color[0], color[1], color[2], alpha))

    def to_png(self, path):
        raw = bytearray()
        for row in self.pixels:
            raw.append(0)  # filter type 0
            for r, g, b, a in row:
                raw.extend((r, g, b, a))

        def chunk(tag, data):
            return (
                struct.pack(">I", len(data))
                + tag
                + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
            )

        header = struct.pack(">IIBBBBB", self.size, self.size, 8, 6, 0, 0, 0)
        png = b"\x89PNG\r\n\x1a\n"
        png += chunk(b"IHDR", header)
        png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        png += chunk(b"IEND", b"")
        Path(path).write_bytes(png)


def draw_app_icon(size=1024):
    canvas = Canvas(size)
    cx = cy = size / 2.0
    # 原托盘图标：直径 30px 的圆画在 32px 画布上（占 94%），外圈留 1px 边
    radius = size * 30 / 32 / 2
    canvas.coverage_fill(
        lambda x, y: (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius,
        APP_BG,
    )

    # 绿色圆弧：原代码 DrawArc(pen 3.2f, 7,7,18,18, -65, 245)，画布 32
    scale = size / 32.0
    arc_box = (7 * scale, 7 * scale, 18 * scale, 18 * scale)
    arc_radius = arc_box[2] / 2
    arc_cx = arc_box[0] + arc_radius
    arc_cy = arc_box[1] + arc_radius
    stroke = 3.2 * scale / 2
    start, sweep = -65.0, 245.0

    def in_arc(x, y):
        dx, dy = x - arc_cx, y - arc_cy
        dist = math.hypot(dx, dy)
        if abs(dist - arc_radius) > stroke:
            return False
        angle = math.degrees(math.atan2(dy, dx))
        delta = (angle - start) % 360
        return delta <= sweep

    canvas.coverage_fill(in_arc, ACCENT)
    _draw_round_caps(canvas, arc_cx, arc_cy, arc_radius, stroke, start, sweep, ACCENT)

    # 圆点：FillEllipse(20, 19, 5, 5)
    dot_r = 5 * scale / 2
    dot_cx = (20 + 2.5) * scale
    dot_cy = (19 + 2.5) * scale
    canvas.coverage_fill(
        lambda x, y: (x - dot_cx) ** 2 + (y - dot_cy) ** 2 <= dot_r * dot_r,
        ACCENT,
    )
    return canvas


def draw_tray_icon(size=128):
    """macOS 菜单栏图标。

    用纯黑实心 + alpha：系统在 template 模式下会按菜单栏明暗自动反色。
    画布留边，实际图形约占 88%，避免贴边被系统裁切。
    """
    canvas = Canvas(size)
    scale = size / 32.0 * 0.88
    offset = size * 0.06
    arc_box = (7 * scale + offset, 7 * scale + offset, 18 * scale, 18 * scale)
    arc_radius = arc_box[2] / 2
    arc_cx = arc_box[0] + arc_radius
    arc_cy = arc_box[1] + arc_radius
    stroke = 3.2 * scale / 2
    start, sweep = -65.0, 245.0
    color = (0, 0, 0, 255)

    def in_arc(x, y):
        dx, dy = x - arc_cx, y - arc_cy
        dist = math.hypot(dx, dy)
        if abs(dist - arc_radius) > stroke:
            return False
        angle = math.degrees(math.atan2(dy, dx))
        return (angle - start) % 360 <= sweep

    canvas.coverage_fill(in_arc, color)
    _draw_round_caps(canvas, arc_cx, arc_cy, arc_radius, stroke, start, sweep, color)

    dot_r = 5 * scale / 2
    dot_cx = (20 + 2.5) * scale + offset
    dot_cy = (19 + 2.5) * scale + offset
    canvas.coverage_fill(
        lambda x, y: (x - dot_cx) ** 2 + (y - dot_cy) ** 2 <= dot_r * dot_r,
        color,
    )
    return canvas


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    assets = root / "assets"
    icons = root / "src-tauri" / "icons"
    assets.mkdir(exist_ok=True)
    icons.mkdir(parents=True, exist_ok=True)

    app_icon = assets / "app-icon.png"
    tray_assets = assets / "tray.png"
    tray_app = icons / "tray.png"

    draw_app_icon().to_png(app_icon)
    tray = draw_tray_icon()
    tray.to_png(tray_assets)
    # 应用内嵌的是 src-tauri/icons/tray.png，这里一并写出，避免两处不同步
    tray.to_png(tray_app)

    for path in (app_icon, tray_assets, tray_app):
        print(f"已生成 {path}")
