"""manim-gui's timeline for ManimGX: layers, clips and keyframes over an ordinary scene.

A project file imports `Timeline` from here, so `manimgx render project.py` works without the
editor. Run as a program, this file is the editor's preview worker (see `serve`).
"""

import base64
import contextlib
import inspect
import math
import os
import queue
import struct
import sys
import tempfile
import threading
import traceback
import zlib
from fractions import Fraction

import manimgx as m
import numpy as np
from manimgx.animation.timeline import prepare
from manimgx.animation.transform import Compositor
from manimgx.audio.sound import Clip as SoundClip
from manimgx.audio.sound import Sound

GLANCE = 320, 180, 15
"""The width, height and frame rate of what is shown of something in the library."""
ANGLES = {"phi", "theta", "gamma"}
TRACKERS = ANGLES | {"zoom", "focal_distance"}
NEAR = 0.0006
"""Projects keep times to the millisecond, so a frame may be this much before what starts on it."""
POSE = {"position": (0, 0, 0), "anchor": (0, 0, 0), "rotation": 0, "scale": 1, "opacity": 1}
"""The transform every layer has, over the parameters of its class."""


def mix(a, b, t):
    """The value `t` of the way from `a` to `b`: numbers, points and colors blend, the rest holds."""
    if isinstance(a, bool) or a is None or b is None:
        return a
    if isinstance(a, (str, m.ManimColor)):
        try:
            return m.interpolate_color(m.ManimColor(a), m.ManimColor(b), t)
        except (TypeError, ValueError):
            return a
    if isinstance(a, int) and isinstance(b, int):
        return round(a + (b - a) * t)
    try:
        return np.asarray(a, float) * (1 - t) + np.asarray(b, float) * t
    except (TypeError, ValueError):
        return a


def sample(keys, t):
    """The value at `t` of keys `(time, value, ease)`, in order of time; no ease holds the value."""
    for (t0, a, ease), (t1, b, _) in zip(keys, keys[1:]):
        if t < t1:
            return a if t <= t0 or ease is None else mix(a, b, ease((t - t0) / (t1 - t0)))
    return keys[-1][1]


def add_coordinates(self, r_values=None, a_values=None):
    """Label a polar plane; ManimGX also adds its axis a second time, which nothing can animate."""
    _, angles = self.get_coordinate_labels(r_values, a_values)
    return self.add(angles)


def arrange_in_grid(self, *args, **kwargs):
    """Arrange the parts; ManimGX divides by their number, so without any there is nothing to do."""
    return in_grid(self, *args, **kwargs) if self.submobjects else self


in_grid = m.Mobject.arrange_in_grid
m.Mobject.arrange_in_grid = arrange_in_grid
m.PolarPlane.add_coordinates = add_coordinates


def ready(mobject, name):
    """Give a mobject what a name needs of it, if it has none: a state to go back to, or a target."""
    if name in ("restore", "Restore") and not hasattr(mobject, "saved_state"):
        mobject.save_state()
    if name == "MoveToTarget" and mobject.target is None:
        mobject.generate_target()


def turn(degrees):
    """The rotation matrix of z degrees, or of (x, y, z) degrees."""
    x, y, z = np.radians(degrees if np.ndim(degrees) else (0, 0, degrees))
    return (
        m.rotation_matrix(z, m.OUT) @ m.rotation_matrix(y, m.UP) @ m.rotation_matrix(x, m.RIGHT)
    )


