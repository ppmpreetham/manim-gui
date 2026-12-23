"""Writes `src/catalog/data.rs`: every public name of ManimGX, as static Rust tables.

    uv run --no-project --with manimgx==0.1.1 python python/catalog.py > src/catalog/data.rs

ManimGX is the one source of what exists: nothing here names a class or a parameter of it.
"""

import annotationlib
import ast
import contextlib
import enum
import importlib
import inspect
import io
import json
import pkgutil
import re
import sys
import typing

import manimgx as m
import numpy as np
from typing_extensions import is_typeddict

MODULES = [
    importlib.import_module(found.name)
    for found in pkgutil.walk_packages(m.__path__, "manimgx.")
    if not found.name.endswith("__main__") and ".cli" not in found.name
]
PUBLIC = {name: getattr(m, name) for name in sorted(dir(m)) if not name.startswith("_")}
NAMES = {name: value for module in MODULES for name, value in vars(module).items()}
OPTIONS = {name: value for name, value in NAMES.items() if is_typeddict(value)}
ANGLES = {m.PI: "m.PI", m.TAU: "m.TAU", m.PI / 2: "m.PI / 2", -m.PI / 2: "-m.PI / 2"}
FILES = {"SVGMobject.file_name", "ImageMobject.filename_or_array", "Sound.source", "add_sound.sound", "Code.code_file"}
ABSTRACT = {"ArrowTip", "TransformMatchingAbstractBase"}  # bases that ManimGX will not make
SILENT = ("Self", "None")
ROLES = ("Mobject", "Animation", "Scene")
CURVE = 24  # the steps an easing's picture is drawn with
FIELD = "lambda p: 0.5 * m.rotate_vector(p, m.PI / 2)"
GRID = "((1, 2), (3, 4))"
CORNERS = "((-1, -1, 0), (1, -1, 0), (0, 1, 0))"
TONE = "np.sin(np.arange(24000) * 0.06) * 0.3"
BEZIER = "((1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 0))"
SAMPLES = {  # what a required parameter is dropped in with, by class and name, name, then kind
    "Animation.args": "$", "AnimationGroup.animations": "m.Create($)", "ApplyMethod.args": "m.UP",
    "ArcPolygon.vertices": "(-1, -1, 0), (1, -1, 0), (0, 1, 0)", "Broadcast.mobject": "m.Circle()", "Flash.point": "$", "focus_point": "$",
    "ArcPolygonFromArcs.arcs": "m.Arc(), m.ArcBetweenPoints(m.UP, m.RIGHT)",
    "BarChart.values": "(3, 1, 4, 1, 5)", "change_bar_values.values": "(1, 4, 2, 5, 3)",
    "ConvexHull.points": "(-1, -1, 0), (1, -1, 0), (0, 1, 0)",
    "ConvexHull3D.points": "(-1, -1, 0), (1, -1, 0), (0, 1, 0), (0, 0, 1)",
    "Exclusion.subject": "m.Square()", "Difference.subject": "m.Square()",
    "Difference.clip": "m.Circle()", "Exclusion.clip": "m.Circle()",
    "Intersection.vmobjects": "m.Square(), m.Circle()", "Union.vmobjects": "m.Square(), m.Circle()",
    "FunctionGraph.function": "lambda x: np.sin(x)", "ImplicitFunction.func": "lambda x, y: x * x + y * y - 4",
    "ParametricFunction.function": "lambda t: (np.cos(m.TAU * t), np.sin(m.TAU * t), 0)",
    "Group.mobjects": "m.Square(), m.Circle()", "VGroup.mobjects": "m.Square(), m.Circle()",
    "LabeledPolygram.vertex_groups": CORNERS, "Polygram.vertex_groups": CORNERS,
    "LaggedStart.animations": "m.Create($)", "Succession.animations": "m.Create($)",
    "MathTexPart.members": "m.MathTex('x')", "PhaseFlow.function": FIELD,
    "MobjectMatrix.matrix": "((m.Square(), m.Circle()),)", "MobjectTable.table": "((m.Square(), m.Circle()),)",
    "Polygon.vertices": "(-1, -1, 0), (1, -1, 0), (0, 1, 0)", "ShowSubmobjectsOneByOne.group": "$",
    "Polyhedron.vertex_coords": "((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1))",
    "Polyhedron.faces_list": "((0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3))", "Restore.mobject": "$",
    "RegularPolygram.num_vertices": "5", "Speech.source": TONE, "Speech.rate": "48000", "Sound.source": TONE, "Sound.rate": "48000", "Swap.mobjects": "$, m.Square()",
    "CyclicReplace.mobjects": "$, m.Square()", "Surface.func": "lambda u, v: (u, v, u * v)",
    "UpdateFromAlphaFunc.update_function": "lambda mob, alpha: mob.set_opacity(alpha)",
    "UpdateFromFunc.update_function": "lambda mob: mob.rotate(0.02)", "VDict.mapping_or_iterable": "{'a': m.Square()}",
    "Table.table": "(('a', 'b'), ('c', 'd'))", "MathTable.table": "(('x', 'y'), ('1', '2'))",
    "Underline.mobject": "m.Text('Text')", "MaintainPositionRelativeTo.tracked_mobject": "m.Dot()",
    "MoveAlongPath.path": "m.Circle()", "Cutout.main_shape": "m.Square()", "ApplyMatrix.matrix": GRID,
    "Cutout.mobjects": "m.Circle(radius=0.5)", "add_subpath.points": BEZIER,
    "Percent.axis": "m.RIGHT", "insert.index": "0", "insert_n_curves.n": "8", "fade_all_but.index": "0",
    "add_coordinates.axes_numbers": "(1, 2, 3)", "surround.mobject": "m.Square()", "play.animations": "m.Wait()",
    "ManimColor.args": "'#58C4DD'", "HSV.args": "(0.5, 1, 1)", "axis": "'x'", "alpha": "0.5", "opacity": "0.5",
    "angle": "m.PI / 4", "arrow": "m.Arrow()", "camera": "self.camera", "chars": "'abc'", "clip": "m.Circle()",
    "colors": "m.BLUE, m.GREEN", "complex_homotopy": "lambda z, t: z * (1 + t)", "cursor": "m.Line(m.DOWN, m.UP).scale(0.3)",
    "anim": "m.Create($)", "speedinfo": "{0.5: 2}", "animation_class": "m.FadeIn", "content": "'Subtitle'",
    "decimal_mob": "$", "dict_values": "{1: 'one'}", "dim": "0", "edges": "((1, 2), (2, 3), (3, 1))", "vertices": "(1, 2, 3)",
    "edge": "m.DOWN", "end": "m.RIGHT", "start": "m.LEFT", "factor": "1.5", "scale_factor": "1.5",
    "filename_or_array": "np.uint8([[0, 90], [180, 255]])", "func": FIELD, "function": "lambda p: p * 1.2",
    "homotopy": "lambda x, y, z, t: (x, y + t, z)", "int_func": "round", "items": "'First', 'Second'",
    "key": "'a'", "label": "'x'", "length": "2.0", "length_func": "lambda norm: min(norm, 0.5)",
    "line1": "m.Line(m.ORIGIN, m.RIGHT)", "line2": "m.Line(m.ORIGIN, m.UP)", "material": "m.Material()",
    "math_expression": "'x^2'", "matrix": GRID, "table": GRID, "method": "$.shift", "mob": "m.Square()", "n": "8",
    "number": "3", "number_update_func": "lambda alpha: 10 * alpha", "p_list": "0.5", "path_obj": "__import__('svgelements').Path('M 0 0 L 1 0 L 0 1 Z')",
    "point": "m.UP", "point_to_num_func": "lambda p: p[0]", "points": CORNERS, "source": "'sound.wav'",
    "start_anchor": "m.LEFT", "start_handle": "(-1, 1, 0)", "end_handle": "(1, 1, 0)", "end_anchor": "m.RIGHT",
    "start_point": "m.LEFT", "end_point": "m.RIGHT", "point_1": "m.LEFT", "point_2": "m.RIGHT",
    "stop_condition": "lambda: True", "target_mobject": "m.Square()", "target_number": "10", "t_matrix": GRID,
    "transposed_matrix": GRID, "tex_string": "'x^2'", "tex_strings": "'x^2 + y^2 = r^2'", "text_parts": "'Title'",
    "texs_to_color_map": "{'x': m.RED}", "title": "'Title'", "tex": "'x'", "typst_code": "'Text'", "value": "1.0", "d_value": "1.0",
    "traced_point_func": "$.get_center", "update_function": "lambda mob, dt: mob.rotate(dt)", "vector": "m.Vector(m.UP)",
    "add_updater.func": "lambda dt: None", "ApplyFunction.function": "lambda mob: mob.scale(1.5)",
    "BraceLabel.text": "'x'", "BraceText.text": "'Text'", "change_label.text": "'y'", "add.mobjects": "m.Dot()",
    "add_to_back.mobjects": "m.Dot()", "insert.mobject": "m.Dot()", "replace.new": "m.Circle()",
    "add.mapping_or_iterable": "{'b': m.Circle()}", "add_key_value_pair.key": "'c'",
    "add_key_value_pair.value": "m.Circle()", "anchors1": CORNERS, "handles1": CORNERS, "handles2": CORNERS,
    "anchors2": CORNERS, "new_points": BEZIER, "curves": f"({BEZIER},)", "add_smooth_curve_to.points": "m.UP",
    "Code.code_string": "'print(42)'", "SVGMobject.file_name": "None",
 "vectors": "m.UP", "width": "2.0", "height": "2.0", "index": "0",
}  # fmt: skip
KINDS = {
    "Number": "1.0", "Integer": "1", "Bool": "True", "Color": "m.BLUE", "Point": "m.RIGHT",
    "Text": "'Text'", "File": "None", "Easing": "m.smooth", "Object": "$", "Code": "None",
}  # fmt: skip
MACHINERY = "machinery"  # how ManimGX marks what only it calls


