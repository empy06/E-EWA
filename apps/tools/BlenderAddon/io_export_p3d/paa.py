"""Writer for .paa textures, compressed as DXT1 or DXT5. Knows nothing about Blender."""

import struct

import numpy as np

MAX_LEVELS = 8
# The engine does not use smaller levels, and needs one that is larger.
MIN_SIDE = 4
FLAG_ALPHA = 1
FLAG_TRANSPARENT = 2


def _blocks(pixels):
    height, width, channels = pixels.shape
    blocks = pixels.reshape(height // 4, 4, width // 4, 4, channels).swapaxes(1, 2)
    return blocks.reshape(-1, 16, channels)


def _to_565(colours):
    r, g, b = (np.clip(colours, 0, 255) * (31 / 255, 63 / 255, 31 / 255) + 0.5).astype(np.uint16).T
    return r << 11 | g << 5 | b


def _from_565(packed):
    r, g, b = packed >> 11, packed >> 5 & 63, packed & 31
    return np.stack([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2], axis=-1).astype(np.float32)


def _colour_blocks(blocks):
    """Endpoints on the main axis of the 16 colours of each block, then the nearest of 4 colours."""
    blocks = blocks.astype(np.float32)
    mean = blocks.mean(axis=1, keepdims=True)
    centred = blocks - mean
    covariance = np.einsum("nij,nik->njk", centred, centred)
    axis = np.linalg.eigh(covariance)[1][:, :, 2]
    along = np.einsum("nij,nj->ni", centred, axis)
    ends = [mean[:, 0] + axis * along.max(axis=1)[:, None], mean[:, 0] + axis * along.min(axis=1)[:, None]]
    first, second = map(_to_565, ends)
    # The larger one comes first: the other order means something else in DXT1.
    first, second = np.maximum(first, second), np.minimum(first, second)

    a, b = _from_565(first), _from_565(second)
    palette = np.stack([a, b, (2 * a + b) / 3, (a + 2 * b) / 3], axis=1)
    distance = ((blocks[:, :, None] - palette[:, None]) ** 2).sum(axis=3)
    index = distance.argmin(axis=2).astype(np.uint32)
    index[first == second] = 0
    bits = (index << (2 * np.arange(16, dtype=np.uint32))).sum(axis=1, dtype=np.uint32)

    out = np.empty(len(blocks), dtype=[("first", "<u2"), ("second", "<u2"), ("bits", "<u4")])
    out["first"], out["second"], out["bits"] = first, second, bits
    return out


def _alpha_blocks(alpha):
    alpha = alpha.astype(np.int32)
    high, low = alpha.max(axis=1), alpha.min(axis=1)
    steps = np.arange(1, 7)
    between = (high[:, None] * (7 - steps) + low[:, None] * steps) // 7
    palette = np.concatenate([high[:, None], low[:, None], between], axis=1)
    index = np.abs(alpha[:, :, None] - palette[:, None]).argmin(axis=2).astype(np.uint64)
    bits = (index << (3 * np.arange(16, dtype=np.uint64))).sum(axis=1, dtype=np.uint64)
    bits = bits << np.uint64(16) | low.astype(np.uint64) << np.uint64(8) | high.astype(np.uint64)
    return bits.astype("<u8")


def _halve(pixels):
    height, width, _ = pixels.shape
    quads = pixels.reshape(height // 2, 2, width // 2, 2, 4).astype(np.float32)
    # Invisible pixels must not bleed their colour into visible ones.
    weight = quads[..., 3:] + 0.01
    colour = (quads[..., :3] * weight).sum(axis=(1, 3)) / weight.sum(axis=(1, 3))
    alpha = quads[..., 3:].mean(axis=(1, 3))
    return (np.concatenate([colour, alpha], axis=2) + 0.5).astype(np.uint8)


def write(pixels):
    """The file as bytes. `pixels` is a uint8 array (height, width, 4), RGBA from the top row down,
    with sides that are powers of two, from 8 up."""
    alpha = pixels[..., 3]
    opaque = bool((alpha == 255).all())
    out = [struct.pack("<H", 0xFF01 if opaque else 0xFF05)]
    r, g, b, a = pixels.reshape(-1, 4).mean(axis=0).astype(int).tolist()
    out.append(b"GGATCGVA" + struct.pack("<i4B", 4, b, g, r, a))
    if not opaque:
        # Without this the engine draws the texture as if it had no alpha.
        cutout = bool(((alpha == 255) | (alpha == 0)).all())
        out.append(b"GGATGALF" + struct.pack("<ii", 4, FLAG_TRANSPARENT if cutout else FLAG_ALPHA))
    out.append(bytes(2))  # no palette

    for _ in range(MAX_LEVELS):
        height, width, _ = pixels.shape
        blocks = _blocks(pixels)
        data = _colour_blocks(blocks[..., :3])
        if opaque:
            data = data.tobytes()
        else:
            pairs = np.empty(len(blocks), dtype=[("alpha", "<u8"), ("colour", data.dtype)])
            pairs["alpha"], pairs["colour"] = _alpha_blocks(blocks[..., 3]), data
            data = pairs.tobytes()
        out.append(struct.pack("<HH", width, height) + struct.pack("<I", len(data))[:3] + data)
        if min(width, height) <= MIN_SIDE:
            break
        pixels = _halve(pixels)
    out.append(bytes(4))
    return b"".join(out)
