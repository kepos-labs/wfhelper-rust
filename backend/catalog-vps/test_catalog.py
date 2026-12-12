import gzip
import hashlib
import json
import os
import subprocess
import tempfile
import threading
import unittest
from http.client import HTTPConnection
from pathlib import Path
from unittest.mock import patch

import catalog


class CatalogTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = patch.object(catalog, "ROOT", Path(directory.name))
        root.start()
        self.addCleanup(root.stop)

    def test_bad_refresh_keeps_the_last_download_and_etag(self):
        server = catalog.ThreadingHTTPServer(("127.0.0.1", 0), catalog.Handler)
        self.addCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.shutdown)

        def request(path="/v1/catalog", **headers):
            connection = HTTPConnection(*server.server_address, timeout=3)
            try:
                connection.request("GET", path, headers=headers)
                response = connection.getresponse()
                return response.status, response.headers, response.read()
            finally:
                connection.close()

        self.assertEqual(request()[0], 503)
        data = {"pep": "0.6.1", "wfcd": "1.2.3", "label": "Schéma"}
        with patch.object(catalog, "validate"):
            catalog.publish(data)
        status, headers, body = request(**{"Accept-Encoding": "gzip"})
        self.assertEqual(status, 200)
        raw = gzip.decompress(body)
        self.assertEqual(json.loads(raw), data)
        tag = '"' + hashlib.sha256(raw).hexdigest() + '"'
        self.assertEqual(headers["ETag"], tag)
        with self.assertRaises(ValueError):
            catalog.publish({"schema": 1, "languages": {}})
        self.assertEqual(request()[2], raw)
        status, headers, body = request(**{"If-None-Match": tag})
        self.assertEqual((status, headers["ETag"], body), (304, tag, b""))
        for path in ("/v1/snapshot", "/v1/catalog?x=1", "/state/current"):
            self.assertEqual(request(path)[0], 404)

    @patch.object(catalog, "validate")
    @patch.object(catalog.audit, "compare", return_value=dict(changes=[], warnings=[], errors=[]))
    @patch.object(catalog, "metadata", return_value={"version": "1.0.0"})
    @patch.object(catalog.bounties, "fetch_drops", side_effect=OSError)
    @patch.dict(os.environ)
    def test_rotation_changes_etag_even_when_sources_are_unchanged(self, *_):
        def select_key(name):
            path = catalog.ROOT / name
            subprocess.run([catalog.signing.openssl(), "genpkey", "-algorithm", "Ed25519",
                            "-out", path], check=True)
            os.environ.update(CATALOG_KEY=str(path), CATALOG_KEY_ID=name)

        select_key("qa-old")
        catalog.publish(dict(generator=catalog.GENERATOR, generated_at=1800000000,
                             pep="1.0.0", wfcd="1.0.0", varzia=list(range(110)),
                             syndicates=list(catalog.syndicates.POOLS),
                             bounties=dict(stages=dict(a=[], oracleNodes=[]), objectives=list(range(130))),
                             recipes=[], relics=[], components=[], items=[], languages={}))
        pointer = catalog.ROOT / "current"
        old = pointer.read_text()
        catalog.refresh()
        self.assertEqual(pointer.read_text(), old)
        select_key("qa-next")
        with patch.object(catalog.time, "time", return_value=1800000000):
            catalog.refresh()
        new = pointer.read_text()
        self.assertNotEqual(new, old)
        header = (catalog.ROOT / (new + ".sig")).read_text()
        self.assertTrue(header.startswith(f"wfhelper-catalog-v1:qa-next:1800000001:{catalog.GENERATOR}:{new}:"))

    def test_regression_in_one_dictionary_stops_publication(self):
        data = dict(schema=1, languages={code: dict.fromkeys(range(3000), "name")
                                        for code in catalog.LANGS},
                    items=range(6500), recipes=range(1800), relics=range(3000), components=range(500))
        for names in data["languages"].values():
            names["/Lotus/Language/Items/BlueprintAndItem"] = "|ITEM| Blueprint"
        previous = dict(data, languages=dict(data["languages"], fr=range(5000)))
        with self.assertRaisesRegex(ValueError, "translation regression"):
            catalog.validate(data, previous)
