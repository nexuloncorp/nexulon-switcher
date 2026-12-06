"""End-to-end sandbox test for the switching engine.

Runs a built binary against a throwaway data directory so no real launcher
login is ever touched. Exercises add -> switch -> rename -> notes -> reorder ->
export/import -> batch selection -> multi-package import -> delete (to trash) -> restore.

Set NEXULON_EXE to test a specific build; it defaults to the debug binary.
"""

from __future__ import annotations

import base64
import json
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = Path(os.environ.get("NEXULON_EXE", ROOT / "target" / "debug" / "nexulon-switcher.exe"))
SANDBOX = Path(os.environ.get("TEMP", r"D:\Tmp")) / "nexulon-sandbox"
LIVE = SANDBOX / "live"
DATA = SANDBOX / "data"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def write_package(path: Path, manifest: dict, files: dict[str, bytes]) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_STORED) as archive:
        archive.writestr("nexulon.json", json.dumps(manifest))
        for name, data in files.items():
            archive.writestr(name, data)


def run(method: str, params: dict | None = None) -> dict:
    args = [str(EXE), "--dump", method]
    if params is not None:
        args.append(json.dumps(params))
    env = dict(os.environ)
    env["NEXULON_DATA_DIR"] = str(DATA)
    result = subprocess.run(args, capture_output=True, text=True, env=env, timeout=120)
    if result.returncode != 0:
        raise SystemExit(f"{method} failed ({result.returncode}): {result.stderr}")
    text = result.stdout.strip()
    if not text:
        raise SystemExit(f"{method} produced no output: {result.stderr}")
    return json.loads(text)


def expect(label: str, actual, wanted) -> None:
    if actual != wanted:
        raise SystemExit(f"FAIL {label}: expected {wanted!r}, got {actual!r}")
    print(f"ok   {label}: {actual!r}")


