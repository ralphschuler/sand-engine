"""Fixed UTC reference cases against the same Rhai event used by the window."""
import datetime as dt
import json
import math
import subprocess
import shutil
import tempfile
from pathlib import Path
import sys
import unittest
from zoneinfo import ZoneInfo

HOST, MOD = sys.argv[1:]
sys.argv[1:] = []


def event(iso, mod=MOD):
    stamp = int(dt.datetime.fromisoformat(iso).timestamp())
    values = json.loads(subprocess.check_output(
        [HOST, "--mod-event", str(mod), "runtime.update", "{}", "--at-unix", str(stamp)],
        text=True,
    ))
    return {entry["key"].removeprefix("sandclock-sky:"): entry["value"] for entry in values}


class LocalSky(unittest.TestCase):
    def test_sun_crosses_the_horizon_near_erkner_reference_times(self):
        # Expected sign relative to standard apparent sunrise/sunset (−0.833°).
        for stamp, day in (
            ("2026-12-21T07:03+00:00", False), ("2026-12-21T07:22+00:00", True),
            ("2026-12-21T14:43+00:00", True), ("2026-12-21T15:02+00:00", False),
            ("2026-06-21T02:32+00:00", False), ("2026-06-21T02:53+00:00", True),
            ("2026-06-21T19:21+00:00", True), ("2026-06-21T19:42+00:00", False),
        ):
            with self.subTest(stamp=stamp):
                self.assertEqual(event(stamp)["sun_elevation"] > -0.833, day)
        winter = event("2026-12-21T11:00+00:00")
        summer = event("2026-06-21T11:00+00:00")
        self.assertGreater(summer["sun_elevation"] - winter["sun_elevation"], 40.0)
        self.assertGreater(winter["ambient"], event("2026-12-21T23:00+00:00")["ambient"])

    def test_lunar_illumination_at_us_naval_observatory_phase_times(self):
        for stamp, expected, tolerance in (
            ("2026-12-09T00:52+00:00", 0.0, 0.02),
            ("2026-12-17T05:42+00:00", 0.5, 0.035),
            ("2026-12-24T01:28+00:00", 1.0, 0.02),
        ):
            with self.subTest(stamp=stamp):
                sample = event(stamp)
                self.assertAlmostEqual(sample["moon_illuminated"], expected, delta=tolerance)
                self.assertTrue(math.isfinite(sample["moon_elevation"]))
                self.assertIn(sample["moon_visible"], [True, False])

    def test_v1_style_and_location_independent_phase(self):
        time = "2026-12-17T05:42+00:00"
        local = event(time)
        self.assertEqual(local["disc_color"], "#FFEFA8")
        self.assertEqual(local["disc_radius"], 42)
        self.assertEqual(local["moon_phase_name"], "first-quarter")
        self.assertGreater(local["moon_distance_km"], 350_000)
        self.assertLess(local["moon_distance_km"], 410_000)
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "sky"
            shutil.copytree(MOD, copy)
            settings = copy / "settings.json"
            observer = json.loads(settings.read_text())
            observer.update(latitude=-33.87, longitude=151.21)
            settings.write_text(json.dumps(observer))
            other = event(time, copy)
            self.assertAlmostEqual(local["moon_illuminated"], other["moon_illuminated"], places=12)
            self.assertGreater(abs(local["moon_elevation"] - other["moon_elevation"]), 10.0)

    def test_clock_is_a_script_read_not_a_special_event_payload(self):
        stamp = "2026-12-24T01:28+00:00"
        ts = str(int(dt.datetime.fromisoformat(stamp).timestamp()))
        injected_data = json.dumps({"unixSeconds": 946684800})
        result = json.loads(subprocess.check_output(
            [HOST, "--mod-event", MOD, "runtime.update", injected_data, "--at-unix", ts],
            text=True,
        ))
        values = {row["key"].removeprefix("sandclock-sky:"): row["value"] for row in result}
        self.assertEqual(values, event(stamp))
        legacy = json.loads(subprocess.check_output(
            [HOST, "--mod-event", MOD, "clock.changed", injected_data, "--at-unix", ts],
            text=True,
        ))
        self.assertEqual(legacy, [], "the new package does not subscribe to the legacy clock event")

    def test_dst_does_not_move_the_sky_by_an_hour(self):
        first, second = "2026-10-25T00:59:59+00:00", "2026-10-25T01:00:00+00:00"
        def berlin(v):
            return dt.datetime.fromisoformat(v).astimezone(ZoneInfo("Europe/Berlin"))
        self.assertEqual(berlin(first).strftime("%H:%M:%S"), "02:59:59")
        self.assertEqual(berlin(second).strftime("%H:%M:%S"), "02:00:00")
        before, after = event(first), event(second)
        for key in ["sun_elevation", "moon_elevation", "moon_illuminated"]:
            self.assertLess(abs(after[key] - before[key]), 0.01)


if __name__ == "__main__":
    unittest.main(verbosity=2)