class Layer:
    """A mobject with a span of time, and a pose laid over whatever its clips do to it."""

    def __init__(self, make, start, end, hidden, solo, parent):
        self.make, self.start, self.end = make, start, end
        self.hidden, self.solo, self.parent = hidden, solo, parent
        self.edits, self.tracks, self.posed, self.shown = [], {}, [], None
        self.mobject = make({})
        self.center = self.mobject.get_center()
        self.on = False

    def value(self, name, t):
        keys = self.tracks.get(name)
        return sample(keys, t) if keys else POSE[name]

    def rebuild(self, t):
        """Make the mobject again where a keyed parameter of its class has changed."""
        now = {k: sample(v, t) for k, v in self.tracks.items() if k not in POSE}
        if not now or (self.shown and all(np.array_equal(now[k], self.shown[k]) for k in now)):
            return
        fresh = self.make(now)
        for name, args, kwargs in self.edits:
            getattr(fresh, name)(*args, **kwargs)
        self.mobject.become(fresh)
        self.center, self.shown = fresh.get_center(), now

    def matrix(self, t):
        """The layer's pose at `t`, under its parents'."""
        own = np.eye(4)
        pivot = self.center + self.value("anchor", t)
        own[:3, :3] = turn(self.value("rotation", t)) * self.value("scale", t)
        own[:3, 3] = pivot + self.value("position", t) - own[:3, :3] @ pivot
        return self.parent.matrix(t) @ own if self.parent else own

    def fade(self, t):
        own = float(self.value("opacity", t))
        return own * self.parent.fade(t) if self.parent else own

    def pose(self, matrix, fade=1.0):
        still = np.allclose(matrix, np.eye(4)) and fade == 1
        for leaf in () if still else self.mobject.family_members_with_points():
            before = leaf._geometry, leaf.paint
            leaf._geometry = leaf._geometry.transformed(matrix[:3])
            leaf.fade(1 - fade, family=False)
            self.posed.append((leaf, *before, leaf._geometry, leaf.paint, matrix))

    def unpose(self):
        for leaf, geometry, paint, posed, faded, matrix in self.posed:
            moved = leaf._geometry is not posed  # by an updater, in the posed space
            leaf._geometry = (
                leaf._geometry.transformed(np.linalg.inv(matrix)[:3]) if moved else geometry
            )
            if leaf.paint is faded:
                leaf.paint = paint
        self.posed.clear()


class Clip:
    """An animation at a time of the timeline: waiting, playing, then over."""

    def __init__(self, animation, start, end=None):
        self.animation = animation = prepare(animation)
        if end is not None:
            animation.run_time = end - start
        self.start, self.end, self.playing = start, start + float(animation.run_time), False

    def brings(self):
        """The mobjects this clip puts in the scene, which stay out of it until then."""
        for part in getattr(self.animation, "animations", (self.animation,)):
            if part.is_introducer():
                yield from part.mobject.get_family()
            if getattr(part, "replace_mobject_with_target_in_scene", False):
                yield from part.target_mobject.get_family()


class Reel(m.Animation):
    """The whole timeline, as the one animation the scene plays."""

    def __init__(self, scene):
        super().__init__(m.Group(), run_time=scene.duration, rate_func=m.linear)
        self.scene = scene

    def interpolate_mobject(self, alpha):
        self.scene.show(alpha * self.run_time)


