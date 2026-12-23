#!/usr/bin/env python3
"""Draws the pets: two pictures for each, smooth and made of squares (from pixels.json), with all of its frames in rows
of ten. Both the Linux and the Windows version show them. Needs pycairo, and ImageMagick to make them small.
Usage: pets/draw.py, then commit the pictures.

Frames: 0-19 walk, 20-43 sit, 44-51 nap, 52-71 dance, then a heart, a note and a z."""
import json
import math
import subprocess
from pathlib import Path

import cairo

W = H = 104  # of a frame, as saved
ACROSS = 10  # frames in a row
BIG = 4  # drawn this much larger first
UNIT = W / 136  # it is laid out in 136 parts
LEFT, TOP, FLOOR = 7, 22, 110  # FLOOR is from TOP


def mix(a, b, k):
    return tuple(x + (y - x) * k for x, y in zip(a, b))


def rgb(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))


WHITE, BLACK = (1, 1, 1), (0, 0, 0)


class Sheet:
    """Shapes are kept and drawn twice: all of their outlines first, so that only one runs round the whole pet"""

    def __init__(self, c, line):
        self.c, self.line, self.all = c, line, []

    def add(self, path, fill, edge=True, thin=None):
        self.all.append((self.c.get_matrix(), path, fill, edge, thin))

    def ball(self, x, y, rx, ry, fill, turn=0, edge=True, thin=None):
        def path(c):
            c.save(); c.translate(x, y); c.rotate(turn); c.scale(rx, ry)
            c.new_sub_path(); c.arc(0, 0, 1, 0, 2 * math.pi); c.restore()
        self.add(path, fill, edge, thin)

    def limb(self, points, wide, fill, edge=True, thin=None):
        """A round-ended line through points: two, or four for a curve"""
        def path(c):
            c.move_to(*points[0])
            c.curve_to(*points[1], *points[2], *points[3]) if len(points) == 4 else c.line_to(*points[1])
            c.set_line_width(wide); c.set_line_cap(cairo.LINE_CAP_ROUND); c.set_line_join(cairo.LINE_JOIN_ROUND)
        self.add(path, ("limb", wide, fill), edge, thin)

    def poly(self, points, fill, edge=True, soft=5, thin=None):
        def path(c):
            n = len(points)
            for i in range(n):
                (ax, ay), (bx, by), (dx, dy) = points[i - 1], points[i], points[(i + 1) % n]
                la, ld = math.hypot(ax - bx, ay - by) or 1, math.hypot(dx - bx, dy - by) or 1
                s = min(soft, la / 2, ld / 2)
                p, q = (bx + (ax - bx) / la * s, by + (ay - by) / la * s), (bx + (dx - bx) / ld * s, by + (dy - by) / ld * s)
                (c.line_to if i else c.move_to)(*p)
                c.curve_to(*mix(p, (bx, by), .6), *mix(q, (bx, by), .6), *q)
            c.close_path()
        self.add(path, fill, edge, thin)

    def finish(self):
        c = self.c
        for stage in ("edge", "fill"):
            for m, path, fill, edge, thin in self.all:
                if stage == "edge" and not edge:
                    continue
                c.save(); c.set_matrix(m); c.new_path(); path(c)
                limb = isinstance(fill, tuple) and fill[0] == "limb"
                wide = fill[1] if limb else 0
                paint = fill[2] if limb else fill
                if stage == "edge":
                    c.set_source_rgb(*self.line); c.set_line_join(cairo.LINE_JOIN_ROUND)
                    c.set_line_width(wide + 7)
                    c.stroke()
                else:
                    if thin:  # sets it off from what is behind it
                        c.set_source_rgba(*self.line, thin); c.set_line_width(wide + 3); c.stroke_preserve()
                    if isinstance(paint, cairo.Pattern):
                        c.set_source(paint)
                    else:
                        c.set_source_rgba(*(paint if len(paint) == 4 else (*paint, 1)))
                    if limb:
                        c.set_line_width(wide); c.stroke()
                    else:
                        c.fill()
                c.restore()


def down(y0, y1, main, light=.28, dark=.2):
    """Light from above"""
    g = cairo.LinearGradient(0, y0, 0, y1)
    g.add_color_stop_rgb(0, *mix(main, WHITE, light)); g.add_color_stop_rgb(.45, *main)
    g.add_color_stop_rgb(1, *mix(main, mix(BLACK, (.25, .1, .35), .6), dark))
    return g


