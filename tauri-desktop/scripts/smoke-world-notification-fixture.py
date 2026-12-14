"""Loopback HTTPS fixture for installed World and Codex tests."""

import datetime
import http.server
import json
from pathlib import Path
import ssl
import sys


class WorldFixture(http.server.BaseHTTPRequestHandler):
    def do_CONNECT(self):
        if self.path not in ("api.warframestat.us:443", "api.warframe.com:443", "drops.warframestat.us:443"):
            self.send_error(403)
            return
        self.authority = self.path
        if self.authority == "api.warframe.com:443":
            print("Codex fixture: HTTPS tunnel opened.", flush=True)
        self.send_response_only(200, "Connection established")
        self.end_headers()
        plain_reader, plain_writer = self.rfile, self.wfile
        with self.server.tls.wrap_socket(self.connection, server_side=True) as tunnel:
            # One request per tunnel. No traffic is forwarded beyond this fixture.
            with tunnel.makefile("rb") as reader, tunnel.makefile("wb", buffering=0) as writer:
                self.rfile, self.wfile = reader, writer
                try:
                    self.handle_one_request()
                finally:
                    self.rfile, self.wfile = plain_reader, plain_writer

    def do_GET(self):
        authority = getattr(self, "authority", None)
        if authority == "drops.warframestat.us:443" and self.path == "/data/all.json":
            self.send_json({"missionRewards": {"Earth": {
                "Baro CI Rubedo": {"gameMode": "Survival", "rewards": [{"itemName": "Rubedo", "chance": 25}]},
                "Baro CI Rubico": {"gameMode": "Survival", "rewards": [{"itemName": "Rubico", "chance": 45}]},
            }}})
            return
        if authority == "api.warframe.com:443":
            world_mode = self.server.darvo_mode
            if self.path == "/cdn/worldState.php" and world_mode.exists():
                mode = world_mode.read_text(encoding="ascii").strip()
                if mode == "unavailable":
                    self.send_error(503)
                    return
                if mode in ("braton", "trinity"):
                    self.send_json(raw_darvo_world(mode))
                    return
            # Only the synthetic profile used by the installed-app test is available.
            if self.path != "/cdn/getProfileViewingData.php?playerId=0123456789abcdef01234567":
                print("Codex fixture: unexpected request.", flush=True)
                self.send_error(404)
                return
            print("Codex fixture: serving synthetic scans.", flush=True)
            self.send_json({"Stats": {"Scans": [
                {"type": "/Lotus/Types/Enemies/Corpus/Narmer/Avatars/PNWNarmerMeleeSpacemanAvatar", "scans": 11},
                {"type": "/Lotus/Types/Enemies/Corpus/Narmer/Avatars/PNWNarmerMeleeSpacemanAvatarLeader", "scans": 2},
            ]}})
            return
        if authority != "api.warframestat.us:443" or self.path != "/pc":
            self.send_error(404)
            return
        if self.server.darvo_mode.exists():
            self.send_error(503)
            return
        payload = self.server.payload.copy()
        now = datetime.datetime.now(datetime.timezone.utc)
        if self.server.cycle_switch.exists():
            payload["timestamp"] = now.isoformat()
            payload["cetusCycle"] = {
                "activation": (now - datetime.timedelta(seconds=1)).isoformat(),
                "expiry": self.server.night_end.isoformat(),
                "isDay": False,
            }
        if self.server.vendor_boundary.exists():
            boundary_ms = int(self.server.vendor_boundary.read_text(encoding="ascii"))
            boundary = datetime.datetime.fromtimestamp(boundary_ms / 1000, datetime.timezone.utc)
            payload.update(vendor_snapshot(self.server.location, boundary, now, self.server.vendor_switch.exists()))
        self.send_json(payload)

    def log_request(self, code="-", size="-"):
        if getattr(self, "authority", None) == "api.warframestat.us:443" and self.path == "/pc":
            super().log_request(code, size)

    def send_json(self, payload):
        body = json.dumps(payload).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)


def vendor_snapshot(location, boundary, now, switched):
    def window(start, end):
        return {"activation": start.isoformat(), "expiry": end.isoformat()}

    return {
        "timestamp": now.isoformat(),
        "voidTrader": {
            **window(boundary, boundary + datetime.timedelta(hours=1)),
            "character": "Baro Ki'Teer", "location": location + "-arrival", "inventory": [],
        },
        "vaultTrader": {
            **window(boundary, boundary + datetime.timedelta(days=7)),
            "location": location + "-varzia",
        } if switched else {
            **window(boundary - datetime.timedelta(days=2), boundary),
            "location": "Varzia avant test",
        },
    }


def raw_darvo_world(mode):
    # WFHelper 06fa6897, e2e/offlineScenario.ts. Rebase the clock for the installed app.
    clock = datetime.datetime.now(datetime.timezone.utc)
    expiry = clock + datetime.timedelta(hours=1)
    braton = {
        "StoreItem": "/Lotus/StoreItems/Weapons/Tenno/Rifle/Braton",
        "Expiry": {"$date": {"$numberLong": str(int(expiry.timestamp() * 1000))}},
        "Discount": 50, "OriginalPrice": 100, "SalePrice": 50, "AmountTotal": 1000, "AmountSold": 250,
    }
    offers = [braton]
    if mode == "trinity":
        # The app takes its reference time before requesting the fixture.
        old_expiry = int((clock - datetime.timedelta(minutes=1)).timestamp() * 1000)
        offers = [
            {**braton, "Expiry": {"$date": {"$numberLong": str(old_expiry)}}},
            {**braton, "StoreItem": "/Lotus/StoreItems/Powersuits/Trinity/Trinity", "SalePrice": 75},
        ]
    return {"Time": int(clock.timestamp()), "DailyDeals": offers}


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    location = sys.argv[2] if len(sys.argv) > 2 else "Relais test CI Monde"
    now = datetime.datetime.now(datetime.timezone.utc)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), WorldFixture) as server:
        server.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        server.tls.load_cert_chain(directory / "server.crt", directory / "server.key")
        server.cycle_switch = directory / "cetus-night"
        server.vendor_switch = directory / "vendors-next"
        server.vendor_boundary = directory / "vendors-boundary"
        server.darvo_mode = directory / "darvo-mode"
        server.location = location
        server.night_end = now + datetime.timedelta(hours=1)
        server.payload = {
            "timestamp": now.isoformat(),
            "cetusCycle": {
                "activation": (now - datetime.timedelta(minutes=1)).isoformat(),
                "expiry": (now + datetime.timedelta(minutes=15)).isoformat(),
                "isDay": True,
            },
            "voidTrader": {
                "activation": (now - datetime.timedelta(hours=1)).isoformat(),
                "expiry": (now + datetime.timedelta(minutes=8)).isoformat(),
                "character": "Baro Ki'Teer",
                "location": location,
                "inventory": [{
                    "uniqueName": "/Lotus/Types/Items/MiscItems/Rubedo",
                    "item": "Rubedo",
                    "ducats": 65,
                    "credits": 42000,
                }],
            },
        }
        # The runner starts its HTTPS probe as soon as proxy-port exists.
        # Publish only a complete port number, never a transient empty file.
        ready = directory / "proxy-port.tmp"
        ready.write_text(str(server.server_port), encoding="ascii")
        ready.replace(directory / "proxy-port")
        server.serve_forever()
