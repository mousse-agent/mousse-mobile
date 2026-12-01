"""Read SVG path data and logo files into the phone's drawing ops (used by generate-mobile-tokens.py).

Ops are flat numbers on the 24-unit grid: [0, x, y] move, [1, x, y] line, [2, x1, y1, x2, y2, x, y] cubic, [3] close.
Every path command is read (absolute and relative M L H V C S Q T A Z); quadratics become cubics and arcs become up to
four cubics each, so the phones only draw moves, lines and cubics.
"""

from __future__ import annotations

import math
import re
import xml.etree.ElementTree as ET

NUMBER = re.compile(r"[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?")
COMMANDS = set("MmLlHhVvCcSsQqTtAaZz")


class SvgError(ValueError):
    pass


class _Reader:
    def __init__(self, d: str):
        self.d, self.i = d, 0

    def _skip(self) -> None:
        while self.i < len(self.d) and self.d[self.i] in " \t\r\n,":
            self.i += 1

    def done(self) -> bool:
        self._skip()
        return self.i >= len(self.d)

    def command(self):
        self._skip()
        if self.i < len(self.d) and self.d[self.i] in COMMANDS:
            self.i += 1
            return self.d[self.i - 1]
        return None

    def has_number(self) -> bool:
        self._skip()
        return self.i < len(self.d) and (self.d[self.i].isdigit() or self.d[self.i] in "+-.")

    def number(self) -> float:
        self._skip()
        match = NUMBER.match(self.d, self.i)
        if not match:
            raise SvgError(f"expected a number at {self.i} in {self.d[max(0, self.i - 8):self.i + 12]!r}")
        self.i = match.end()
        return float(match.group(0))

    def flag(self) -> int:
        # Arc flags are one character and may touch the next number ("a.5.5 0 01-.3.3").
        self._skip()
        if self.i < len(self.d) and self.d[self.i] in "01":
            self.i += 1
            return int(self.d[self.i - 1])
        raise SvgError(f"expected an arc flag at {self.i} in {self.d!r}")


def _angle(ux: float, uy: float, vx: float, vy: float) -> float:
    return math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)


def arc_ops(x1, y1, rx, ry, rotation, large, sweep, x2, y2) -> list[list[float]]:
    """An elliptical arc (SVG 1.1 F.6.5) as cubics of at most 90 degrees each."""
    if (x1, y1) == (x2, y2):
        return []
    rx, ry = abs(rx), abs(ry)
    if rx == 0 or ry == 0:
        return [[1, x2, y2]]
    phi = math.radians(rotation)
    cos, sin = math.cos(phi), math.sin(phi)
    hx, hy = (x1 - x2) / 2, (y1 - y2) / 2
    xp, yp = cos * hx + sin * hy, -sin * hx + cos * hy
    scale = xp * xp / (rx * rx) + yp * yp / (ry * ry)
    if scale > 1:
        rx, ry = rx * math.sqrt(scale), ry * math.sqrt(scale)
    num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp
    den = rx * rx * yp * yp + ry * ry * xp * xp
    coef = math.sqrt(max(0.0, num / den)) * (-1 if large == sweep else 1)
    cxp, cyp = coef * rx * yp / ry, -coef * ry * xp / rx
    cx = cos * cxp - sin * cyp + (x1 + x2) / 2
    cy = sin * cxp + cos * cyp + (y1 + y2) / 2
    ux, uy = (xp - cxp) / rx, (yp - cyp) / ry
    vx, vy = (-xp - cxp) / rx, (-yp - cyp) / ry
    start = _angle(1, 0, ux, uy)
    span = _angle(ux, uy, vx, vy)
    if not sweep and span > 0:
        span -= 2 * math.pi
    elif sweep and span < 0:
        span += 2 * math.pi
    count = max(1, math.ceil(abs(span) / (math.pi / 2) - 1e-9))
    step = span / count
    k = 4 / 3 * math.tan(step / 4)

    def point(a):
        return (cx + rx * math.cos(a) * cos - ry * math.sin(a) * sin, cy + rx * math.cos(a) * sin + ry * math.sin(a) * cos)

    def tangent(a):
        return (-rx * math.sin(a) * cos - ry * math.cos(a) * sin, -rx * math.sin(a) * sin + ry * math.cos(a) * cos)

    ops = []
    for n in range(count):
        a, b = start + n * step, start + (n + 1) * step
        (px, py), (qx, qy) = point(a), point(b)
        (dax, day), (dbx, dby) = tangent(a), tangent(b)
        if n == count - 1:
            qx, qy = x2, y2
        ops.append([2, px + k * dax, py + k * day, qx - k * dbx, qy - k * dby, qx, qy])
    return ops