def main() -> None:
    if not EXE.exists():
        raise SystemExit(f"build the debug binary first: {EXE}")

    if SANDBOX.exists():
        shutil.rmtree(SANDBOX)
    DATA.mkdir(parents=True)
    LIVE.mkdir(parents=True)

    platforms = {
        "Version": "sandbox",
        "Platforms": {
            "TestApp": {
                "Identifiers": ["t"],
                "ExeLocationDefault": "",
                "ExesToEnd": [],
                "PathListToClear": ["SAME_AS_LOGIN_FILES"],
                "LoginFiles": {
                    str(LIVE / "login.dat"): "login.dat",
                    str(LIVE / "sub" / "*.cfg"): "sub",
                    str(LIVE / "id.txt"): "id.txt",
                },
                "AllFilesRequired": False,
                "UniqueIdFile": str(LIVE / "id.txt"),
                "UniqueIdMethod": "CREATE_ID_FILE",
            }
        },
    }
    write(DATA / "Platforms.json", json.dumps(platforms, indent=2))
    write(DATA / "WindowSettings.json", json.dumps({"EnabledBasicPlatforms": ["t"]}))

    def live_state() -> tuple[str, str]:
        return read(LIVE / "login.dat"), read(LIVE / "sub" / "a.cfg")

    # --- account one -----------------------------------------------------
    write(LIVE / "login.dat", "AAA")
    write(LIVE / "sub" / "a.cfg", "A1")
    write(LIVE / "id.txt", "IDTEST01")
    expect("add first", run("add", {"platform": "TestApp", "name": "First"})["name"], "First")
    expect("stored login", read(DATA / "LoginCache/TestApp/First/login.dat"), "AAA")
    expect("stored glob", read(DATA / "LoginCache/TestApp/First/sub/a.cfg"), "A1")

    # --- account two -----------------------------------------------------
    write(LIVE / "login.dat", "BBB")
    write(LIVE / "sub" / "a.cfg", "B1")
    write(LIVE / "id.txt", "IDTEST02")
    expect("add second", run("add", {"platform": "TestApp", "name": "Second"})["name"], "Second")

    listing = run("accounts", {"platform": "TestApp"})
    expect("account count", len(listing["accounts"]), 2)
    expect("current is second", listing["current"]["name"], "Second")

    # --- switch back to first --------------------------------------------
    result = run("switch", {"platform": "TestApp", "account": "First", "clear": True, "start": False})
    expect("switch account", result["account"], "First")
    expect("switch id", result["id"], "IDTEST01")
    expect("live restored", live_state(), ("AAA", "A1"))
    expect("current after switch", run("accounts", {"platform": "TestApp"})["current"]["name"], "First")

    # --- rename / notes --------------------------------------------------
    expect(
        "rename",
        run("rename", {"platform": "TestApp", "account": "First", "new_name": "Renamed"})["name"],
        "Renamed",
    )
    run("notes", {"platform": "TestApp", "account": "Renamed", "notes": "hello"})
    renamed = [a for a in run("accounts", {"platform": "TestApp"})["accounts"] if a["name"] == "Renamed"]
    expect("notes stored", renamed[0]["notes"], "hello")
    expect("renamed id", renamed[0]["id"], "IDTEST01")

    # --- artwork (avatar + cover) ----------------------------------------
    picture = SANDBOX / "picture.png"
    picture.write_bytes(
        base64.b64decode(
            "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAIAQMAAAD+wSzIAAAABlBMVEX///+/v7+jQ3Y5"
            "AAAADklEQVQI12P4AIX8EAgALgAD/aNpbtEAAAAASUVORK5CYII="
        )
    )
    painted = run(
        "artwork_set",
        {"platform": "TestApp", "account": "Second", "kind": "avatar", "path": str(picture)},
    )
    expect("avatar data uri", painted["avatar"].startswith("data:image/png;base64,"), True)
    painted = run(
        "artwork_set",
        {"platform": "TestApp", "account": "Second", "kind": "cover", "path": str(picture)},
    )
    expect("cover data uri", painted["cover"].startswith("data:image/png;base64,"), True)

    # Artwork is keyed by name, so a rename must carry it across.
    run("rename", {"platform": "TestApp", "account": "Second", "new_name": "Third"})
    moved = [a for a in run("accounts", {"platform": "TestApp"})["accounts"] if a["name"] == "Third"]
    expect("artwork survives rename", bool(moved[0]["avatar"]) and bool(moved[0]["cover"]), True)
    index = json.loads(read(DATA / "Artwork/TestApp/index.json"))
    expect("artwork re-keyed", sorted(index), ["Third"])

    run("artwork_clear", {"platform": "TestApp", "account": "Third", "kind": "cover"})
    cleared = [a for a in run("accounts", {"platform": "TestApp"})["accounts"] if a["name"] == "Third"]
    expect("cover cleared", cleared[0]["cover"], None)
    expect("avatar kept", bool(cleared[0]["avatar"]), True)

    # --- custom order ----------------------------------------------------
    run("reorder", {"platform": "TestApp", "names": ["Third", "Renamed"]})
    ordered = [a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]]
    expect("custom order", ordered, ["Third", "Renamed"])
    run("reorder", {"platform": "TestApp", "names": ["Renamed", "Third"]})
    ordered = [a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]]
    expect("custom order restored", ordered, ["Renamed", "Third"])

    # Renaming must keep the custom slot instead of dropping the account last.
    run("rename", {"platform": "TestApp", "account": "Renamed", "new_name": "Renamed Slot"})
    ordered = [a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]]
    expect("rename keeps custom slot", ordered, ["Renamed Slot", "Third"])
    run("rename", {"platform": "TestApp", "account": "Renamed Slot", "new_name": "Renamed"})

    # --- session packages ------------------------------------------------
    single_package = SANDBOX / "third.nexulon"
    exported = run(
        "session_export",
        {"platform": "TestApp", "account": "Third", "path": str(single_package)},
    )
    expect("single export scope", exported["scope"], "account")
    expect("single export accounts", exported["accounts"], 1)
    expect("single package exists", single_package.is_file(), True)
    with zipfile.ZipFile(single_package) as archive:
        expect("package is a valid ZIP", archive.testzip(), None)
        expect("package has a manifest", "nexulon.json" in archive.namelist(), True)

    inspected = run("session_inspect", {"path": str(single_package)})
    expect("inspect single account", inspected["accounts"], 1)
    expect("inspect platform", inspected["platforms"][0]["name"], "TestApp")

    imported = run("session_import", {"path": str(single_package), "replace": False})
    expect("single import count", imported["accounts"], 1)
    expect("single import renamed", imported["imported"][0]["account"], "Third (imported)")
    imported_accounts = run("accounts", {"platform": "TestApp"})["accounts"]
    imported_third = [a for a in imported_accounts if a["name"] == "Third (imported)"][0]
    expect("single import carried avatar", bool(imported_third["avatar"]), True)
    run("delete", {"platform": "TestApp", "account": "Third (imported)"})

    platform_package = SANDBOX / "platform.nexulon"
    exported = run(
        "session_export",
        {"platform": "TestApp", "path": str(platform_package)},
    )
    expect("platform export scope", exported["scope"], "platform")
    expect("platform export accounts", exported["accounts"], 2)
    inspected = run("session_inspect", {"path": str(platform_package)})
    expect("inspect platform accounts", sorted(inspected["platforms"][0]["accounts"]), ["Renamed", "Third"])
    expect("inspect reports conflicts", inspected["platforms"][0]["conflicts"], 2)
    expect(
        "inspect names existing accounts",
        sorted(inspected["platforms"][0]["conflictNames"]),
        ["Renamed", "Third"],
    )

    imported = run("session_import", {"path": str(platform_package), "replace": True})
    expect("replace import count", imported["accounts"], 2)
    expect("replace saved a safety backup", Path(imported["backup"]).is_file(), True)
    safety = run("session_inspect", {"path": imported["backup"]})
    expect("safety backup scope", safety["scope"], "safety")
    expect("safety backup accounts", safety["accounts"], 2)
    replaced = run("accounts", {"platform": "TestApp"})["accounts"]
    expect("replace kept custom order", [a["name"] for a in replaced], ["Renamed", "Third"])
    expect("replace kept both accounts", sorted(a["name"] for a in replaced), ["Renamed", "Third"])
    expect("replace restored notes", [a["notes"] for a in replaced if a["name"] == "Renamed"][0], "hello")
    expect("replace restored avatar", bool([a for a in replaced if a["name"] == "Third"][0]["avatar"]), True)

    # --- batch selection export ------------------------------------------
    selection_package = SANDBOX / "selection.nexulon"
    exported = run(
        "session_export",
        {
            "platform": "TestApp",
            "accounts": ["Third", "Renamed"],
            "path": str(selection_package),
        },
    )
    expect("selection export scope", exported["scope"], "selection")
    expect("selection export accounts", exported["accounts"], 2)
    expect("selection package exists", selection_package.is_file(), True)

    one_selection = SANDBOX / "one-selection.nexulon"
    exported = run(
        "session_export",
        {"platform": "TestApp", "accounts": ["Third"], "path": str(one_selection)},
    )
    expect("one selected export scope", exported["scope"], "account")
    expect("one selected export accounts", exported["accounts"], 1)

    # --- multi-package import --------------------------------------------
    batch_one = SANDBOX / "batch-one.nexulon"
    batch_two = SANDBOX / "batch-two.nexulon"
    for path, name, payload in (
        (batch_one, "Batch One", b"BATCH-ONE"),
        (batch_two, "Batch Two", b"BATCH-TWO"),
    ):
        write_package(
            path,
            {
                "format": "nexulon-sessions",
                "version": 1,
                "createdAt": 0,
                "scope": "account",
                "platforms": [
                    {
                        "name": "TestApp",
                        "accounts": [{"name": name, "id": "", "notes": "", "artwork": {}}],
                    }
                ],
            },
            {"files/0/0/login.dat": payload},
        )

    inspected = run("session_inspect", {"paths": [str(batch_one), str(batch_two)]})
    expect("batch inspect accounts", inspected["accounts"], 2)
    expect("batch inspect merges platforms", len(inspected["platforms"]), 1)
    expect(
        "batch inspect merges names",
        sorted(inspected["platforms"][0]["accounts"]),
        ["Batch One", "Batch Two"],
    )
    expect("batch inspect paths", len(inspected["paths"]), 2)
    expect("batch inspect errors", len(inspected["errors"]), 0)

    imported = run(
        "session_import",
        {"paths": [str(batch_one), str(batch_two)], "replace": False},
    )
    expect("batch import accounts", imported["accounts"], 2)
    expect("batch import packages", imported["packages"], 2)
    expect("batch import backups", imported["backups"], [])
    expect(
        "batch import both names",
        sorted(a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]),
        ["Batch One", "Batch Two", "Renamed", "Third"],
    )
    expect(
        "batch import carried files",
        read(DATA / "LoginCache/TestApp/Batch One/login.dat"),
        "BATCH-ONE",
    )
    for name in ("Batch One", "Batch Two"):
        run("delete", {"platform": "TestApp", "account": name})

    # A damaged package must not replace (and lose) the existing account.
    damaged = SANDBOX / "damaged.nexulon"
    write_package(
        damaged,
        {
            "format": "nexulon-sessions",
            "version": 1,
            "createdAt": 0,
            "scope": "account",
            "platforms": [
                {
                    "name": "TestApp",
                    "accounts": [
                        {"name": "Renamed", "id": "IDTEST01", "notes": "damaged", "artwork": {}}
                    ],
                }
            ],
        },
        {"files/0/0/login.dat": b"BROKEN-SESSION"},
    )
    raw = bytearray(damaged.read_bytes())
    index = raw.find(b"BROKEN-SESSION")
    if index < 0:
        raise SystemExit("damaged package fixture was not written")
    raw[index] ^= 0xFF
    damaged.write_bytes(raw)
    result = run("session_import", {"path": str(damaged), "replace": True})
    expect("damaged import count", result["accounts"], 0)
    expect("damaged import reported", len(result["errors"]) >= 1, True)
    after = run("accounts", {"platform": "TestApp"})["accounts"]
    expect("damaged import kept account", sorted(a["name"] for a in after), ["Renamed", "Third"])
    expect("damaged import kept notes", [a["notes"] for a in after if a["name"] == "Renamed"][0], "hello")

    # Invalid or hidden names are skipped instead of creating invisible folders.
    bad_name = SANDBOX / "badname.nexulon"
    write_package(
        bad_name,
        {
            "format": "nexulon-sessions",
            "version": 1,
            "createdAt": 0,
            "scope": "account",
            "platforms": [
                {
                    "name": "TestApp",
                    "accounts": [
                        {"name": ".hidden", "id": "BADID", "notes": "", "artwork": {}}
                    ],
                }
            ],
        },
        {"files/0/0/login.dat": b"BAD"},
    )
    result = run("session_import", {"path": str(bad_name), "replace": False})
    expect("invalid name import count", result["accounts"], 0)
    expect("invalid name skipped", len(result["skipped"]), 1)
    expect("invalid name reason", "not valid" in result["skipped"][0]["reason"], True)
    expect("invalid name not created", (DATA / "LoginCache/TestApp/.hidden").exists(), False)

    # --- delete to trash, then restore -----------------------------------
    trashed = run("delete", {"platform": "TestApp", "account": "Renamed"})
    expect("delete returns a trash token", bool(trashed.get("trash")), True)
    expect(
        "trashed folder exists",
        (DATA / "LoginCache/TestApp/.trash" / trashed["trash"]).is_dir(),
        True,
    )
    remaining = run("accounts", {"platform": "TestApp"})["accounts"]
    expect("remaining accounts", [a["name"] for a in remaining], ["Third"])

    run("restore", {"platform": "TestApp", "account": "Renamed", "trash": trashed["trash"]})
    restored_list = [a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]]
    expect("restore keeps custom slot", restored_list, ["Renamed", "Third"])
    restored = sorted(restored_list)
    expect("restored accounts", restored, ["Renamed", "Third"])
    expect(
        "restored id mapping",
        [a["id"] for a in run("accounts", {"platform": "TestApp"})["accounts"] if a["name"] == "Renamed"][0],
        "IDTEST01",
    )

    # A package with two names that collide on Windows must keep both, even in
    # replace mode, instead of letting the second overwrite the first.
    dupes = SANDBOX / "dupes.nexulon"
    write_package(
        dupes,
        {
            "format": "nexulon-sessions",
            "version": 1,
            "createdAt": 0,
            "scope": "account",
            "platforms": [
                {
                    "name": "TestApp",
                    "accounts": [
                        {"name": "Dupe", "id": "", "notes": "", "artwork": {}},
                        {"name": "dupe", "id": "", "notes": "", "artwork": {}},
                    ],
                }
            ],
        },
        {
            "files/0/0/login.dat": b"DUPE-ONE",
            "files/0/1/login.dat": b"DUPE-TWO",
        },
    )
    result = run("session_import", {"path": str(dupes), "replace": True})
    expect("duplicate import count", result["accounts"], 2)
    dupe_names = sorted(a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"])
    expect("duplicate import kept both", dupe_names, ["Dupe", "Renamed", "Third", "dupe (imported)"])
    for name in ("Dupe", "dupe (imported)"):
        run("delete", {"platform": "TestApp", "account": name})

    # Replacing several accounts must preserve their live roster positions even
    # when the package lists them in a different order. The old slot lookup
    # restored them in package order and could shuffle the untouched tail.
    for extra in ("Alpha", "Omega"):
        write(DATA / "LoginCache/TestApp" / extra / "login.dat", extra)
    run("reorder", {"platform": "TestApp", "names": ["Renamed", "Third", "Alpha", "Omega"]})
    reverse = SANDBOX / "reverse.nexulon"
    write_package(
        reverse,
        {
            "format": "nexulon-sessions",
            "version": 1,
            "createdAt": 0,
            "scope": "account",
            "platforms": [
                {
                    "name": "TestApp",
                    "accounts": [
                        {"name": "Alpha", "id": "", "notes": "", "artwork": {}},
                        {"name": "Third", "id": "", "notes": "", "artwork": {}},
                    ],
                }
            ],
        },
        {
            "files/0/0/login.dat": b"ALPHA",
            "files/0/1/login.dat": b"THIRD",
        },
    )
    result = run("session_import", {"path": str(reverse), "replace": True})
    expect("reverse replace count", result["accounts"], 2)
    expect(
        "reverse replace kept slots",
        [a["name"] for a in run("accounts", {"platform": "TestApp"})["accounts"]],
        ["Renamed", "Third", "Alpha", "Omega"],
    )
    for extra in ("Alpha", "Omega"):
        run("delete", {"platform": "TestApp", "account": extra})

    # --- scheduled backups ----------------------------------------------
    backup_dir = SANDBOX / "scheduled"
    run(
        "prefs",
        {
            "backupEnabled": True,
            "backupFolder": str(backup_dir),
            "backupIntervalDays": 1,
            "backupKeep": 3,
        },
    )
    manual = run("backup_now")
    expect("manual backup ran", manual["ran"], True)
    expect("manual backup accounts", manual["accounts"], 2)
    expect("manual backup exists", Path(manual["path"]).is_file(), True)
    expect("manual backup named", len(sorted(backup_dir.glob("Nexulon backup *.nexulon"))), 1)
    checked = run("backup_check")
    expect("backup not due again", checked["ran"], False)
    expect("backup remembers last run", checked["last"] > 0, True)

    # --- inventory -------------------------------------------------------
    boot = run("bootstrap")
    by_name = {p["name"]: p for p in boot["platforms"]}
    expect("bootstrap has test app", "TestApp" in by_name, True)
    expect("bootstrap account names", sorted(by_name["TestApp"]["accountNames"]), ["Renamed", "Third"])
    expect("bootstrap merged the platform pack", len(boot["platforms"]) >= 28, True)
    expect("bootstrap version", boot["version"], "1.0.0")
    expect("bootstrap data root", Path(boot["dataRoot"]), DATA)
    expect("autostart reports a boolean", isinstance(run("autostart")["enabled"], bool), True)

    enabled = json.loads(read(DATA / "WindowSettings.json"))["EnabledBasicPlatforms"]
    expect("enabled keeps the test id", "t" in enabled, True)
    expect("enabled gained the new platforms", "s" in enabled and "cc" in enabled, True)

    print("\nALL SANDBOX CHECKS PASSED")
    shutil.rmtree(SANDBOX, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