INK = (.13, .09, .13)


def eye(s, x, y, how, r=5.2):
    if how == "shut":
        s.limb([(x - r * .8, y), (x - r * .5, y + r * .7), (x + r * .5, y + r * .7), (x + r * .8, y)], 2.4, INK, edge=False)
    elif how == "glad":
        s.limb([(x - r * .8, y + 2), (x - r * .5, y - r * .7), (x + r * .5, y - r * .7), (x + r * .8, y + 2)], 2.6, INK, edge=False)
    else:
        s.ball(x, y, r * .82, r * 1.12, INK, edge=False)
        s.ball(x + r * .26, y - r * .42, r * .34, r * .38, WHITE, edge=False)
        s.ball(x - r * .3, y + r * .5, r * .17, r * .19, (1, 1, 1, .75), edge=False)


def mouth(s, x, y, w=3.6):
    s.limb([(x - w, y), (x - w * .8, y + 3), (x - .4, y + 3), (x, y)], 1.8, INK, edge=False)
    s.limb([(x, y), (x + .4, y + 3), (x + w * .8, y + 3), (x + w, y)], 1.8, INK, edge=False)


LOOKS = {
    "cat": dict(main="#f6a24a", pale="#fff1dc", line="#4a2410", blush="#ff8d86", inner="#ffb3a6"),
    "dog": dict(main="#c98a52", pale="#fff0dd", line="#3d2212", blush="#f59a86", inner="#7a4926"),
    "bunny": dict(main="#efe8f3", pale="#ffffff", line="#4b3f5c", blush="#ffa9c0", inner="#ffb8cc"),
}


def head(s, kind, p, x, y, eyes, tilt=0, ear=0):
    """Three quarters to the right"""
    c = s.c
    main, pale, blush, inner = (rgb(p[k]) for k in ("main", "pale", "blush", "inner"))
    c.save(); c.translate(x, y); c.rotate(tilt)
    fur = down(-26, 26, main)
    if kind == "cat":
        for sx, lean in ((-15, -.12), (16, .12)):
            s.poly([(sx - 11, -12), (sx + lean * 40 + ear, -39), (sx + 11, -12)], down(-38, -10, main), soft=4)
            s.poly([(sx - 5.5, -14), (sx + lean * 36 + ear, -31), (sx + 5.5, -14)], inner, edge=False, soft=3)
    if kind == "bunny":
        for sx, lean in ((-9, -.16), (10, .1)):
            c.save(); c.translate(sx, -16); c.rotate(lean + ear * .03)
            s.ball(0, -20, 8, 22, down(-42, 0, main)); s.ball(0, -19, 4, 15, inner, edge=False)
            c.restore()
    s.ball(0, 0, 29, 25, fur)
    if kind == "cat":
        for sx in (-7, 1, 9):  # stripes on its forehead
            s.limb([(sx + 1, -23.5 + abs(sx - 1) * .16), (sx + 1, -15 + abs(sx - 1) * .2)], 3, mix(main, (.55, .2, 0), .5), edge=False)
    if kind == "dog":
        s.ball(10, -10, 12, 13, mix(main, pale, .0), edge=False)
        for sx, turn in ((-25, .3), (25, -.3)):
            c.save(); c.translate(sx, -12); c.rotate(turn + ear * .03 * (1 if sx < 0 else -1))
            s.ball(0, 13, 8.5, 18, down(-6, 32, inner), thin=.5); c.restore()
    s.ball(5, 11, 14, 10.5, pale, edge=False)
    if kind == "dog":
        s.ball(5, -14, 5, 14, pale, edge=False)
    for sx in (-15, 23):
        s.ball(sx, 9, 4.8, 3.2, (*blush, .75), edge=False)
    eye(s, -7, 0, eyes); eye(s, 16, 0, eyes)
    if kind == "dog":
        s.ball(5, 7, 5, 3.7, INK, edge=False); s.ball(3.6, 5.8, 1.5, .9, (1, 1, 1, .6), edge=False)
        mouth(s, 5, 11.5, 5)
        if eyes == "glad":
            s.ball(5, 18, 3.4, 4.6, rgb("#ff7f8e"), edge=False)
    else:
        s.poly([(2, 5.4), (8, 5.4), (5, 9)], rgb("#e8607a"), edge=False, soft=1.5)
        mouth(s, 5, 9.5, 4.2)
    if kind == "cat":
        for d in (-1, 1):
            for k in (0, 1):
                s.limb([(5 + d * 17, 9 + k * 4), (5 + d * 27, 7 + k * 6)], 1.2, (*mix(rgb(p["line"]), pale, .35), .8), edge=False)
    c.restore()