def parse_path(d: str) -> list[list[float]]:
    """Full SVG path syntax to absolute ops."""
    reader = _Reader(d)
    ops: list[list[float]] = []
    x = y = sx = sy = 0.0
    cubic = quad = None  # the last control point, for S and T
    closed = False
    command = reader.command()
    if command not in ("M", "m"):
        raise SvgError(f"a path starts with a move: {d[:24]!r}")
    while command:
        upper, rel = command.upper(), command.islower()
        if upper == "Z":
            ops.append([3])
            x, y, cubic, quad, closed = sx, sy, None, None, True
            command = reader.command()
            if command is None and not reader.done():
                raise SvgError(f"unexpected data after Z in {d!r}")
            continue
        if closed and upper != "M":
            ops.append([0, x, y])
        closed = False
        first = True
        while True:
            ox, oy = (x, y) if rel else (0.0, 0.0)
            next_cubic = next_quad = None
            if upper == "M":
                x, y = reader.number() + ox, reader.number() + oy
                ops.append([0 if first else 1, x, y])
                if first:
                    sx, sy = x, y
            elif upper == "L":
                x, y = reader.number() + ox, reader.number() + oy
                ops.append([1, x, y])
            elif upper == "H":
                x = reader.number() + ox
                ops.append([1, x, y])
            elif upper == "V":
                y = reader.number() + oy
                ops.append([1, x, y])
            elif upper in ("C", "S"):
                if upper == "C":
                    x1, y1 = reader.number() + ox, reader.number() + oy
                else:
                    x1, y1 = (2 * x - cubic[0], 2 * y - cubic[1]) if cubic else (x, y)
                x2, y2 = reader.number() + ox, reader.number() + oy
                x, y = reader.number() + ox, reader.number() + oy
                ops.append([2, x1, y1, x2, y2, x, y])
                next_cubic = (x2, y2)
            elif upper in ("Q", "T"):
                if upper == "Q":
                    qx, qy = reader.number() + ox, reader.number() + oy
                else:
                    qx, qy = (2 * x - quad[0], 2 * y - quad[1]) if quad else (x, y)
                nx, ny = reader.number() + ox, reader.number() + oy
                ops.append([2, x + 2 / 3 * (qx - x), y + 2 / 3 * (qy - y), nx + 2 / 3 * (qx - nx), ny + 2 / 3 * (qy - ny), nx, ny])
                x, y = nx, ny
                next_quad = (qx, qy)
            elif upper == "A":
                rx, ry, rotation = reader.number(), reader.number(), reader.number()
                large, sweep = reader.flag(), reader.flag()
                nx, ny = reader.number() + ox, reader.number() + oy
                ops += arc_ops(x, y, rx, ry, rotation, large, sweep, nx, ny)
                x, y = nx, ny
            else:
                raise SvgError(f"unknown path command {command!r}")
            cubic, quad, first = next_cubic, next_quad, False
            if not reader.has_number():
                break
        command = reader.command()
        if command is None and not reader.done():
            raise SvgError(f"unexpected data in {d!r}")
    return ops