def text(value):
    """A Rust string literal."""
    return json.dumps(value, ensure_ascii=False)


def summary(doc):
    """The first sentence of a docstring, its links and markup taken out."""
    doc = " ".join((doc or "").split("\n\n")[0].split())
    doc = re.sub(r"\[`?([^]`]+)`?\]\[[^]]*\]", r"\1", doc).replace("`", "")
    return re.split(r"(?<=[.:;])\s", doc)[0].rstrip(".:;")


def described(doc):
    """The parameters a Google-style docstring describes."""
    found = re.search(r"\n\s*Args:\n(.*?)(?:\n\s*\n\s*[A-Z]\w+:\n|\Z)", doc or "", re.S)
    if not found:
        return {}
    lines, out, name = found[1].split("\n"), {}, None
    indent = len(lines[0]) - len(lines[0].lstrip())
    for line in lines:
        if head := re.match(rf"\s{{{indent}}}\*{{0,2}}(\w+): (.*)", line):
            name, out[head[1]] = head[1], head[2]
        elif name:
            out[name] += " " + line.strip()
    return {key: summary(value) for key, value in out.items()}


def fields(cls):
    """The docstrings under a TypedDict's fields, its bases' too."""
    out = {}
    for base in getattr(cls, "__orig_bases__", ()):
        out |= fields(base) if is_typeddict(base) else {}
    body = ast.parse(inspect.cleandoc("\n" + inspect.getsource(cls))).body[0].body
    for field, doc in zip(body, body[1:]):
        if isinstance(field, ast.AnnAssign) and isinstance(doc, ast.Expr):
            out[field.target.id] = summary(ast.literal_eval(doc.value))
    return out