def tail(s, kind, p, x, y, wag):
    main, pale = rgb(p["main"]), rgb(p["pale"])
    if kind == "cat":
        s.limb([(x, y), (x - 24, y + 4), (x - 10 + wag * .5, y - 26), (x - 20 + wag, y - 38)], 8.5, main)
        s.limb([(x - 16.4 + wag * .85, y - 30), (x - 20 + wag, y - 38)], 8.5, pale, edge=False)
    elif kind == "dog":
        s.limb([(x + 2, y), (x - 10, y - 2), (x - 16 + wag * .6, y - 10), (x - 14 + wag * 1.3, y - 23)], 9, main)
        s.limb([(x - 14.4 + wag * 1.15, y - 19), (x - 14 + wag * 1.3, y - 23)], 9, pale, edge=False)
    else:
        s.ball(x - 3, y - 2 + wag * .1, 9, 8.5, down(y - 10, y + 8, rgb(p["pale"])))


def beast(s, kind, pose, k):
    """Those on four legs. `k` goes from 0 to 1 over the pose"""
    p = LOOKS[kind]
    main, pale = rgb(p["main"]), rgb(p["pale"])
    dim = mix(main, rgb(p["line"]), .28)
    turn = 2 * math.pi * k
    if pose == "walk" and kind == "bunny":  # in hops
        air = max(0, math.sin(turn)) * 15
        stretch = math.sin(turn)
        y = FLOOR - air
        tail(s, kind, p, 24 - stretch * 2, y - 22, 0)
        for x, far in ((78 + stretch * 7, True), (70 + stretch * 7, False)):
            s.limb([(x - 4, y - 20), (x + stretch * 5, y - 5)], 9, dim if far else main)
        s.ball(50, y - 24 - stretch, 28 + stretch * 3, 18 - stretch * 2, down(y - 42, y - 5, main), turn=-.08 * stretch)
        s.ball(35, y - 18, 14, 14, down(y - 32, y - 4, main), edge=True, thin=.25)
        s.limb([(31 - stretch * 8, y - 4), (42 - stretch * 10, y - 4 + max(0, stretch) * 2)], 9, main, thin=.3)
        head(s, kind, p, 82 + stretch * 2, y - 46 - stretch * 2, "open", -.05 * stretch, -stretch * 7)
    elif pose == "walk":
        bob = abs(math.sin(turn)) * 2.4
        y = FLOOR - 26 - bob
        tail(s, kind, p, 25, y - 4, math.sin(turn) * 6)
        for x, at, far in ((36, .5, True), (74, 0, True), (31, 0, False), (69, .5, False)):
            a = turn + at * 2 * math.pi
            foot, up = math.cos(a) * 9, max(0, math.sin(a)) * 6
            fill = dim if far else main
            s.limb([(x, y + 6), (x + foot, FLOOR - 5 - up)], 10, fill, thin=None if far else .3)
            s.limb([(x + foot, FLOOR - 5 - up), (x + foot + 2, FLOOR - 5 - up)], 10, mix(pale, dim, .35) if far else pale, edge=True)
        s.ball(49, y, 30, 17.5, down(y - 18, y + 18, main))
        s.ball(50, y + 10, 20, 6.5, (*pale, .9), edge=False)
        if kind == "cat":
            for x in (32, 42, 52):
                s.limb([(x, y - 14), (x - 2, y - 5)], 4, mix(main, (.55, .2, 0), .5), edge=False)
        if kind == "dog":
            s.ball(34, y - 6, 10, 8, (*rgb(p["inner"]), .55), edge=False)
            s.limb([(66, y - 10), (70, y - 2), (78, y + 4), (88, y + 2)], 5.5, rgb("#e5484d"), edge=False)
        head(s, kind, p, 82, y - 23 + math.sin(turn * 2) * 1.2, "open", math.sin(turn) * .03, math.sin(turn * 2) * 1.5)
    elif pose == "sit":
        breath = math.sin(turn) * 1.1
        y = FLOOR
        tail(s, kind, p, 38, y - 12, math.sin(turn) * 9)
        s.ball(58, y - 23, 22, 23 + breath, down(y - 46, y, main))
        s.ball(62, y - 21, 12.5, 17, pale, edge=False)
        s.ball(42, y - 11, 13, 11, down(y - 22, y, main), thin=.3)
        s.ball(47, y - 4.5, 9, 5, pale, thin=.3)
        for x in (59, 71):
            s.limb([(x - 1, y - 20), (x, y - 5)], 9.5, main, thin=.3)
            s.ball(x + 1, y - 4.5, 6.6, 5, pale, thin=.3)
        if kind == "dog":
            s.limb([(46, y - 40), (54, y - 32), (70, y - 32), (77, y - 40)], 6, rgb("#e5484d"), edge=False)
            s.ball(63, y - 32, 3.8, 3.8, rgb("#ffd35a"), edge=False)
        head(s, kind, p, 62, y - 58 - breath * 1.2, "shut" if .86 < k < .95 else "open", 0, 0)
    elif pose == "nap":
        breath = math.sin(turn) * 1.8
        y = FLOOR
        if kind == "bunny":
            tail(s, kind, p, 20, y - 16, 0)
        s.ball(52, y - 17 - breath / 2, 37, 18 + breath, down(y - 36, y, main))
        if kind == "cat":
            for x in (34, 44, 54):
                s.limb([(x, y - 32 - breath), (x - 2, y - 22)], 4, mix(main, (.55, .2, 0), .5), edge=False)
        if kind == "dog":
            s.ball(32, y - 24, 11, 8, (*rgb(p["inner"]), .55), edge=False)
        c = s.c
        c.save(); c.translate(84, y - 20 + breath * .3); c.scale(.86, .86)
        head(s, kind, p, 0, 0, "shut", .1, 0); c.restore()
        for x in (66, 100):
            s.ball(x, y - 4.5, 8, 5, pale, thin=.35)
        if kind != "bunny":
            s.limb([(20, y - 10), (14, y - 2), (34, y - 2), (50, y - 5)], 8.5, main, thin=.35)
            s.limb([(45, y - 4.6), (50, y - 5)], 8.5, pale, edge=False)
    else:  # it dances on two legs
        swing = math.sin(turn)
        up = abs(math.sin(turn)) * 5
        y = FLOOR - up
        c = s.c
        tail(s, kind, p, 42, y - 16, -swing * 12)
        for d, x in ((-1, 50), (1, 68)):
            lift = max(0, swing * d) * 7
            s.limb([(x, y - 16), (x + d * 3, FLOOR - 5 - lift)], 11, main)
            s.ball(x + d * 4, FLOOR - 4.5 - lift, 8, 5, pale, thin=.3)
        c.save(); c.translate(59, y - 28); c.rotate(swing * .1)
        s.ball(0, 0, 19, 22, down(-22, 22, main)); s.ball(2, 3, 11.5, 16, pale, edge=False)
        if kind == "dog":
            s.limb([(-13, -14), (-6, -8), (8, -8), (15, -14)], 6, rgb("#e5484d"), edge=False)
        c.restore()
        head(s, kind, p, 59 + swing * 4, y - 60, "glad", swing * .13, swing * 3)
        for d in (-1, 1):  # paws in the air by turns
            high = 14 + swing * d * 15
            s.limb([(59 + d * 15, y - 34), (59 + d * 24, y - 34), (59 + d * 31, y - 30 - high * .5), (59 + d * 33, y - 32 - high)], 9.5, main, thin=.35)
            s.ball(59 + d * 33, y - 33 - high, 5.6, 5.6, pale, thin=.3)


