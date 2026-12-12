"""Ed25519 manifest for the uncompressed wire representation of a catalogue.

The header contains the signed ASCII bytes, a colon and the lowercase signature.
Only the publisher needs the private key. Serve the result alongside the immutable
gzip file, tied to the same digest, never by running OpenSSL on a GET request.
"""

import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


def openssl():
    if os.name == "nt":
        binary = Path(os.environ["ProgramFiles"]) / "Git/usr/bin/openssl.exe"
        if binary.is_file():
            return str(binary)
    binary = shutil.which("openssl")
    if not binary:
        raise RuntimeError("OpenSSL 3 required for catalog signing")
    return binary


def _invoke(*args):
    try:
        result = subprocess.run([openssl(), *args], stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=15, check=True)
    except (OSError, subprocess.SubprocessError):
        raise RuntimeError("catalog signing failed") from None
    return result.stdout


def sign(data, digest, key_path, key_id):
    """Sign the SHA-256 hex digest of the *exact bytes* used for the ETag."""
    stamp, generator = data["generated_at"], data["generator"]
    if not (isinstance(key_id, str) and re.fullmatch(r"[a-z0-9_-]{1,32}", key_id)
            and isinstance(digest, str) and re.fullmatch(r"[0-9a-f]{64}", digest)
            and type(stamp) is int and 0 < stamp <= 253402300799
            and type(generator) is int and 0 < generator < 2**64):
        raise ValueError("invalid catalog manifest")
    manifest = f"wfhelper-catalog-v1:{key_id}:{stamp}:{generator}:{digest}"
    key = Path(key_path).resolve()
    # RFC 8410 SubjectPublicKeyInfo for Ed25519, followed by 32 public bytes.
    public = _invoke("pkey", "-in", key, "-pubout", "-outform", "DER")
    if len(public) != 44 or public[:12] != bytes.fromhex("302a300506032b6570032100"):
        raise ValueError("catalog key must be Ed25519")
    # OpenSSL one-shot signing needs a seekable input with a known length.
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "manifest"
        source.write_bytes(manifest.encode("ascii"))
        signature = _invoke("pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", source)
    if len(signature) != 64:
        raise RuntimeError("invalid Ed25519 signature length")
    return manifest + ":" + signature.hex()