def annotation(value):
    if isinstance(value, typing.ForwardRef):
        value = value.__forward_arg__
    if isinstance(value, type) and not typing.get_args(value):
        value = value.__name__
    return re.sub(r"\b(?:\w+\.)+", "", str(value)).strip("'\"")


def kind(note, name):
    """How a parameter is edited, from its annotation."""
    note = re.sub(r"\s*\|\s*None$", "", note)
    alias = NAMES.get(note)
    if isinstance(alias, typing.TypeAliasType):
        alias = annotationlib.call_evaluate_function(
            alias.evaluate_value, annotationlib.Format.FORWARDREF
        )
    if typing.get_origin(alias) is typing.Literal:
        note = str(alias).removeprefix("typing.")
    if note.startswith("Literal[") and note.endswith("]"):
        choices = ast.literal_eval(f"({note[8:-1]},)")
        return f"Type::Choice(&[{', '.join(text(repr(c)) for c in choices)}])"
    if isinstance(alias, type) and issubclass(alias, enum.Enum):
        return f"Type::Choice(&[{', '.join(text(f'm.{note}.{c.name}') for c in alias)}])"
    if note.startswith(("float | ", "ParsableManimColor | ")) and "Vector" not in note:
        note = note.split(" | ")[0]
    simple = {"File": "File", "float": "Number", "int": "Integer", "bool": "Bool", "str": "Text"}
    if note in simple:
        return f"Type::{simple[note]}"
    if name.endswith("rate_func") or note in ("RateFunc", "RateFunction"):
        return "Type::Easing"
    if re.fullmatch(r"(Parsable)?ManimColor|Colors", note):
        return "Type::Color"
    if re.match(r"(Point|Vector)[23]D(Like)?\b(?!_)", note) or note == "float | Vector3DLike":
        return "Type::Point"
    first = note.split(" | ")[0].split("[")[0]
    if first == "M" or (isinstance(NAMES.get(first), type) and issubclass(NAMES[first], m.Mobject)):
        return "Type::Object"
    return "Type::Code"