def penguin(s, pose, k):
    c, turn = s.c, 2 * math.pi * k
    coat, belly, beak = rgb("#3f5480"), rgb("#ffffff"), rgb("#ffa62e")
    wave = math.sin(turn)
    y, lean, eyes, squash, flap, feet = FLOOR, 0, "open", 0, (.25, .25), (0, 0)
    if pose == "walk":
        lean, feet, flap = wave * .11, (max(0, wave) * 7, max(0, -wave) * 7), (.45 + wave * .2, .45 - wave * .2)
        y -= abs(wave) * 1.5
    elif pose == "sit":
        squash, eyes = wave * .8, "shut" if .86 < k < .95 else "open"
    elif pose == "nap":
        squash, eyes = 13 + wave * 1.4, "shut"
    else:
        lean, eyes, flap, feet = wave * .16, "glad", (1.7 + wave * .6, 1.7 - wave * .6), (max(0, wave) * 9, max(0, -wave) * 9)
        y -= abs(wave) * 5
    for d, up in ((-1, feet[0]), (1, feet[1])):
        s.ball(62 + d * 12, FLOOR - 4 - up, 11, 5, down(FLOOR - 9 - up, FLOOR - up, beak))
    c.save(); c.translate(62, y - 5); c.rotate(lean); c.translate(0, squash * .2)
    tall = 42 - squash
    for d, a in ((-1, flap[0]), (1, flap[1])):
        c.save(); c.translate(d * 25, -tall * 1.02); c.rotate(-d * a)
        s.ball(d * 2, 15, 7.5, 18, down(-4, 32, mix(coat, BLACK, .12))); c.restore()
    s.ball(0, -tall, 30 + squash * .35, tall, down(-tall * 2, 0, coat))
    s.ball(3, -tall * .72, 21 + squash * .3, tall * .68, down(-tall * 1.3, 0, belly, 0, .1), edge=False)
    top = -tall * 1.36
    s.ball(-6, top, 13.5, 14, belly, edge=False); s.ball(13, top, 12.5, 14, belly, edge=False)
    for sx in (-14, 22):
        s.ball(sx, top + 9, 4.6, 3, (*rgb("#ff9db0"), .8), edge=False)
    eye(s, -5, top, eyes); eye(s, 13, top, eyes)
    s.poly([(-3, top + 6), (12, top + 6), (5, top + 14)], down(top + 5, top + 14, beak), edge=False, soft=3, thin=.5)
    s.limb([(-3, -tall * 1.98), (-1, -tall * 2 - 7), (3, -tall * 2 - 8), (5, -tall * 2 - 6)], 3.4, coat)
    c.restore()


