#!/usr/bin/env python3
"""Set or check the one version of the workspace.

Usage:
  scripts/version.py set <version>
  scripts/version.py check [--tag <tag>]
  scripts/version.py unpublished <crates> [--registry <url>]

`[workspace.package] version` in the root Cargo.toml is the version of every
crate and of every npm package. `set` writes a version in each place that shows
one, then runs the check. `check` fails when a place has another version, and
with `--tag` also when the tag is not `v<workspace version>`.

`unpublished` prints each crate of the list that crates.io does not have at the
workspace version. It fails when crates.io has one with another source.
"""

import argparse
import io
import json
import pathlib
import re
import sys
import tarfile
import tomllib
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAPI = ROOT / "crates/oxc_coverage_instrument_napi"
RELEASE_WORKFLOW = ROOT / ".github/workflows/release-npm.yml"
NPM_SCOPE = "@oxc-coverage-instrument/"
NUMBER = r"(?:0|[1-9][0-9]*)"
VERSION = rf"{NUMBER}\.{NUMBER}\.{NUMBER}"

SUITE_CRATE = r"(?:oxc|fallow)_coverage_[\w-]+"

# Each pattern captures the text before a version. The version follows it.
WORKSPACE_VERSION = r'(?m)^(\[workspace\.package\]\n(?:[^\[\n].*\n|\n)*?version = ")[^"]+'
SUITE_REQUIREMENT = rf'(?m)^({SUITE_CRATE} = (?:\{{ version = )?")([^"]+)'
LOCKED_CRATE = rf'(name = "{SUITE_CRATE}"\nversion = ")[^"]+'


def read_toml(path):
    return tomllib.loads(path.read_text())


def version_error(version):
    """Say why a release cannot have this version, or return None."""
    if re.fullmatch(VERSION, version):
        return None
    if re.fullmatch(rf"{VERSION}-.+", version):
        return f"{version} is a prerelease: the release workflow has no npm distribution tag for it"
    return f"{version} is not MAJOR.MINOR.PATCH without leading zeros"


def readmes():
    return [ROOT / "README.md", *sorted(ROOT.glob("crates/*/README.md"))]


def readme_requirement(version):
    """An install snippet shows `major.minor`."""
    return ".".join(version.split(".")[:2])


def load_npm():
    paths = [NAPI / "package.json", NAPI / "package-lock.json"]
    paths += sorted(NAPI.glob("npm/*/package.json"))
    return {path: json.loads(path.read_text()) for path in paths}


def is_platform_package(name):
    return name.startswith(NPM_SCOPE)


def npm_places(npm, version):
    """Yield (label, object, key, expected value) for each npm version."""
    manifest = npm[NAPI / "package.json"]
    lock = npm[NAPI / "package-lock.json"]
    packages = lock["packages"]
    for path, document in npm.items():
        yield f"{path.relative_to(NAPI)} version", document, "version", version
        # A lock file has its pins in the root package.
        pins = document.get("optionalDependencies", {})
        for name in filter(is_platform_package, pins):
            yield f"{path.relative_to(NAPI)} optional dependency {name}", pins, name, version
    yield "package-lock.json root package version", packages[""], "version", version
    for name in filter(is_platform_package, manifest["optionalDependencies"]):
        locked = packages.get(f"node_modules/{name}", {})
        tarball = f"{name}/-/{name.removeprefix(NPM_SCOPE)}-{version}.tgz"
        pin = f"optional dependency {name}"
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
    """Yield (table, key, spec) from each dependency table, `[target.*]` included."""
    for scope in (manifest, *manifest.get("target", {}).values()):
        for table in ("dependencies", "dev-dependencies", "build-dependencies"):
            for key, spec in scope.get(table, {}).items():
                yield table, key, spec if isinstance(spec, dict) else {"version": spec}


def load_crates():
    """Return (directory, manifest) for each crate name."""
    manifests = {path.parent: read_toml(path) for path in sorted(ROOT.glob("crates/*/Cargo.toml"))}
    return {crate["package"]["name"]: (path, crate) for path, crate in manifests.items()}


def publish_list():
    """Read each word of the folded CRATES value, up to the next key."""
    found = re.findall(r"\n( +)CRATES: >-\n((?:\1 +.*\n|\n)+)", RELEASE_WORKFLOW.read_text())
    return found[0][1].split() if len(found) == 1 else []


