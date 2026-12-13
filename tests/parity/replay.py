"""Replay the documented headless inputs using both public string renderers."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unicodedata

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OBSERVATIONS = ROOT / "docs/ink-8/observations.md"

INK = """
import {text} from 'node:stream/consumers';
import {createElement as h} from 'react';
import * as ink from 'ink';

function element(x) {
    if (typeof x === 'string') return x;
    const [tag, props, ...children] = x;
    if (props.transform === 'uppercase') props.transform = s => s.toUpperCase();
    return h(ink[tag], props, ...children.map(element));
}
const cases = JSON.parse(await text(process.stdin));
console.log(JSON.stringify(cases.map(([columns, tree]) =>
    ink.renderToString(element(tree), {columns}))));
"""


def cases(markdown):
    rows = []
    for line in markdown.splitlines():
        if not line.startswith('| <a name="s'):
            continue
        anchor, label, width, tree, ink, _ = line.removesuffix(' |').split(' | ')
        number = f"{len(rows) + 1:03}"
        if anchor.replace("*", "") != f'| <a name="s{number}"></a>S{number}':
            raise ValueError(f"Expected S{number}, found {anchor}")
        name = f"S{number} {label.strip('`')}"
        rows.append((name, int(width), json.loads(tree.strip('`')), json.loads(ink.strip('`'))))
    if len(rows) != 124:
        raise ValueError(f"Expected 124 headless inputs, found {len(rows)}")
    return rows


def literal(value):
    if isinstance(value, str):
        value = value.replace("{", "{{").replace("}", "}}")
    encoded = json.dumps(value, ensure_ascii=False)
    return re.sub(r"\\u(....)", r"\\u{\1}", encoded)


def rsx(tree):
    if isinstance(tree, str):
        return literal(tree)
    tag, props, *children = tree
    element = {"Box": "row", "Text": "text", "Transform": "transform",
               "Spacer": "spacer", "Newline": "newline"}[tag]
    attrs = []
    for key, value in props.items():
        if key == "transform" and value == "uppercase":
            attrs.append("transform_line: dioxus_vdom::AttributeValue::any_value(upper as LineTransform),")
            continue
        if not re.fullmatch("[a-z][a-zA-Z0-9]*", key) or not isinstance(value, (str, float, int)):
            raise ValueError(f"Unsupported property {key!r} with value {value!r}")
        name = re.sub("[A-Z]", lambda m: "_" + m[0].lower(), key)
        attrs.append(f"{name}: {literal(value)},")
    return " ".join([element, "{", *attrs, *map(rsx, children), "}"])


def write_app(app, batches):
    (app / "src").mkdir()
    shutil.copy(ROOT / "Cargo.lock", app / "Cargo.lock")
    (app / "Cargo.toml").write_text(
        '[package]\nname="ink-samples"\nversion="0.0.0"\nedition="2024"\n'
        '[dependencies]\ndioxus-ink = { path = ' + json.dumps(str(ROOT)) + ' }\n'
    )
    source = [
        "use dioxus_ink::{LineTransform,prelude::*};",
        "fn upper(s: &str, _: usize) -> String {s.to_uppercase()}",
        "fn main() {",
    ]
    for flag, batch in batches:
        source.append(f'if std::env::var_os("{flag}").is_some() {{')
        for _, width, tree, _ in batch:
            expression = "render_to_string(|| rsx! {" + rsx(tree) + "}, " + str(width) + ")"
            source.append('println!("{:?}", ' + expression + '.as_bytes());')
        source.append("}")
    (app / "src/main.rs").write_text("\n".join(source + ["}"]))


def compare(app, flag, batch):
    env = {k: v for k, v in os.environ.items() if k not in ("NO_COLOR", "FORCE_COLOR")}
    env[flag] = "1"
    env["CARGO_TARGET_DIR"] = str(Path(env.get("CARGO_TARGET_DIR", ROOT / "target")).resolve())
    reference = json.loads(subprocess.check_output(
        ["node", "--input-type=module", "-e", INK], cwd=HERE, env=env, text=True,
        input=json.dumps([(width, tree) for _, width, tree, _ in batch]),
    ))
    output = subprocess.check_output(
        ["cargo", "run", "--quiet", "--offline"], cwd=app, env=env, text=True,
    )
    actual = [bytes(json.loads(line)).decode() for line in output.splitlines()]
    if len(reference) != len(batch) or len(actual) != len(batch):
        raise ValueError(f"Incomplete output for {flag}: {len(reference)} Ink, {len(actual)} Dioxus")
    differences = 0
    for (name, _, _, expected), left, right in zip(batch, reference, actual):
        left, right = (unicodedata.normalize("NFC", s) for s in (left, right))
        if left != right or left != expected:
            print(f"{name} ({flag})\n  recorded {expected!r}\n  Ink {left!r}\n  Dioxus {right!r}")
            differences += 1
    return differences


def main():
    if json.loads((HERE / "node_modules/ink/package.json").read_text())["version"] != "8.0.0":
        raise ValueError("Expected Ink 8.0.0")
    rows = cases(OBSERVATIONS.read_text())
    batches = [("NO_COLOR", rows[:119]), ("FORCE_COLOR", rows[119:])]
    with tempfile.TemporaryDirectory() as work:
        app = Path(work)
        write_app(app, batches)
        differences = sum(compare(app, flag, batch) for flag, batch in batches)
    print(f"{differences} differences in {len(rows)} headless comparisons")
    return int(differences != 0)


if __name__ == "__main__":
    raise SystemExit(main())