def duck(s, pose, k):
    c, turn = s.c, 2 * math.pi * k
    main, beak = rgb("#ffd84d"), rgb("#ff8f33")
    wave = math.sin(turn)
    y, lean, eyes, legs, flap, nod, breath = FLOOR - 9, 0, "open", True, 0, 0, 0
    if pose == "walk":
        lean, nod = wave * .07, math.sin(turn * 2) * 2.4
        y -= abs(wave) * 1.6
    elif pose == "sit":
        y, legs, breath, eyes = FLOOR, False, wave, "shut" if .86 < k < .95 else "open"
    elif pose == "nap":
        y, legs, breath, eyes, nod = FLOOR, False, wave * 1.5, "shut", -13
    else:
        y -= abs(wave) * 6
        lean, eyes, flap, nod = wave * .12, "glad", 1.1 + wave * .5, -wave * 3
    if legs:
        for d, far in ((1, True), (0, False)):
            a = turn + d * math.pi
            foot, up = (math.cos(a) * 8, max(0, math.sin(a)) * 6) if pose == "walk" else ((d * 16 - 8), max(0, math.sin(a)) * 7)
            fill = mix(beak, BLACK, .18) if far else beak
            s.limb([(52 + d * 6, y - 4), (54 + foot + d * 2, FLOOR - 5 - up)], 5, fill)
            s.ball(58 + foot + d * 2, FLOOR - 4 - up, 9, 4, fill)
    c.save(); c.translate(52, y); c.rotate(lean); c.translate(-52, 0)
    s.poly([(26, -30), (10, -46), (14, -20), (30, -8)], down(-46, -8, main), soft=8)
    s.ball(50, -21 - breath / 2, 33, 21 + breath, down(-42, 0, main))
    s.ball(58, -10, 22, 8, (1, 1, 1, .28), edge=False)
    c.save(); c.translate(56, -28); c.rotate(flap)
    s.ball(-14, 5, 17, 10.5, down(-6, 16, mix(main, (.9, .55, 0), .22)), thin=.4); c.restore()
    c.save(); c.translate(80, -52 - nod); c.rotate(.12 if pose == "nap" else 0)
    s.poly([(17, -2), (39, 1), (36, 11), (16, 10)], down(-2, 12, beak), soft=5)
    s.ball(0, 0, 24, 22.5, down(-23, 23, main))
    s.poly([(17, -1), (38, 2), (36, 7), (15, 6)], mix(beak, WHITE, .18), edge=False, soft=4)
    s.limb([(18, 7), (26, 8), (30, 8), (35, 7.5)], 1.6, mix(beak, BLACK, .45), edge=False)
    s.limb([(-4, -21), (-8, -30), (0, -33), (3, -29)], 4, main)
    s.ball(-8, 8, 4.8, 3.2, (*rgb("#ff9a6b"), .7), edge=False); s.ball(14, 10, 3.6, 2.6, (*rgb("#ff9a6b"), .7), edge=False)
    eye(s, -4, -2, eyes); eye(s, 12, -2, eyes)
    c.restore(); c.restore()


