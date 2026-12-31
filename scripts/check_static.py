#!/usr/bin/env python3
"""Static verification without a compiler: structure, configuration syntax,
JNI signatures, UI/core method names, Android settings and bracket balance."""
import json
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "app/src/main"
CORE = ROOT / "native/dncode-core/src"
errors: list[str] = []
passed: list[str] = []


def check(condition: bool, message: str) -> None:
    if not condition:
        errors.append(message)


def done(name: str, before: int) -> None:
    if len(errors) == before:
        passed.append(name)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def strip_code(code: str, rust: bool) -> str:
    """Removes comments, strings and char literals so brackets can be counted."""
    out, i, n = [], 0, len(code)
    while i < n:
        if code.startswith("//", i):
            end = code.find("\n", i)
            i = n if end < 0 else end
            continue
        if code.startswith("/*", i):
            end = code.find("*/", i + 2)
            i = n if end < 0 else end + 2
            continue
        char = code[i]
        if rust and char in "br" and (i == 0 or not (code[i - 1].isalnum() or code[i - 1] == "_")):
            raw = re.compile(r'b?r(#*)"').match(code, i)
            if raw:
                closing = '"' + raw.group(1)
                end = code.find(closing, raw.end())
                i = n if end < 0 else end + len(closing)
                continue
        if char == '"':
            i += 1
            while i < n and code[i] != '"':
                i += 2 if code[i] == "\\" else 1
            i += 1
            continue
        if char == "'":
            literal = re.compile(r"'(\\u\{[0-9a-fA-F]+\}|\\u[0-9a-fA-F]{4}|\\.|[^\\'])'").match(code, i)
            if literal:
                i = literal.end()
                continue
        out.append(char)
        i += 1
    return "".join(out)


def balanced(code: str) -> bool:
    pairs, stack = {")": "(", "]": "[", "}": "{"}, []
    for char in code:
        if char in "([{":
            stack.append(char)
        elif char in pairs and (not stack or stack.pop() != pairs[char]):
            return False
    return not stack


# --- structure ---------------------------------------------------------------
mark = len(errors)
for name in [
    "settings.gradle", "build.gradle", "app/build.gradle", "app/src/main/AndroidManifest.xml",
    "native/Cargo.toml", "native/dncode-jni/src/lib.rs", "native/dncode-core/src/lib.rs",
    "third_party/rust-analyzer/Cargo.toml", "third_party/rust-analyzer/Cargo.lock",
    "third_party/rust-analyzer/LICENSE-MIT", "third_party/rust-analyzer/LICENSE-APACHE",
    ".github/workflows/android.yml", ".github/workflows/build-apk.yml",
    "README.md", "BUILD.md", "ARCHITECTURE.md", "ANDROID.md", "RUST_ANALYZER.md", "GITHUB_ACTIONS.md",
]:
    check((ROOT / name).is_file(), f"missing file: {name}")
done("required files", mark)

# --- configuration syntax ----------------------------------------------------
mark = len(errors)
for path in APP.rglob("*.xml"):
    try:
        ET.parse(path)
    except ET.ParseError as error:
        errors.append(f"{path.relative_to(ROOT)}: {error}")
for path in (APP / "assets").rglob("*.json"):
    try:
        json.loads(read(path))
    except ValueError as error:
        errors.append(f"{path.relative_to(ROOT)}: {error}")
for path in [*(ROOT / "native").rglob("Cargo.toml"), ROOT / "native/.cargo/config.toml",
             ROOT / "third_party/rust-analyzer/Cargo.toml"]:
    try:
        tomllib.loads(read(path))
    except tomllib.TOMLDecodeError as error:
        errors.append(f"{path.relative_to(ROOT)}: {error}")
done("XML, JSON and TOML syntax", mark)

try:
    import yaml

    mark = len(errors)
    for path in (ROOT / ".github/workflows").glob("*.yml"):
        try:
            document = yaml.safe_load(read(path))
            check("jobs" in document, f"{path.name}: no jobs")
            for job, body in document.get("jobs", {}).items():
                check("runs-on" in body and "steps" in body, f"{path.name}: job {job} incomplete")
                for need in body.get("needs", []):
                    check(need in document["jobs"], f"{path.name}: unknown needs {need}")
        except yaml.YAMLError as error:
            errors.append(f"{path.name}: {error}")
    done("workflow YAML", mark)
except ImportError:
    print("note: PyYAML not installed, workflow YAML not parsed")

# --- JNI ---------------------------------------------------------------------
mark = len(errors)
java_native = read(APP / "java/dev/dncode/ide/core/NativeCore.java")
rust_jni = read(ROOT / "native/dncode-jni/src/lib.rs")
declared = re.findall(r"static native (\w+) (native\w+)\(([^)]*)\);", java_native)
check(len(declared) == 3, "expected three native methods")
types = {"String": "JString<'local>", "long": "jlong"}
for returns, name, params in declared:
    symbol = f"Java_dev_dncode_ide_core_NativeCore_{name}"
    found = re.search(rf"fn {symbol}<'local>\((.*?)\)\s*->\s*(\w+)", rust_jni, re.S)
    if not found:
        errors.append(f"JNI: {symbol} not implemented")
        continue
    rust_params = [p.split(":", 1)[1].strip() for p in found.group(1).split(",") if p.strip()]
    expected = ["JNIEnv<'local>", "JClass<'local>"] + [types[p.split()[0]] for p in params.split(",")]
    check(rust_params == expected, f"JNI: {name} parameters {rust_params} != {expected}")
    check(returns == "String" and found.group(2) == "jstring", f"JNI: {name} return type")
