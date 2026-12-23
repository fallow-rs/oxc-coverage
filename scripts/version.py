#!/usr/bin/env python3
"""Set or check the one version of the workspace.

Usage:
  scripts/version.py set <version>
  scripts/version.py check [--tag <tag>]

`[workspace.package] version` in the root Cargo.toml is the version of every
crate and of every npm package. `set` writes a version in each place that shows
one, then runs the check. `check` fails when a place has another version, and
with `--tag` also when the tag is not `v<workspace version>`.
"""

import argparse
import json
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAPI = ROOT / "crates/oxc_coverage_instrument_napi"
RELEASE_WORKFLOW = ROOT / ".github/workflows/release-npm.yml"
NPM_SCOPE = "@oxc-coverage-instrument/"
VERSION = re.compile(r"\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?")

# Each pattern captures the text before a version. The version follows it.
WORKSPACE_VERSION = r'(?m)^(\[workspace\.package\]\n(?:[^\[\n].*\n|\n)*?version = ")[^"]+'
SUITE_REQUIREMENT = r'(?m)^(oxc_coverage_\w+ = (?:\{ version = )?")([^"]+)'
LOCKED_CRATE = r'(name = "oxc_coverage_\w+"\nversion = ")[^"]+'


def read_toml(path):
    return tomllib.loads(path.read_text())


def readmes():
    return [ROOT / "README.md", *sorted(ROOT.glob("crates/*/README.md"))]


def readme_requirement(version):
    """An install snippet shows `major.minor`."""
    return ".".join(version.split(".")[:2])


def load_npm():
    paths = [NAPI / "package.json", NAPI / "package-lock.json"]
    paths += sorted(NAPI.glob("npm/*/package.json"))
    return {path: json.loads(path.read_text()) for path in paths}


def npm_places(npm, version):
    """Yield (label, object, key, expected value) for each npm version."""
    manifest = npm[NAPI / "package.json"]
    lock = npm[NAPI / "package-lock.json"]
    packages = lock["packages"]
    for path, document in npm.items():
        yield f"{path.relative_to(NAPI)} version", document, "version", version
    yield "package-lock.json root package version", packages[""], "version", version
    for name in manifest["optionalDependencies"]:
        if not name.startswith(NPM_SCOPE):
            continue
        locked = packages.get(f"node_modules/{name}", {})
        tarball = f"{name}/-/{name.removeprefix(NPM_SCOPE)}-{version}.tgz"
        pin = f"optional dependency {name}"
        yield f"package.json {pin}", manifest["optionalDependencies"], name, version
        yield f"package-lock.json {pin}", packages[""]["optionalDependencies"], name, version
        yield f"package-lock.json package {name} version", locked, "version", version
        yield (
            f"package-lock.json package {name} URL",
            locked,
            "resolved",
            f"https://registry.npmjs.org/{tarball}",
        )


def set_version(version):
    def substitute(path, pattern, value):
        text = path.read_text()
        path.write_text(re.sub(pattern, lambda match: match[1] + value, text))

    substitute(ROOT / "Cargo.toml", WORKSPACE_VERSION, version)
    substitute(ROOT / "Cargo.toml", SUITE_REQUIREMENT, version)
    substitute(ROOT / "Cargo.lock", LOCKED_CRATE, version)
    for path in readmes():
        substitute(path, SUITE_REQUIREMENT, readme_requirement(version))

    npm = load_npm()
    for _, document, key, expected in npm_places(npm, version):
        if document.get(key) != expected:
            document[key] = expected
            # The hash of the previous tarball does not match the new one.
            document.pop("integrity", None)
    for path, document in npm.items():
        path.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n")


def dependency_entries(manifest):
    """Yield (table, crate, spec) from each dependency table, `[target.*]` included."""
    for scope in (manifest, *manifest.get("target", {}).values()):
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            for key, spec in scope.get(table, {}).items():
                spec = spec if isinstance(spec, dict) else {"version": spec}
                yield table, spec.get("package", key), spec