# 2D affine matrices are (a, b, c, d, e, f): x' = a x + c y + e, y' = b x + d y + f.
IDENTITY = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def multiply(m, n):
    """m after n: applying the result is applying n, then m."""
    a, b, c, d, e, f = m
    p, q, r, s, t, u = n
    return (a * p + c * q, b * p + d * q, a * r + c * s, b * r + d * s, a * t + c * u + e, b * t + d * u + f)


def apply(m, x, y):
    return m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]


def parse_transform(text: str | None):
    m = IDENTITY
    for name, args in re.findall(r"(\w+)\s*\(([^)]*)\)", text or ""):
        v = [float(n) for n in NUMBER.findall(args)]
        if name == "matrix":
            step = tuple(v)
        elif name == "translate":
            step = (1, 0, 0, 1, v[0], v[1] if len(v) > 1 else 0)
        elif name == "scale":
            step = (v[0], 0, 0, v[1] if len(v) > 1 else v[0], 0, 0)
        elif name == "rotate":
            a = math.radians(v[0])
            step = (math.cos(a), math.sin(a), -math.sin(a), math.cos(a), 0, 0)
            if len(v) == 3:
                step = multiply((1, 0, 0, 1, v[1], v[2]), multiply(step, (1, 0, 0, 1, -v[1], -v[2])))
        elif name == "skewX":
            step = (1, 0, math.tan(math.radians(v[0])), 1, 0, 0)
        elif name == "skewY":
            step = (1, math.tan(math.radians(v[0])), 0, 1, 0, 0)
        else:
            raise SvgError(f"unknown transform {name}")
        m = multiply(m, step)
    return m


def transform_ops(m, ops):
    out = []
    for op in ops:
        if op[0] == 3:
            out.append([3])
        else:
            pts = [apply(m, op[i], op[i + 1]) for i in range(1, len(op), 2)]
            out.append([op[0]] + [v for p in pts for v in p])
    return out


def sample(ops, steps: int = 24) -> list[tuple[float, float]]:
    """Points along the outline, for bounds and blob shapes."""
    pts, x, y = [], 0.0, 0.0
    for op in ops:
        if op[0] in (0, 1):
            x, y = op[1], op[2]
            pts.append((x, y))
        elif op[0] == 2:
            for n in range(1, steps + 1):
                t = n / steps
                mt = 1 - t
                pts.append((mt ** 3 * x + 3 * mt * mt * t * op[1] + 3 * mt * t * t * op[3] + t ** 3 * op[5],
                            mt ** 3 * y + 3 * mt * mt * t * op[2] + 3 * mt * t * t * op[4] + t ** 3 * op[6]))
            x, y = op[5], op[6]
    return pts


def bounds(ops):
    pts = sample(ops)
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return min(xs), min(ys), max(xs), max(ys)


# The CSS colour names the logos use; add more here when a logo needs one.
NAMED = {"black": "000000", "white": "FFFFFF", "gold": "FFD700", "orange": "FFA500", "red": "FF0000"}


def colour(text: str, opacity: float = 1.0) -> int:
    text = text.strip()
    if text.lower() in NAMED:
        text = "#" + NAMED[text.lower()]
    if not re.fullmatch(r"#[0-9A-Fa-f]{3}|#[0-9A-Fa-f]{6}", text):
        raise SvgError(f"unsupported colour {text!r}")
    hex_ = text[1:]
    if len(hex_) == 3:
        hex_ = "".join(ch * 2 for ch in hex_)
    return (round(max(0.0, min(1.0, opacity)) * 255) << 24) | int(hex_, 16)


def _local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _fraction(text: str | None, default: float, percent_of: float = 1.0) -> float:
    if text is None:
        return default
    text = text.strip()
    if text.endswith("%"):
        return float(text[:-1]) / 100 * percent_of
    return float(text)


def _style(elem) -> dict:
    attrs = dict(elem.attrib)
    for part in (attrs.pop("style", "") or "").split(";"):
        if ":" in part:
            key, value = part.split(":", 1)
            attrs.setdefault(key.strip(), value.strip())
    return attrs


