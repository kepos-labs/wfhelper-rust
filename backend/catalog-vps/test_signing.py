import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest

from signing import openssl, sign


class SignedCatalog(unittest.TestCase):
    def test_wire_format_and_rejection_of_tampered_fields(self):
        with tempfile.TemporaryDirectory() as work:
            private, public, message, signature = (
                Path(work) / name for name in ("test.pem", "test.pub", "message", "signature")
            )
            subprocess.run([openssl(), "genpkey", "-algorithm", "Ed25519", "-out", private], check=True)
            subprocess.run([openssl(), "pkey", "-in", private, "-pubout", "-out", public], check=True)
            digest = hashlib.sha256('{"item":"schéma"}'.encode()).hexdigest()
            data = {"generated_at": 1800000000, "generator": 4}
            header = sign(data, digest, private, "qa-1")
            prefix, hex_signature = header.rsplit(":", 1)
            self.assertEqual(prefix, f"wfhelper-catalog-v1:qa-1:1800000000:4:{digest}")
            self.assertRegex(hex_signature, r"^[0-9a-f]{128}$")
            signature.write_bytes(bytes.fromhex(hex_signature))

            def verify(text):
                message.write_bytes(text.encode("ascii"))
                result = subprocess.run([openssl(), "pkeyutl", "-verify", "-rawin", "-pubin",
                                         "-inkey", public, "-in", message, "-sigfile", signature],
                                        capture_output=True)
                return result.returncode == 0

            self.assertTrue(verify(prefix))
            for field in ("v1", "qa-1", "1800000000", ":4:", digest):
                with self.subTest(field=field):
                    self.assertFalse(verify(prefix.replace(field, field + "1")))
            self.assertFalse(verify(prefix + "\n"))

    def test_malformed_headers_are_rejected_before_key_access(self):
        data = {"generated_at": 1800000000, "generator": 4}
        digest = "a" * 64
        for fields, hash_text, key_id in [
            (data, digest, "test\r\nX-Other"),
            (data, digest, "test:id"),
            (data, digest.upper(), "test"),
            (dict(data, generator=True), digest, "test"),
            (dict(data, generated_at=1800000000000), digest, "test"),
        ]:
            with self.assertRaises(ValueError):
                sign(fields, hash_text, "absent.pem", key_id)