def check_crates(workspace, version):
    crates = load_crates()
    # A crate resolves an inherited dependency under the name of the root entry.
    aliases = {}

    for key, spec in workspace["dependencies"].items():
        spec = spec if isinstance(spec, dict) else {"version": spec}
        crate = spec.get("package", key)
        if crate not in crates:
            continue
        aliases[key] = crate
        if "path" not in spec or (ROOT / spec["path"]).resolve() != crates[crate][0]:
            yield f"[workspace.dependencies] {key} does not have the path of {crate}"
        if spec.get("version") != version:
            yield f"[workspace.dependencies] {key} has version {spec.get('version')}"

    # Cargo cannot publish a crate before the crates that it depends on.
    publish_order = publish_list()
    publishable = {
        name
        for name, (_, crate) in crates.items()
        if crate["package"].get("publish", True) not in (False, [])
    }
    for name in sorted(publishable - set(publish_order)):
        yield f"{name} is publishable but is not in CRATES of release-npm.yml"
    for name in sorted(set(publish_order) - publishable):
        yield f"{name} is in CRATES of release-npm.yml but is not publishable"

    for name, (_, crate) in crates.items():
        if crate["package"].get("version") != {"workspace": True}:
            yield f"{name} does not have version.workspace = true"
        for table, key, spec in dependency_entries(crate):
            dependency = aliases.get(key, spec.get("package", key))
            if dependency not in crates:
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
        if re.fullmatch(SUITE_CRATE, crate["name"]) and crate["version"] != version:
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

    if error := version_error(version):
        sys.exit(f"version check FAILED: {error}")

    failures = [*check_crates(workspace, version), *check_npm(version), *check_text(version)]
    if tag is not None and tag != f"v{version}":
        failures.append(f"the release tag is {tag}")
        if error := version_error(tag.removeprefix("v")):
            failures.append(error)
    if failures:
        lines = "".join(f"\n  {failure}" for failure in failures)
        sys.exit(f"version check FAILED: the workspace version is {version}{lines}")
    print(f"version check OK: {version}")


def published_requirements(manifest, shared):
    """Return the dependencies as `cargo publish` writes them in the manifest."""
    requirements = set()
    for table, key, spec in dependency_entries(manifest):
        if spec.get("workspace") is True:
            root = shared[key] if isinstance(shared[key], dict) else {"version": shared[key]}
            features = [*root.get("features", []), *spec.get("features", [])]
            spec = spec | root | {"features": features}
        if "version" in spec:
            features = frozenset(spec.get("features", []))
            defaults = spec.get("default-features", True)
            requirements.add((table, key, spec["version"], defaults, features))
    return requirements


def source_differences(archive, directory, manifest, workspace):
    """Yield each file of a published archive that is not equal to the checkout."""
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        files = {
            member.name.partition("/")[2]: tar.extractfile(member).read()
            for member in tar
            if member.isfile()
        }
    # Cargo writes these files. It keeps the manifest of the crate in the second.
    published = tomllib.loads(files.pop("Cargo.toml").decode())
    files["Cargo.toml"] = files.pop("Cargo.toml.orig")
    for generated in (".cargo_vcs_info.json", "Cargo.lock"):
        files.pop(generated, None)

    sources = {
        path.relative_to(directory).as_posix()
        for path in directory.glob("src/**/*")
        if path.is_file()
    }
    for name in sorted(files.keys() | sources):
        path = directory / name
        if name not in files or not path.is_file() or path.read_bytes() != files[name]:
            yield name

    # The manifest of a crate does not show a change of a value that it inherits.
    for key, value in manifest["package"].items():
        if value == {"workspace": True} and published["package"].get(key) != workspace["package"][key]:
            yield f"[workspace.package] {key}"
    shared = workspace["dependencies"]
    changed = published_requirements(published, {}) ^ published_requirements(manifest, shared)
    for key in sorted({key for _, key, *_ in changed}):
        yield f"[workspace.dependencies] {key}"


def unpublished(names, registry):
    workspace = read_toml(ROOT / "Cargo.toml")["workspace"]
    version = workspace["package"]["version"]
    crates = load_crates()
    absent, failures = [], []
    for name in names:
        try:
            url = f"{registry}/crates/{name}/{name}-{version}.crate"
            with urllib.request.urlopen(url, timeout=60) as response:
                archive = response.read()
        except urllib.error.HTTPError as error:
            # The static host of crates.io gives one of these for a missing file.
            if error.code not in (403, 404):
                raise
            absent.append(name)
            continue
        for difference in source_differences(archive, *crates[name], workspace):
            failures.append(f"\n  {name}: {difference}")
    if failures:
        sys.exit(
            f"crates.io has version {version} with another source. Publish from the "
            f"release commit, or use a new version.{''.join(failures)}"
        )
    print(*absent)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("set").add_argument("version")
    commands.add_parser("check").add_argument("--tag")
    registry = commands.add_parser("unpublished")
    registry.add_argument("crates", type=str.split)
    registry.add_argument("--registry", default="https://static.crates.io")
    arguments = parser.parse_args()

    if arguments.command == "check":
        check(arguments.tag)
    elif arguments.command == "unpublished":
        unpublished(arguments.crates, arguments.registry)
    else:
        if error := version_error(arguments.version):
            sys.exit(error)
        set_version(arguments.version)
        check(None)


if __name__ == "__main__":
    main()