def _stops(elem, defs) -> list[tuple[float, int]]:
    href = elem.get("href") or elem.get("{http://www.w3.org/1999/xlink}href")
    stops = []
    for stop in elem:
        if _local(stop.tag) != "stop":
            continue
        s = _style(stop)
        offset = max(0.0, min(1.0, _fraction(s.get("offset"), 0.0)))
        if stops:
            offset = max(offset, stops[-1][0])
        stops.append((offset, colour(s.get("stop-color", "#000"), float(s.get("stop-opacity", "1")))))
    if not stops and href:
        return _stops(defs[href.lstrip("#")], defs)
    if not stops:
        raise SvgError(f"gradient {elem.get('id')} has no stops")
    return stops


def _phi(z: float) -> float:
    return 0.5 * (1 + math.erf(z / math.sqrt(2)))


def blob_paint(ops, sigma: float, argb: int) -> dict:
    """A shape blurred by a Gaussian of `sigma`, as a soft radial gradient (phones have no cheap blur).

    The shape becomes the circle of the same area at its centre, so the gradient needs no matrix: an elliptic one would
    have to be drawn through a clip and a canvas transform, which crashes Android's emulated GPU.
    """
    pts = sample(ops)
    n = len(pts)
    mx, my = sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n
    sxx = sum((p[0] - mx) ** 2 for p in pts) / n
    syy = sum((p[1] - my) ** 2 for p in pts) / n
    sxy = sum((p[0] - mx) * (p[1] - my) for p in pts) / n
    mid, half = (sxx + syy) / 2, math.sqrt(((sxx - syy) / 2) ** 2 + sxy * sxy)
    # Points evenly around an ellipse's outline have a variance of half its squared semi-axis.
    major, minor = math.sqrt(2 * (mid + half)), math.sqrt(max(2 * (mid - half), 1e-6))
    radius = math.sqrt(major * minor)
    outer = radius + 3 * sigma
    # The blur's edge at five points (a sixth stop would add little); few stops keep gradients cheap on every GPU.
    stops = []
    for d in (0.0, max(0.0, radius - 1.5 * sigma), radius, radius + 1.5 * sigma, outer):
        alpha = _phi((radius - d) / sigma)
        stops.append((d / outer, (round(((argb >> 24) & 255) * alpha) << 24) | (argb & 0xFFFFFF)))
    return {"kind": "radial", "center": (mx, my), "radius": outer, "stops": stops, "matrix": None}