class Timeline:
    """Mixed into a scene class: what the project file's records call."""

    duration = 5.0
    preset, crf = "medium", 23.0  # how the editor exports the video
    still = None  # the one time to show, for the editor
    reel = None

    def setup(self):
        super().setup()
        self.layers, self.clips, self.calls, self.views, self.boxes = {}, [], [], {}, {}

    # ── records ───────────────────────────────────────────────────────────────
    def layer(self, kind, start, end, *, hidden=False, solo=False, locked=False, parent=None):
        def made(*args, **kwargs):
            layer = Layer(
                lambda keyed: kind(*args, **kwargs | keyed),
                start, end, hidden, solo, self.layers.get(parent),
            )  # fmt: skip
            self.layers[layer.mobject] = layer
            return layer.mobject

        return made

    def modify(self, method, *, hidden=False):
        def called(*args, **kwargs):
            if hidden:
                return
            ready(method.__self__, method.__name__)
            method(*args, **kwargs)
            if layer := self.layers.get(method.__self__):
                layer.edits.append((method.__name__, args, kwargs))
                layer.center = layer.mobject.get_center()

        return called

    def clip(self, kind, start, end, *, hidden=False):
        def played(*args, **kwargs):
            if not hidden:
                ready(args[0] if args else kwargs.get("mobject"), kind.__name__)
                self.clips.append(Clip(kind(*args, **kwargs), start, end))

        return played

    def act(self, method, start, end, *, hidden=False):
        def acted(*args, rate_func=m.smooth, path_arc=0, **kwargs):
            if not hidden:
                ready(method.__self__, method.__name__)
                timing = {"rate_func": rate_func, "path_arc": path_arc}
                if hasattr(m.Animation, method.__name__):  # an animation has its own of that name
                    animation = m.ApplyMethod(method, *args, kwargs, **timing)
                else:
                    animate = method.__self__.animate(**timing)
                    animation = getattr(animate, method.__name__)(*args, **kwargs)
                self.clips.append(Clip(animation, start, end))

        return acted

    def at(self, method, start, *, hidden=False):
        def noted(*args, **kwargs):
            if not hidden:
                self.calls.append((start, lambda: method(*args, **kwargs)))

        return noted

    def track(self, target, name):
        def keyed(*keys):
            keys = sorted(keys, key=lambda key: key[0])
            if target is self.camera:
                self.views[name] = keys
                return
            layer = self.layers[target]
            layer.unpose()
            layer.tracks[name] = keys
            layer.rebuild(layer.start)  # what is made next finds it in its place
            layer.pose(layer.matrix(layer.start), layer.fade(layer.start))

        return keyed

    # ── scene methods that play do so from the time they are called at ─────────
    def play(self, *animations, **options):
        if self.reel is None:
            return super().play(*animations, **options)
        clips = [Clip(a, self.cursor) for a in animations]
        for clip in clips:
            for name, value in options.items():
                setattr(clip.animation, name, value)
            clip.end = clip.start + float(clip.animation.run_time)
        self.clips += clips
        self.cursor = max((clip.end for clip in clips), default=self.cursor)

    def wait(self, duration=m.DEFAULT_WAIT_TIME, **options):
        if self.reel is None:
            return super().wait(duration, **options)
        self.cursor += duration

    def tear_down(self):
        self.calls.sort(key=lambda call: call[0])
        self.clips.sort(key=lambda clip: clip.start)
        for clip in self.clips:
            if isinstance(clip.animation, Sound):
                self.film.clips.append(
                    SoundClip(clip.animation, self.clock + Fraction(clip.start))
                )
        self.shots = self.camera.frame.width, self.camera.frame.get_center()
        reel, self.cursor = Reel(self), 0.0
        self.pending = {id(x) for clip in self.clips for x in clip.brings()}
        self.soloed = any(layer.solo for layer in self.layers.values())
        self.rank = {id(mob): i for i, mob in enumerate(self.layers)}
        if self.still is None:
            self.play(reel)
        else:
            self.show(self.still)
        super().tear_down()

    # ── a frame ───────────────────────────────────────────────────────────────
    def show(self, t):
        """Bring the scene to `t`: clips act on layers in their own space, then poses apply."""
        if self.reel is None:
            self.reel, self.compositor = True, Compositor()
        layers = self.layers.values()
        for layer in layers:
            layer.unpose()
        while self.calls and self.calls[0][0] <= t + NEAR:
            self.cursor, call = self.calls.pop(0)
            call()
        self.look(t)
        busy = {id(clip.animation.mobject) for clip in self.clips if clip.playing}
        for layer in layers:
            if id(layer.mobject) not in busy:
                layer.rebuild(t)
            self.span(layer, t)
        for clip in [clip for clip in self.clips if clip.start <= t + NEAR]:
            self.run(clip, t)
        for layer in layers:
            if not layer.on:  # whatever a clip has brought in
                self.remove(layer.mobject)
            layer.pose(layer.matrix(t), layer.fade(t))
        self.mobjects.sort(key=lambda mob: self.rank.get(id(mob), -1))
        self.measure(t)

    def span(self, layer, t):
        """Put the layer in the scene when its time comes, and note when it is over."""
        visible = (layer.solo if self.soloed else not layer.hidden) and layer.start <= t + NEAR
        on = visible and (t + NEAR < layer.end or layer.end >= self.duration)
        if on and not layer.on and id(layer.mobject) not in self.pending:
            self.add(layer.mobject)
        layer.on = on

    def run(self, clip, t):
        animation = clip.animation
        if not clip.playing:
            clip.playing = True
            self.pending -= {id(x) for x in clip.brings()}
            self.open(animation, clip.start)
        if t + NEAR < clip.end:
            animation.interpolate(max(0, t - clip.start) / (clip.end - clip.start))
        else:
            animation.finish()
            animation.clean_up_from_scene(self)
            self.clips.remove(clip)

    def open(self, animation, t):
        """Begin an animation: it finds the other layers where its own layer's pose puts them."""
        own = self.layers.get(animation.mobject)
        inverse = np.linalg.inv(own.matrix(t)) if own else np.eye(4)
        others = [layer for layer in self.layers.values() if layer is not own]
        for layer in others:
            layer.pose(inverse @ layer.matrix(t))
        try:
            self._bring(animation)
            animation._setup_scene(self)
            animation.begin()
        finally:
            for layer in others:
                layer.unpose()

    def look(self, t):
        camera, (width, center) = self.camera, self.shots
        for name, keys in self.views.items():
            value = sample(keys, t)
            if name == "position":
                camera.frame.move_to(center + value)
            elif name == "zoom" and not camera.three_d:
                camera.frame.scale(width / value / camera.frame.width)
            elif name in TRACKERS:
                value = math.radians(value) if name in ANGLES else value
                getattr(camera, f"{name}_tracker").set_value(value)
            else:
                setattr(camera, name, value)

    def measure(self, t):
        """Where each layer is in the picture, for the editor: left, top, right, bottom, 0 to 1."""
        if self.film.video is not None:
            return
        frame, turned = self.camera.frame, self.camera.three_d and self.camera.get_phi() != 0
        size = np.array([frame.width, -frame.height]) / (
            self.camera.get_zoom() if self.camera.three_d else 1
        )
        row = np.full((len(self.layers), 4), np.nan, "<f4")
        for i, layer in enumerate(self.layers.values()):
            box = layer.mobject.boundary_box() if layer.on and not turned else None
            if box is not None:
                corners = (box[:, :2] - frame.get_center()[:2]) / size + 0.5
                row[i] = corners[0, 0], corners[1, 1], corners[1, 0], corners[0, 1]
        self.boxes[round(t * m.config.frame_rate)] = row