def slime(s, pose, k):
    c, turn = s.c, 2 * math.pi * k
    main = rgb("#58d98a")
    wave = math.sin(turn)
    air, tall, eyes, lean = 0, 1, "open", 0
    if pose == "walk":
        air, tall = max(0, wave) * 17, 1 + wave * .2
    elif pose == "sit":
        tall, eyes = 1 + wave * .035, "shut" if .86 < k < .95 else "open"
    elif pose == "nap":
        tall, eyes = .7 + wave * .04, "shut"
    else:
        tall, eyes, lean, air = 1 + math.sin(turn * 2) * .13, "glad", wave * .22, abs(wave) * 8
    h, w = 62 * tall, 42 / math.sqrt(tall)
    c.save(); c.translate(64, FLOOR - air); c.transform(cairo.Matrix(1, 0, -lean, 1, 0, 0))

    def body(k=1.0, foot=0.0):
        def path(c):
            a, b = w * k, h * k
            c.move_to(-a * .8, -foot)
            c.curve_to(-a * 1.25, -foot, -a * 1.02, -b * .98, 0, -b)
            c.curve_to(a * 1.02, -b * .98, a * 1.25, -foot, a * .8, -foot); c.close_path()
        return path
    g = cairo.LinearGradient(0, -h, 0, 0)
    g.add_color_stop_rgb(0, *mix(main, WHITE, .42)); g.add_color_stop_rgb(.5, *main); g.add_color_stop_rgb(1, *mix(main, (0, .25, .3), .38))
    s.add(body(), g)
    glow = cairo.RadialGradient(0, -h * .18, 2, 0, -h * .2, w * .9)
    glow.add_color_stop_rgba(0, .85, 1, .75, .5); glow.add_color_stop_rgba(1, .85, 1, .75, 0)
    s.add(body(.93, 2), glow, edge=False)
    s.ball(-w * .42, -h * .74, 8.5, 5, (1, 1, 1, .85), turn=-.7, edge=False); s.ball(-w * .63, -h * .54, 2.8, 3.4, (1, 1, 1, .7), edge=False)
    for bx, by, r in ((w * .55, -h * .24, 3.2), (w * .4, -h * .7, 2.2), (-w * .5, -h * .2, 2.4)):
        s.ball(bx, by, r, r, (1, 1, 1, .3), edge=False)
    for sx in (-15, 27):
        s.ball(sx, -h * .33, 5, 3.2, (*rgb("#ff9fae"), .8), edge=False)
    eye(s, -6, -h * .45, eyes, 6); eye(s, 18, -h * .45, eyes, 6)
    if eyes == "glad":
        s.ball(6, -h * .3, 4.4, 4.8, rgb("#8c2f4a"), edge=False)
    else:
        mouth(s, 6, -h * .36, 4.2)
    c.restore()


def sign(s, what):
    if what == "heart":
        def path(c):
            c.move_to(64, 84); c.curve_to(30, 62, 40, 34, 64, 50); c.curve_to(88, 34, 98, 62, 64, 84); c.close_path()
        s.add(path, down(40, 84, rgb("#ff5674"))); s.ball(52, 52, 4.5, 3.2, (1, 1, 1, .8), turn=-.6, edge=False)
    elif what == "note":
        blue = rgb("#7cc7ff")
        s.limb([(58, 78), (58, 44)], 5, blue); s.limb([(82, 72), (82, 39)], 5, blue)
        s.limb([(58, 44), (82, 39)], 8, blue)
        s.ball(52, 79, 8.5, 6.5, blue, turn=-.3); s.ball(76, 73, 8.5, 6.5, blue, turn=-.3)
    else:
        pale = rgb("#dfe6ff")
        for a, b in (((50, 44), (78, 44)), ((78, 44), (50, 78)), ((50, 78), (78, 78))):
            s.limb([a, b], 7, pale)


