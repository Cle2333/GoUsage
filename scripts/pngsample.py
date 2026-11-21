#!/usr/bin/env python3
"""从 PNG 采样像素（纯标准库，支持 8 位 RGB/RGBA 非隔行 PNG）。

用法：python3 -I pngsample.py <png> <x1,y1> [x2,y2 ...]
"""

import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit("不是 PNG")

    pos = 8
    width = height = depth = color_type = None
    idat = bytearray()

    while pos < len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        tag = data[pos + 4 : pos + 8]
        payload = data[pos + 8 : pos + 8 + length]
        pos += 12 + length

        if tag == b"IHDR":
            width, height, depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", payload)
            if depth != 8 or interlace != 0 or color_type not in (2, 6):
                raise SystemExit(f"不支持的格式 depth={depth} type={color_type} interlace={interlace}")
        elif tag == b"IDAT":
            idat += payload
        elif tag == b"IEND":
            break

    channels = 4 if color_type == 6 else 3
    raw = zlib.decompress(bytes(idat))
    stride = width * channels
    pixels = []
    previous = bytearray(stride)
    offset = 0

    for _ in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset : offset + stride])
        offset += stride

        if filter_type == 0:  # None：原始字节，无需还原
            pass
        elif filter_type == 1:  # Sub
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xFF
        elif filter_type == 2:  # Up
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif filter_type == 3:  # Average
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_type == 4:  # Paeth
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = previous[i]
                c = previous[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                predictor = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + predictor) & 0xFF
        else:
            # 未知 filter 会被静默当成 0 处理，采样结果就错了。
            # 这是个验证像素的工具，宁可报错也不能给错数。
            raise SystemExit(f"不支持的扫描行 filter 类型：{filter_type}")

        pixels.append(line)
        previous = line

    return width, height, channels, pixels


def sample(pixels, channels, x, y):
    row = pixels[y]
    base = x * channels
    if channels == 4:
        return tuple(row[base : base + 4])
    return (*row[base : base + 3], 255)


def usage_and_exit() -> None:
    print("用法：python3 -I pngsample.py <png> <x1,y1> [x2,y2 ...]", file=sys.stderr)
    raise SystemExit(2)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        usage_and_exit()

    path = sys.argv[1]
    width, height, channels, pixels = read_png(path)
    print(f"尺寸 {width}x{height} 通道={channels}")
    for spec in sys.argv[2:]:
        parts = spec.split(",")
        if len(parts) != 2:
            usage_and_exit()
        try:
            x, y = int(parts[0]), int(parts[1])
        except ValueError:
            usage_and_exit()
        if not (0 <= x < width and 0 <= y < height):
            print(f"  ({x},{y}) 越界")
            continue
        print(f"  ({x},{y}) = {sample(pixels, channels, x, y)}")