# ── the preview worker ────────────────────────────────────────────────────────
PREVIEW_HEIGHT, PREVIEW_FPS = 720, 30
READY, TAKE, BOXES, FRAME, CUT, FAILED, PROGRESS, EXPORTED, SOUND, LOOK, PICTURE = range(11)
MIX = []
"""The file of the last mix, for as long as the editor may play it."""


def send(tag, a=0, b=0, body=b""):
    """A message to the editor: four little-endian u32 (tag, a, b, length), then the body."""
    out = sys.__stdout__.buffer
    out.write(struct.pack("<4I", tag, a, b, len(body)))
    out.write(body)
    out.flush()


def forget():
    """Remove the last mix."""
    while MIX:
        with contextlib.suppress(OSError):
            os.unlink(MIX.pop())


def write_sound(film):
    """Write the film's sound to a file of its own, in stereo, and tell the editor where it is."""
    forget()
    if (sound := film.soundtrack()) is None:
        return send(SOUND)
    handle, path = tempfile.mkstemp(".f32", "manim-gui-")
    MIX.append(path)
    with open(handle, "wb") as file:
        sides = sound[:, [0, min(1, sound.shape[1] - 1)]]
        file.write(np.clip(sides, -1, 1).astype("<f4", order="C"))
    send(SOUND, body=path.encode())


def load(source, path):
    """Run a project file as it is in the editor; its scene class."""
    m.config.__init__()
    if os.path.dirname(path):
        os.chdir(os.path.dirname(path))  # its files are found from beside it
    space = {"__name__": "scene", "__file__": path}
    exec(compile(source, path, "exec"), space)
    return next(
        kind for kind in reversed(space.values())
        if isinstance(kind, type) and issubclass(kind, Timeline) and kind is not Timeline
    )  # fmt: skip


def subject(kind):
    """What an animation is shown on: a square, unless it is one of text, numbers or arrows."""
    names = inspect.signature(kind).parameters if isinstance(kind, type) else {}
    if "Tex" in kind.__name__:
        return m.MathTex("a^2", "+", "b^2")
    if "text" in names or "text_mobject" in names:
        return m.Text("Manim")
    if "decimal_mob" in names:
        return m.DecimalNumber(0, font_size=96)
    if "arrow" in names:
        return m.Arrow(m.LEFT * 2, m.RIGHT * 2)
    return m.Square(color=m.BLUE, fill_opacity=0.5)


def look(source, number):
    """Show what a call makes: a shape as it is, or the frames of an animation."""
    m.config.__init__()
    m.config.pixel_width, m.config.pixel_height, m.config.frame_rate = GLANCE
    kind = getattr(m, source.removeprefix("m.").partition("(")[0])
    if not (is_shape := issubclass(kind, m.Mobject)):
        m.config.frame_height = 4.5  # closer, as the subject is small

    class Look(m.ThreeDScene if is_shape and "ThreeD" in str(kind.__mro__) else m.Scene):
        def construct(self):
            it = subject(kind)
            it.generate_target().shift(m.RIGHT * 2).set_color(m.YELLOW)
            it.save_state()
            made = eval(source, {"m": m, "np": np, "it": it, "self": self})
            if not is_shape:
                return self.play(made, run_time=1)
            if isinstance(self, m.ThreeDScene):
                self.set_camera_orientation(phi=60 * m.DEGREES, theta=-45 * m.DEGREES)
            size = max(made.width / 11, made.height / 5.5)
            # all of a plane is seen, and most of a circle, but a dot is still a dot
            self.add(made.scale(min(4, 1 / size) if size else 1).center())
            self.wait(1 / GLANCE[2])

    frames = []
    Look().render(take=frames.append)
    replay = m._engine.Replay(b"".join(frames))
    shown = b"".join(map(replay.render, range(1 if is_shape else replay.frames)))
    if np.frombuffer(shown, np.uint8).reshape(-1, 4)[:, :3].max() < 30:
        raise ValueError("there is nothing to see of it")
    width, height = replay.size
    send(LOOK, number, width << 16 | height, shown)