def source(value):
    """Python source for a default value; empty if it has none."""
    if value is inspect.Parameter.empty:
        return ""
    for name, public in PUBLIC.items():
        if public is value and (callable(value) or isinstance(value, m.ManimColor)):
            return f"m.{name}"
        if isinstance(value, np.ndarray) and isinstance(public, np.ndarray):
            if np.array_equal(public, value):
                return f"m.{name}"
        if isinstance(value, m.ManimColor) and isinstance(public, m.ManimColor):
            if public == value:
                return f"m.{name}"
    if isinstance(value, enum.Enum):
        return f"m.{type(value).__name__}.{value.name}"
    if isinstance(value, np.ndarray):
        return repr(tuple(value.tolist()))
    if isinstance(value, float) and value in ANGLES:
        return ANGLES[value]
    if isinstance(value, float):
        return repr(round(value, 6))
    if isinstance(value, (tuple, list)):
        parts = [source(part) for part in value]
        return f"({', '.join(parts)}{',' * (len(parts) == 1)})" if all(parts) else ""
    return repr(value) if isinstance(value, (bool, int, str, type(None))) else ""


def example(owner, name, edited):
    """What a required parameter is given until it is edited; `$` is the layer it lands on."""
    if found := SAMPLES.get(f"{owner}.{name}") or SAMPLES.get(name):
        return found
    if edited.startswith("Type::Choice"):
        return json.loads(re.search(r'"(?:[^"\\]|\\.)*"', edited)[0])
    return KINDS[edited.removeprefix("Type::")]


def param(name, note, default="", doc="", sample="", many=False):
    return (
        f"Param {{ name: {text(name)}, kind: {kind(note, name)}, default: {text(default)}, "
        f"sample: {text(sample)}, doc: {text(doc)}, many: {str(many).lower()} }}"
    )


def signature(owner, function, doc):
    """The parameters a callable names itself, and the shared options it takes beside them."""
    try:
        parameters = list(inspect.signature(function).parameters.values())
    except (TypeError, ValueError):
        return "&[]", "&[]"
    docs, own, shared = described(doc), [], []
    for p in parameters:
        note = "File" if f"{owner}.{p.name}" in FILES else annotation(p.annotation)
        if p.name in ("self", "cls"):
            continue
        if p.kind is p.VAR_KEYWORD:
            options = re.fullmatch(r"Unpack\[(\w+)\]", note)
            shared += [options[1]] if options and options[1] in OPTIONS else []
        else:
            many = p.kind is p.VAR_POSITIONAL
            needed = many or p.default is p.empty or f"{owner}.{p.name}" in SAMPLES
            sample = example(owner, p.name, kind(note, p.name)) if needed else ""
            own.append(param(p.name, note, source(p.default), docs.get(p.name, ""), sample, many))
    options = ", ".join(f"&{name.strip('_').upper()}" for name in shared)
    return f"&[{', '.join(own)}]", f"&[{options}]"


def section(value):
    """The part of ManimGX a name is from."""
    return getattr(value, "__module__", "").rpartition(".")[2].replace("_", " ").strip()


SHELF = []  # what the library lists, by kind, section and name
FIRST = ["shapes", "text", "plotting", "three d", "mobject", "motion", "transform"]  # sections