def read_svg(text: str, name: str = "") -> list[dict]:
    """A logo as layers on the 24-unit grid: each {ops, even_odd, paint}, painted in order.

    Paints: {kind: tint} (currentColor), {kind: solid, argb}, {kind: linear, points, stops, matrix} and
    {kind: radial, center, radius, stops, matrix}, where matrix maps the gradient's own space onto the grid.
    """
    root = ET.fromstring(text)
    if _local(root.tag) != "svg":
        raise SvgError(f"{name}: not an svg")
    view = [float(v) for v in NUMBER.findall(root.get("viewBox", "0 0 24 24"))]
    if len(view) != 4 or view[2] <= 0 or view[3] <= 0:
        raise SvgError(f"{name}: bad viewBox")
    fit = 24 / max(view[2], view[3])
    base = multiply((fit, 0, 0, fit, (24 - view[2] * fit) / 2, (24 - view[3] * fit) / 2), (1, 0, 0, 1, -view[0], -view[1]))
    defs = {}
    for elem in root.iter():
        if elem.get("id"):
            defs[elem.get("id")] = elem
    layers: list[dict] = []

    def ref(value: str | None):
        if not value or value == "none":
            return None
        match = re.fullmatch(r"url\(\s*#([^)\s]+)\s*\)", value.strip())
        if not match or match.group(1) not in defs:
            raise SvgError(f"{name}: unknown reference {value}")
        return defs[match.group(1)]

    def blur_of(filter_elem) -> float:
        blurs = [e for e in filter_elem.iter() if _local(e.tag) == "feGaussianBlur"]
        others = {_local(e.tag) for e in filter_elem.iter()} - {"filter", "feFlood", "feBlend", "feGaussianBlur"}
        if len(blurs) != 1 or others:
            raise SvgError(f"{name}: only a single Gaussian blur filter is supported")
        return float(blurs[0].get("stdDeviation"))

    def paint_of(fill: str, opacity: float, local_ops, ctm):
        fill = fill.strip()
        if fill == "currentColor":
            return {"kind": "tint", "alpha": opacity}
        if not fill.startswith("url("):
            return {"kind": "solid", "argb": colour(fill, opacity)}
        grad = ref(fill)
        kind = _local(grad.tag)
        stops = _stops(grad, defs)
        if opacity != 1:
            stops = [(o, (round(((c >> 24) & 255) * opacity) << 24) | (c & 0xFFFFFF)) for o, c in stops]
        user = grad.get("gradientUnits", "objectBoundingBox") == "userSpaceOnUse"
        space = ctm
        if not user:
            x0, y0, x1, y1 = bounds(local_ops)
            space = multiply(ctm, (x1 - x0, 0, 0, y1 - y0, x0, y0))
        space = multiply(space, parse_transform(grad.get("gradientTransform")))
        span = 24 if user else 1
        if kind == "linearGradient":
            points = (_fraction(grad.get("x1"), 0, span), _fraction(grad.get("y1"), 0, span),
                      _fraction(grad.get("x2"), span, span), _fraction(grad.get("y2"), 0, span))
            return {"kind": "linear", "points": points, "stops": stops, "matrix": space}
        if kind == "radialGradient":
            cx, cy = _fraction(grad.get("cx"), span / 2, span), _fraction(grad.get("cy"), span / 2, span)
            fx, fy = _fraction(grad.get("fx"), cx, span), _fraction(grad.get("fy"), cy, span)
            if abs(fx - cx) > 1e-6 or abs(fy - cy) > 1e-6:
                raise SvgError(f"{name}: a radial gradient's focus must be its centre")
            return {"kind": "radial", "center": (cx, cy), "radius": _fraction(grad.get("r"), span / 2, span),
                    "stops": stops, "matrix": space}
        raise SvgError(f"{name}: unsupported paint {fill}")

    def walk(elem, ctm, inherited: dict, effects: dict):
        tag = _local(elem.tag)
        if tag in ("title", "desc", "defs", "mask", "filter", "linearGradient", "radialGradient", "clipPath", "metadata"):
            return
        attrs = _style(elem)
        style = dict(inherited)
        for key in ("fill", "fill-rule", "fill-opacity"):
            if key in attrs:
                style[key] = attrs[key]
        ctm = multiply(ctm, parse_transform(attrs.get("transform")))
        effects = dict(effects)
        if "opacity" in attrs:
            effects["opacity"] = effects.get("opacity", 1.0) * float(attrs["opacity"])
        if attrs.get("mask"):
            if "mask" in effects:
                raise SvgError(f"{name}: nested masks are not supported")
            mask = ref(attrs["mask"])
            shapes = [e for e in mask if _local(e.tag) == "path"]
            if len(shapes) != 1 or (shapes[0].get("fill") or "").lower() not in ("#fff", "#ffffff", "white"):
                raise SvgError(f"{name}: a mask must be one white path")
            effects["mask"] = transform_ops(multiply(ctm, parse_transform(shapes[0].get("transform"))), parse_path(shapes[0].get("d")))
        if attrs.get("filter"):
            if "blur" in effects:
                raise SvgError(f"{name}: nested filters are not supported")
            scale = math.sqrt(abs(ctm[0] * ctm[3] - ctm[1] * ctm[2]))
            effects["blur"] = blur_of(ref(attrs["filter"])) * scale
        if tag in ("svg", "g"):
            for child in elem:
                walk(child, ctm, style, effects)
            return
        if tag != "path":
            raise SvgError(f"{name}: unsupported element <{tag}>")
        fill = style.get("fill", "#000")
        if fill == "none":
            return
        local_ops = parse_path(attrs["d"])
        ops = transform_ops(ctm, local_ops)
        opacity = float(style.get("fill-opacity", "1")) * effects.get("opacity", 1.0)
        paint = paint_of(fill, opacity, local_ops, ctm)
        even_odd = style.get("fill-rule") == "evenodd"
        if "blur" in effects:
            if paint["kind"] != "solid":
                raise SvgError(f"{name}: only solid shapes can be blurred")
            paint = blob_paint(ops, effects["blur"], paint["argb"])
            if "mask" in effects:
                ops, even_odd = effects["mask"], False
            else:
                x0, y0, x1, y1 = bounds(ops)
                pad = 3 * effects["blur"]
                ops = [[0, x0 - pad, y0 - pad], [1, x1 + pad, y0 - pad], [1, x1 + pad, y1 + pad], [1, x0 - pad, y1 + pad], [3]]
        elif "mask" in effects:
            raise SvgError(f"{name}: a mask is supported only over blurred shapes")
        layers.append({"ops": ops, "even_odd": even_odd, "paint": flatten_paint(paint)})

    root_style = {k: v for k, v in _style(root).items() if k in ("fill", "fill-rule", "fill-opacity")}
    for child in root:
        walk(child, base, root_style, {})
    if not layers:
        raise SvgError(f"{name}: nothing to draw")
    return layers


