#!/usr/bin/env python3
"""Makes pathtrace.inc, the path tracer for a processor, out of the shaders a card runs, so that there is one of it to look after.

  python3 cpu/translate.py           after a change to pathtrace.wgsl or what goes in front of it (needs cargo)

Without that the build leaves the native tracer out, and the processor runs the shader as before.
naga writes the shaders as Metal; metal.h has what of Metal that uses, and wide.h the search for what a ray meets, in place of tree.wgsl's.
"""

import hashlib
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHADERS = [HERE.parent / "shaders" / name for name in ("tree.wgsl", "field.wgsl", "lamps.wgsl", "pathtrace.wgsl")]

MEET = """
    const metal::float3 inverse = safeInvDir({dir});
    float far = metal::min({best}.t, {tFar});
    const float o[3] = {{{orig}.x, {orig}.y, {orig}.z}}, d[3] = {{{dir}.x, {dir}.y, {dir}.z}}, inv[3] = {{inverse.x, inverse.y, inverse.z}};
    wide::tree->meet(o, d, inv, {tNear}, far, [&](uint i, float t, float u, float v) __attribute__((always_inline)) {{
        if (passes(bvhTris[i], u, v, {hidden}, {anyHit}, {rest})) return false;
        {best}.hit = true;
        if ({anyHit}) return true;
        {best}.t = far = t;
        {best}.triIdx = i;
        {best}.u = u;
        {best}.v = v;
        {best}.isFloor = false;
        return false;
    }});
}}
"""


def main():
    text = subprocess.run(["cargo", "run", "--release", "--quiet", "--locked", "--manifest-path", HERE / "wgsl2c/Cargo.toml", "--", *SHADERS],
                          check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout
    text = re.sub(r"#include .*\n", "", text).replace("using metal::uint;\n", "")
    text = re.sub(r"\[\[.*?\]\]", "", text)
    text = re.sub(r"metal::((?:float|int|uint|bool)[234])\(", r"metal::mk_\1(", text)
    text = re.sub(r"(?<![\w.])(\d+\.\d+(?:e[+-]?\d+)?)(?![\w.])", r"\1f", text)
    text = re.sub(r"static_cast<", r"metal::to<", text)
    text = re.sub(r"(typedef \S+ type_\d+)\[1\];", r"\1[1 << 24];", text)

    # Everything the entry point is given, by name.
    given = re.search(r"kernel void cs_main\((.*?)\n\) \{", text, re.S).group(1).split("\n, ")[1:]
    fields, passed = [], []
    for part in given:
        kind, name = part.strip().rsplit(" ", 1)
        if kind.endswith("&"):
            kind = re.sub(r"\b(constant|device|const)\b", "", kind[:-1]).strip()
            fields.append(f"    const {kind}* {name};")
            passed.append(f"*b.{name}")
        else:
            fields.append(f"    {kind} {name};")
            passed.append(f"b.{name}")
    text += "\nstruct Bound {\n" + "\n".join(fields) + "\n};\n"
    text += "void run(const Bound& b, uint x, uint y) { cs_main(metal::uint3{x, y, 0}, " + ", ".join(passed) + "); }\n"
    text = text.replace("kernel void", "static void")
    text = re.sub(r"^((?:metal::)?\w+(?:<[^>]*>)?) (\w+)\($", r"static \1 \2(", text, flags=re.M)

    begin = text.index("static void meet(")
    body = text.index(") {\n", begin) + 4
    end = text.index("\n}\n", body) + 3
    names = [line.strip(" ,").rsplit(" ", 1)[1] for line in text[begin:body].splitlines()[1:8]]
    rest = re.search(r"= passes\((?:[^,]+, ){5}(.*)\);", text[body:end]).group(1)
    named = dict(zip(("best", "orig", "dir", "tNear", "tFar", "hidden", "anyHit"), names))
    text = text[:body] + MEET.format(rest=rest, **named).lstrip("\n") + text[end:]

    marks = " ".join(hashlib.sha256(path.read_bytes().replace(b"\r\n", b"\n")).hexdigest() for path in SHADERS)
    (HERE / "pathtrace.inc").write_text(f"// {marks}\n// Made by translate.py; do not change it here.\nnamespace pt {{\n{text}\n}}\n",
                                        encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