def png(size, pixels):
    """A picture as a PNG file."""
    (width, height), row = size, size[0] * 4
    lines = b"".join(b"\0" + pixels[at : at + row] for at in range(0, len(pixels), row))
    parts = [
        (b"IHDR", struct.pack(">2I5B", width, height, 8, 6, 0, 0, 0)),
        (b"IDAT", zlib.compress(lines)),
        (b"IEND", b""),
    ]
    return b"\x89PNG\r\n\x1a\n" + b"".join(
        struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))
        for tag, body in parts
    )


def record(source, path, stale, still=None, picture=False):
    """Record the project as a take, or its one frame at a time; tell where its layers are."""
    kind, config, out = load(source, path), m.config, []
    ratio = min(1, PREVIEW_HEIGHT / min(config.pixel_width, config.pixel_height))
    config.pixel_width = round(config.pixel_width * ratio / 2) * 2
    config.pixel_height = round(config.pixel_height * ratio / 2) * 2
    config.frame_rate = min(PREVIEW_FPS, config.frame_rate)

    def take(data):
        if stale():
            raise m.rendering.film.Cut
        out.append(data)

    scene = kind()
    scene.still = still
    film = scene.render(take=take)
    if stale():
        return None
    replay = m._engine.Replay(b"".join(out))
    empty = np.full((len(scene.layers), 4), np.nan, "<f4")
    frames = range(replay.frames) if still is None else scene.boxes
    boxes = b"".join(scene.boxes.get(i, empty).tobytes() for i in frames)
    if picture:
        send(PICTURE, body=base64.b64encode(png(replay.size, replay.render(0))))
    elif still is None:
        write_sound(film)
        send(TAKE, replay.frames, round(config.frame_rate * 1000), boxes)
    else:
        send(BOXES, 1, 0, boxes)
        send(FRAME, *replay.size, replay.render(0))
    return replay


def export(source, path, video):
    kind = load(source, path)

    class Film(kind):
        def show(self, t):
            super().show(t)
            send(PROGRESS, int(1000 * t / self.duration))

    Film.__name__ = kind.__name__
    Film().render(video, preset=kind.preset, crf=kind.crf)
    send(EXPORTED, body=video.encode())


def fail(error, path):
    """Tell the editor what failed, and at which line of the project."""
    lines = [f.lineno for f in traceback.extract_tb(error.__traceback__) if f.filename == path]
    line = (lines or [getattr(error, "lineno", None) or 0])[-1]
    send(FAILED, line, body=f"{type(error).__name__}: {error}".encode())


def requests(stream, inbox):
    """Read requests: a line of tab-separated words, the last the length of the source after it."""
    while line := stream.readline():
        verb, *words, size = line.decode().rstrip("\n").split("\t")
        inbox.put((verb, words, stream.read(int(size)).decode()))
    forget()
    os._exit(0)  # the editor is gone


def serve():
    """Answer each request once, in order; `look` only if no later one has come."""
    sys.modules["manim_gui"] = sys.modules["__main__"]
    sys.stdout = sys.stderr  # a scene's prints are not messages
    inbox = queue.Queue()
    threading.Thread(target=requests, args=(sys.stdin.buffer, inbox), daemon=True).start()
    m._engine.start_gpu()
    send(READY)
    replay, path = None, "<scene>"

    def stale():
        return any(verb in ("take", "still") for verb, _, _ in list(inbox.queue))

    while True:
        verb, words, source = inbox.get()
        try:
            if verb == "take":
                path = words[0]
                if fresh := None if stale() else record(source, path, stale):
                    replay = fresh
                else:
                    send(CUT)
            elif verb == "still":
                path = words[0]
                record(source, path, lambda: False, float(words[1]))
            elif verb == "picture":
                path = words[0]
                record(source, path, lambda: False, float(words[1]), picture=True)
            elif verb == "look":
                if all(verb != "look" for verb, _, _ in list(inbox.queue)):
                    try:
                        look(source, int(words[0]))
                    except Exception:  # some make nothing without more than their samples
                        send(LOOK, int(words[0]))
            elif verb == "frame" and replay is not None:
                frame = min(int(words[0]), replay.frames - 1)
                send(FRAME, *replay.size, replay.render(frame))
            elif verb == "export":
                export(source, *words)
            else:
                send(CUT)
        except Exception as error:
            fail(error, path)


if __name__ == "__main__":
    serve()