def invert(m):
    a, b, c, d, e, f = m
    det = a * d - b * c
    if abs(det) < 1e-12:
        raise SvgError("a gradient's transform is flat")
    return (d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det)


def linear_t(paint: dict, x: float, y: float) -> float:
    """Where a point falls along a linear gradient (0 at its start, 1 at its end)."""
    x1, y1, x2, y2 = paint["points"]
    gx, gy = apply(invert(paint.get("matrix") or IDENTITY), x, y)
    vx, vy = x2 - x1, y2 - y1
    return ((gx - x1) * vx + (gy - y1) * vy) / (vx * vx + vy * vy)


def flatten_paint(paint: dict) -> dict:
    """The same paint with its matrix folded into plain grid geometry where that is exact.

    A linear gradient under any affine map is still a linear gradient on the grid, and a radial one under a map that
    keeps circles round is still a circle. The phones never give a shader a matrix of its own (that crashes Android's
    emulated GPU), so a radial gradient stretched into an ellipse is refused.
    """
    m = paint.get("matrix")
    if paint["kind"] not in ("linear", "radial") or m is None:
        return paint
    a, b, c, d, e, f = m
    if paint["kind"] == "linear":
        x1, y1, x2, y2 = paint["points"]
        ia, ib, ic, id_, _, _ = invert(m)
        vx, vy = x2 - x1, y2 - y1
        length = vx * vx + vy * vy
        # t grows along g on the grid: the inverse map's linear part, transposed, applied to the gradient's vector.
        gx, gy = (ia * vx + ib * vy) / length, (ic * vx + id_ * vy) / length
        sx, sy = apply(m, x1, y1)
        step = gx * gx + gy * gy
        return {**paint, "points": (sx, sy, sx + gx / step, sy + gy / step), "matrix": None}
    # Round within 1%: rounding in a file's numbers leaves a circle a hair off round (Copilot's are 0.02% off).
    size = abs(a) + abs(b) + abs(c) + abs(d)
    round_ = abs(a - d) + abs(b + c) <= 0.01 * size or abs(a + d) + abs(b - c) <= 0.01 * size
    if not round_:
        raise SvgError("an elliptic radial gradient can't be drawn on the phones")
    cx, cy = apply(m, *paint["center"])
    return {**paint, "center": (cx, cy), "radius": paint["radius"] * math.sqrt(abs(a * d - b * c)), "matrix": None}