def check_crates(workspace, version):
    crates = {path.parent: read_toml(path) for path in sorted(ROOT.glob("crates/*/Cargo.toml"))}
    directories = {crate["package"]["name"]: path for path, crate in crates.items()}
    # A crate resolves an inherited dependency under the name of the root entry.
    aliases = {}

    for key, spec in workspace["dependencies"].items():
        spec = spec if isinstance(spec, dict) else {"version": spec}
        crate = spec.get("package", key)
        if crate not in directories:
            continue
        aliases[key] = crate
        if "path" not in spec or (ROOT / spec["path"]).resolve() != directories[crate]:
            yield f"[workspace.dependencies] {key} does not have the path of {crate}"
        if spec.get("version") != version:
            yield f"[workspace.dependencies] {key} has version {spec.get('version')}"

    # Cargo cannot publish a crate before the crates that it depends on.
    publish_list = re.search(r"\n +CRATES: >-\n((?: +oxc_coverage_\w+\n)+)", RELEASE_WORKFLOW.read_text())
    publish_order = publish_list[1].split() if publish_list else []
    publishable = {
        crate["package"]["name"]: crate
        for crate in crates.values()
        if crate["package"].get("publish", True) not in (False, [])
    }
    for name in sorted(publishable.keys() - set(publish_order)):
        yield f"{name} is publishable but is not in CRATES of release-npm.yml"
    for name in sorted(set(publish_order) - publishable.keys()):
        yield f"{name} is in CRATES of release-npm.yml but is not publishable"

    for crate in crates.values():
        name = crate["package"]["name"]
        if crate["package"].get("version") != {"workspace": True}:
            yield f"{name} does not have version.workspace = true"
        for table, dependency, spec in dependency_entries(crate):
            dependency = aliases.get(dependency, dependency)
            if dependency not in directories:
                continue
            if spec.get("workspace") is True:
                earlier = publish_order[: publish_order.index(name)] if name in publish_order else None
                if earlier is not None and dependency not in earlier:
                    yield f"CRATES of release-npm.yml must list {dependency} before {name}"
            elif table != "dev-dependencies" or "path" not in spec or "version" in spec:
                # Cargo removes a dev-dependency that has only a path from the
                # published manifest.
                yield f"{name} {table} must inherit {dependency} from the workspace"


def check_npm(version):
    npm = load_npm()
    for label, document, key, expected in npm_places(npm, version):
        if document.get(key) != expected:
            yield f"{label} is {document.get(key)}"

    manifest = npm[NAPI / "package.json"]
    locked = npm[NAPI / "package-lock.json"]["packages"][""]["optionalDependencies"]
    for name in sorted(locked.keys() - manifest["optionalDependencies"].keys()):
        yield f"package-lock.json optional dependency {name} is absent from package.json"

    # `napi pre-publish` rejects a WASI platform package whose emnapi versions
    # differ from the root package. It runs after the crates.io publish.
    expected = manifest.get("devDependencies", {}) | manifest.get("dependencies", {})
    for path in sorted(NAPI.glob("npm/*/package.json")):
        for name, pin in npm[path].get("dependencies", {}).items():
            if (name == "emnapi" or name.startswith("@emnapi/")) and pin != expected.get(name):
                yield f"{path.relative_to(NAPI)} has {name} {pin}, not {expected.get(name)}"


def check_text(version):
    for crate in read_toml(ROOT / "Cargo.lock")["package"]:
        if crate["name"].startswith("oxc_coverage_") and crate["version"] != version:
            yield f"Cargo.lock has {crate['name']} {crate['version']}"
    for path in readmes():
        for prefix, found in re.findall(SUITE_REQUIREMENT, path.read_text()):
            if found != readme_requirement(version):
                yield f"{path.relative_to(ROOT)} shows {prefix}{found}\""


def check(tag):
    workspace = read_toml(ROOT / "Cargo.toml")["workspace"]
    version = workspace["package"].get("version")
    if version is None:
        sys.exit("version check FAILED: the root Cargo.toml has no [workspace.package] version")

    failures = [*check_crates(workspace, version), *check_npm(version), *check_text(version)]
    if tag is not None and tag != f"v{version}":
        failures.append(f"the release tag is {tag}")
    if failures:
        lines = "".join(f"\n  {failure}" for failure in failures)
        sys.exit(f"version check FAILED: the workspace version is {version}{lines}")
    print(f"version check OK: {version}")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("set").add_argument("version")
    commands.add_parser("check").add_argument("--tag")
    arguments = parser.parse_args()

    if arguments.command == "check":
        check(arguments.tag)
        return
    if not VERSION.fullmatch(arguments.version):
        parser.error(f"not a version: {arguments.version}")
    set_version(arguments.version)
    check(None)


if __name__ == "__main__":
    main()