def entry(name, role, value, owner="", bases=(), note=""):
    if not owner:
        SHELF.append((role, section(value), name))
    doc = inspect.getdoc(value) if callable(value) else note
    call = value.__init__ if isinstance(value, type) and value.__init__ is object.__init__ else value
    own, shared = signature(name, call, doc) if callable(value) else ("&[]", "&[]")
    listed = ", ".join(text(base) for base in bases)
    print(
        f"    Entry {{ name: {text(name)}, role: Role::{role}, section: {text(section(value))}, "
        f"doc: {text(summary(doc))}, owner: {text(owner)}, bases: &[{listed}], "
        f"params: {own}, options: {shared} }},"
    )


def rank(role, section, name):
    """Where the library lists a name: the sections most is made from come first."""
    kinds = ["Mobject", "Animation", "Scene", "Value", "Function", "Constant"]
    place = FIRST.index(section) if section in FIRST else len(FIRST)
    return kinds.index(role), place, section, name


def returns(function):
    try:
        return annotation(inspect.signature(function).return_annotation)
    except (TypeError, ValueError):
        return ""


def methods(cls, stop, changes, asks):
    """What a class adds that can be called on it: what changes it, and what it answers."""
    for name, value in vars(cls).items():
        if name.startswith("_") or not inspect.isfunction(value) or name in stop:
            continue
        if MACHINERY in getattr(value, "__deprecated__", "").lower():
            continue
        entry(name, changes if returns(value) in SILENT else asks, value, cls.__name__)


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    with contextlib.redirect_stdout(io.StringIO()) as tables:
        write_tables()
    print("//! Written by `python/catalog.py` from ManimGX; do not edit.\n")
    print("use super::{Curve, Entry, Param, Role, Swatch, Type};\n")
    for name, cls in sorted({k.strip("_"): v for k, v in OPTIONS.items()}.items()):
        if f"&{name.upper()}" not in re.findall(r"&[A-Z0-9]+\b", tables.getvalue()):
            continue
        docs, hints = fields(cls), {}
        for base in reversed(cls.__mro__):
            hints |= getattr(base, "__annotations__", {})
        parts = [param(k, annotation(v), doc=docs.get(k, "")) for k, v in hints.items()]
        print(f"static {name.upper()}: [Param; {len(parts)}] = [{', '.join(parts)}];")
    print(tables.getvalue(), end="")


def write_tables():
    easings, colors = [], []
    print("\npub static NAMES: &[Entry] = &[")
    for name, value in PUBLIC.items():
        if inspect.ismodule(value) or isinstance(value, typing.TypeAliasType):
            continue
        if isinstance(value, m.ManimColor):
            colors.append((name, value))
        elif isinstance(value, type):
            role = next(
                (r for r in ROLES if issubclass(value, NAMES[r]) and name not in ABSTRACT), "Value"
            )
            entry(name, role, value, bases=[c.__name__ for c in value.__mro__[1:-1]])
        elif callable(value):
            easing = section(value) == "easing" and list(inspect.signature(value).parameters)
            if easing and all(
                p.default is not p.empty for p in list(inspect.signature(value).parameters.values())[1:]
            ) and returns(value) == "float":  # fmt: skip
                easings.append((name, value))
            entry(name, "Function", value)
        else:
            entry(name, "Constant", value, note=re.sub(r" at 0x\w+", "", repr(value))[:80])
    shelf = sorted(range(len(SHELF)), key=lambda i: rank(*SHELF[i]))
    print(f"];\n\npub static SHELF: [u16; {len(shelf)}] = {shelf};")
    print("\npub static METHODS: &[Entry] = &[")
    seen = {c for v in PUBLIC.values() if isinstance(v, type) for c in v.__mro__}
    lifecycle = {"construct", "setup", "tear_down", "render"}
    for cls in sorted(seen, key=lambda c: c.__name__):
        if issubclass(cls, m.Mobject):
            methods(cls, (), "Method", "Query")
        elif issubclass(cls, m.Scene):
            methods(cls, lifecycle, "Call", "Query")
        elif cls is m.Camera:
            methods(cls, (), "Call", "Query")
    print("];\n\npub static EASINGS: &[Curve] = &[")
    for name, value in easings:
        points = ", ".join(repr(round(float(value(i / CURVE)), 5)) for i in range(CURVE + 1))
        print(f"    Curve {{ source: {text('m.' + name)}, points: [{points}] }},")
    print("];\n\npub static COLORS: &[Swatch] = &[")
    for name, value in colors:
        print(f"    Swatch {{ source: {text('m.' + name)}, rgb: 0x{value.to_hex()[1:7]} }},")
    print("];")


main()