check('name = "dncode"' in read(ROOT / "native/dncode-jni/Cargo.toml"), "library must be named dncode")
check('System.loadLibrary("dncode")' in read(APP / "java/dev/dncode/ide/core/Core.java"), "loadLibrary mismatch")
done("JNI signatures", mark)

# --- UI <-> core protocol ------------------------------------------------------
mark = len(errors)
java_sources = "\n".join(read(p) for p in APP.rglob("*.java"))
rust_sources = "\n".join(read(p) for p in CORE.rglob("*.rs"))
dispatch = set(re.findall(r'^\s*"([a-z]+\.[A-Za-z]+)" =>', read(CORE / "api.rs"), re.M))
prefixes = "app|settings|project|fs|doc|search|lsp|cargo|toolchain|process"
events_handled = set(re.findall(rf'case "((?:{prefixes})\.[A-Za-z]+)"', java_sources))
events_handled |= set(re.findall(rf'equals\("((?:{prefixes})\.[A-Za-z]+)"\)\) \{{\s*progress', java_sources))
events_sent = set(re.findall(r'"type": "([a-z]+\.[a-z]+)"', rust_sources))
literals = set(re.findall(rf'"((?:{prefixes})\.[A-Za-z]+)"', java_sources))
called = literals - events_handled - events_sent
check(not called - dispatch, f"UI calls unknown core methods: {sorted(called - dispatch)}")
check(not events_handled - events_sent, f"UI handles events the core never sends: {sorted(events_handled - events_sent)}")
done(f"UI/core protocol ({len(called)} methods used, {len(events_handled)} events handled)", mark)

# --- Android settings ----------------------------------------------------------
mark = len(errors)
gradle = read(ROOT / "app/build.gradle")
for needle in ["minSdk 28", "targetSdk 28", "abiFilters 'arm64-v8a'", "useLegacyPackaging = true",
               "disable += 'ExpiredTargetSdkVersion'"]:
    check(needle in gradle, f"app/build.gradle: missing {needle}")
manifest = ET.parse(APP / "AndroidManifest.xml").getroot()
android = "{http://schemas.android.com/apk/res/android}"
for node in [manifest.find("application"), *manifest.find("application").findall("activity")]:
    name = node.get(android + "name")
    check((APP / f"java/dev/dncode/ide/{name[1:]}.java").is_file(), f"manifest class missing: {name}")
styles = {s.get("name") for s in ET.parse(APP / "res/values/styles.xml").getroot()}
for style in re.findall(r"R\.style\.(\w+)", java_sources):
    check(style.replace("_", ".") in styles, f"unknown style {style}")
done("Android configuration", mark)

# --- source sanity -------------------------------------------------------------
mark = len(errors)
sources = [*(ROOT / "native").rglob("*.rs"), *APP.rglob("*.java")]
for path in sources:
    if "target" in path.parts:
        continue
    code = read(path)
    check(balanced(strip_code(code, path.suffix == ".rs")), f"{path.relative_to(ROOT)}: unbalanced brackets")
    check(not re.search(r"\bTODO\b|\bFIXME\b|todo!\(|unimplemented!\(", code), f"{path.name}: placeholder")
    if path.suffix == ".rs":
        production = code.split("#[cfg(test)]")[0]
        check(not re.search(r"\.unwrap\(\)|\.expect\(", production), f"{path.name}: unwrap/expect outside tests")
    else:
        package = re.search(r"^package ([\w.]+);", code, re.M)
        check(bool(package) and path.parent.as_posix().endswith(package.group(1).replace(".", "/")),
              f"{path.name}: package does not match folder")
for module in re.findall(r"^pub mod (\w+);", read(CORE / "lib.rs"), re.M):
    check((CORE / f"{module}.rs").is_file() or (CORE / module / "mod.rs").is_file(), f"missing module {module}")
done(f"bracket balance, packages, modules, no unwrap/TODO ({len(sources)} files)", mark)

# --- Java imports ----------------------------------------------------------------
mark = len(errors)
for path in APP.rglob("*.java"):
    code = read(path)
    body = strip_code(re.sub(r"^import .*$", "", code, flags=re.M), False)
    for imported in re.findall(r"^import ([\w.]+);", code, re.M):
        simple = imported.rsplit(".", 1)[1]
        check(bool(re.search(rf"\b{simple}\b", body)), f"{path.name}: unused import {imported}")
done("no unused Java imports", mark)

for line in passed:
    print("PASS", line)
for line in errors:
    print("FAIL", line)
sys.exit(1 if errors else 0)
