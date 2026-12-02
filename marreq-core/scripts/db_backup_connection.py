#!/usr/bin/env python3
"""Run pg_dump with connection settings in the child environment."""
import ctypes
import ctypes.util
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from urllib.parse import parse_qsl, unquote, urlsplit


class ConnectionError(Exception):
    pass


class Option(ctypes.Structure):
    _fields_ = [
        ("keyword", ctypes.c_char_p), ("envvar", ctypes.c_char_p),
        ("compiled", ctypes.c_char_p), ("value", ctypes.c_char_p),
        ("label", ctypes.c_char_p), ("display", ctypes.c_char_p),
        ("size", ctypes.c_int),
    ]


def native_environment(connection: str) -> dict[str, str]:
    if not connection.startswith(("postgres://", "postgresql://")) and "=" not in connection:
        return {"PGDATABASE": connection}

    library = ctypes.util.find_library("pq")
    if not library:
        raise ConnectionError("libpq is required to interpret PostgreSQL connection settings")
    pq = ctypes.CDLL(library)
    pq.PQconninfoParse.argtypes = [ctypes.c_char_p, ctypes.POINTER(ctypes.c_void_p)]
    pq.PQconninfoParse.restype = ctypes.POINTER(Option)
    pq.PQconninfoFree.argtypes = [ctypes.POINTER(Option)]
    pq.PQfreemem.argtypes = [ctypes.c_void_p]
    error = ctypes.c_void_p()
    options = pq.PQconninfoParse(os.fsencode(connection), ctypes.byref(error))
    if error.value:
        pq.PQfreemem(error)
    if not options:
        raise ConnectionError("invalid PostgreSQL connection settings")

    env = {}
    try:
        index = 0
        while options[index].keyword:
            option = options[index]
            if option.value is not None:
                if not option.envvar:
                    raise ConnectionError("use a libpq service file for connection options without environment equivalents")
                env[os.fsdecode(option.envvar)] = os.fsdecode(option.value)
            index += 1
    finally:
        pq.PQconninfoFree(options)
    return env


def docker_environment(connection: str) -> dict[str, str]:
    # Docker mode always connects inside the chosen Compose db container.
    if connection.startswith(("postgres://", "postgresql://")):
        if any(ord(char) < 32 or ord(char) == 127 for char in connection) or re.search(
            r"%(?![0-9A-Fa-f]{2})", connection
        ):
            raise ConnectionError("invalid PostgreSQL URI")
        uri = urlsplit(connection)
        # libpq treats a literal plus as a plus, unlike HTML form parsing.
        values = dict(parse_qsl(uri.query.replace("+", "%2B"), keep_blank_values=True,
                                strict_parsing=True, errors="strict"))
        database = values.get("dbname", unquote(uri.path.removeprefix("/"), errors="strict"))
        user = values.get("user", unquote(uri.username or "", errors="strict"))
        password = values.get("password")
        if password is None and uri.password is not None:
            password = unquote(uri.password, errors="strict")
    else:
        if "=" in connection:
            raise ConnectionError("Docker mode expects a PostgreSQL URI or a database name")
        database, user, password = connection, "", None

    env = {"PGDATABASE": database or os.environ.get("PGDATABASE", "marreq"),
           "PGUSER": user or os.environ.get("PGUSER", "rust")}
    if password is not None or "PGPASSWORD" in os.environ:
        env["PGPASSWORD"] = password if password is not None else os.environ["PGPASSWORD"]
    return env


def dump(mode: str, compose_file: Path) -> None:
    compose = None
    if mode != "bare-metal":
        if shutil.which("docker") and subprocess.run(
            ["docker", "compose", "version"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        ).returncode == 0:
            compose = ["docker", "compose"]
        elif shutil.which("docker-compose"):
            compose = ["docker-compose"]
    if mode == "docker" and compose is None:
        raise ConnectionError("Docker Compose is unavailable")

    connection = os.environ.get("DATABASE_URL") or "postgres://rust:rust@127.0.0.1:5433/marreq"
    env = os.environ.copy()
    env.pop("DATABASE_URL", None)
    pg_dump = ["pg_dump", "--no-password"]
    if compose is None:
        overrides = native_environment(connection)
        if "PGSERVICE" in overrides and len(overrides) != 1:
            raise ConnectionError("put service overrides in the libpq service file")
        if overrides and "PGSERVICE" not in overrides:
            env.pop("PGSERVICE", None)
        env.update(overrides)
        command = pg_dump + ["--no-owner", "--no-privileges"]
    else:
        variables = docker_environment(connection)
        # Compose may expand DATABASE_URL while finding the container. Only the
        # specific local libpq variables go into the container's dump process.
        found = subprocess.run(
            [*compose, "-f", str(compose_file), "ps", "-q", "db"],
            cwd=compose_file.parent.parent, capture_output=True, text=True,
        )
        containers = found.stdout.strip().splitlines()
        if found.returncode or len(containers) != 1 or not containers[0].isalnum():
            raise ConnectionError("could not identify a single running Compose db container")
        env.update(variables)
        command = ["docker", "exec"]
        for name in variables:
            command.extend(["--env", name])
        command.extend([containers[0], *pg_dump])

    # libpq diagnostics can include URI content or server-supplied text.
    result = subprocess.run(command, env=env, stderr=subprocess.DEVNULL)
    if result.returncode:
        raise ConnectionError(f"pg_dump failed (exit {result.returncode}); check the database and authentication")


if __name__ == "__main__":
    try:
        mode = os.environ.get("MARREQ_DB_BACKUP_MODE", "auto")
        if mode not in ("auto", "docker", "bare-metal"):
            raise ConnectionError("MARREQ_DB_BACKUP_MODE must be auto, docker or bare-metal")
        dump(mode, Path(sys.argv[1]))
    except ConnectionError as error:
        print(f"Database backup: {error}", file=sys.stderr)
        sys.exit(1)
    except (OSError, ValueError):
        print("Database backup: unable to start or configure pg_dump", file=sys.stderr)
        sys.exit(1)
