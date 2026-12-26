from operator import itemgetter
from struct import pack

IDENTIFIER = itemgetter(0)
WEIGHT = itemgetter(1)


def header(code):
    return pack("<BH", 1, len(code)) + bytes(code)


def frame(op, encoding, data):
    return pack("<BBI", op, encoding, len(data)) + data


def text(groups, space=b" "):
    return space.join(
        name if weight == 1 else ((name + space) * weight)[: -len(space)] for name, weight in groups
    )


def weighted(groups):
    return b"".join(pack("<II", weight, len(name)) + name for name, weight in groups)


def encode_frame(op, groups, space=b" "):
    if len(groups) > 64 and tuple(map(WEIGHT, groups)).count(1) == len(groups):
        return frame(op, 0, space.join(map(IDENTIFIER, groups)))
    span = 8 * len(groups) + len(space)
    for name, count in groups:
        span -= len(space) + (count - 1) * (len(name) + len(space))
        if span < 0:
            return frame(op, 1, weighted(groups))
    return frame(op, 0, text(groups, space))