POSES = [("walk", 20), ("sit", 24), ("nap", 8), ("dance", 20)]
LINES = {"penguin": "#161f38", "duck": "#6a3a08", "slime": "#114a35"}


def frames(kind):
    for pose, n in POSES:
        for i in range(n):
            yield lambda s, pose=pose, k=i / n: {"penguin": penguin, "duck": duck, "slime": slime}.get(kind, lambda *a: beast(a[0], kind, *a[1:]))(s, pose, k)
    for what in ("heart", "note", "z"):
        yield lambda s, what=what: sign(s, what)


def place(i):
    return i % ACROSS * W, i // ACROSS * H


def draw(kind):
    all = list(frames(kind))
    size = ACROSS * W, -(-len(all) // ACROSS) * H
    big = cairo.ImageSurface(cairo.FORMAT_ARGB32, size[0] * BIG, size[1] * BIG)
    c = cairo.Context(big)
    line = rgb(LOOKS[kind]["line"] if kind in LOOKS else LINES[kind])
    for i, f in enumerate(all):
        x, y = place(i)
        c.save(); c.rectangle(x * BIG, y * BIG, W * BIG, H * BIG); c.clip()
        c.translate(x * BIG, y * BIG); c.scale(UNIT * BIG, UNIT * BIG); c.translate(LEFT, TOP)
        s = Sheet(c, line if i < len(all) - 3 else (.12, .12, .2)); f(s); s.finish(); c.restore()
    out = cairo.ImageSurface(cairo.FORMAT_ARGB32, *size)
    c = cairo.Context(out); c.scale(1 / BIG, 1 / BIG); c.set_source_surface(big); c.get_source().set_filter(cairo.FILTER_BEST); c.paint()
    return out


def squares(look, signs):
    """The same frames made of squares, four of this picture's pixels each"""
    D = 4
    all = []
    for pose, n in POSES:
        for i in range(n):
            k = i * 4 // n
            if pose == "walk":
                all.append((look["walk"][k], look["lift"][k]))
            elif pose == "sit":
                all.append((look["blink" if i in (21, 22) else "sit"], 0))
            elif pose == "nap":
                all.append((look["sleep"], 0))
            else:
                all.append((look["blink" if k % 2 else "sit"], 3 * (k % 2)))
    all = [(rows, look["colors"], 5, 13 - up) for rows, up in all]
    all += [(signs[n]["rows"], {"a": signs[n]["color"]}, 10, 10) for n in ("heart", "note", "sleep")]
    out = cairo.ImageSurface(cairo.FORMAT_ARGB32, ACROSS * W, -(-len(all) // ACROSS) * H)
    c = cairo.Context(out); c.set_antialias(cairo.ANTIALIAS_NONE)
    for i, (rows, colors, left, top) in enumerate(all):
        x0, y0 = place(i)
        for edge in (True, False):  # dark all round first
            for y, row in enumerate(rows):
                for x, key in enumerate(row):
                    if key == ".":
                        continue
                    c.set_source_rgb(*((.08, .08, .11) if edge else rgb(colors[key])))
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)) if edge else ((0, 0),):
                        c.rectangle(x0 + (left + x + dx) * D, y0 + (top + y + dy) * D, D, D)
                    c.fill()
    return out


def save(picture, name):
    path = str(here / f"{name}.png")
    picture.write_to_png(path)
    subprocess.run(["magick", path, "-strip", "-dither", "None", "-colors", "255", "PNG8:" + path], check=True)


if __name__ == "__main__":
    here = Path(__file__).parent
    pixels = json.loads((here / "pixels.json").read_text())
    for kind in ("cat", "dog", "bunny", "penguin", "duck", "slime"):
        save(draw(kind), kind)
        save(squares(pixels[kind], pixels["signs"]), kind + "-pixels")
