import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("release_version", Path(__file__).with_name("release-version.py"))
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


class ReleaseVersionTests(unittest.TestCase):
    def test_first_release(self):
        self.assertEqual(release.release_info("0.1.0", [], []), {
            "version": "0.1.0", "tag": "v0.1.0", "version_code": "1000", "previous_tag": "",
        })

    def test_version_order_and_previous_tag(self):
        tags = ["v0.1.9", "v0.1.10", "docs", "v0.1.1"]
        result = release.release_info("v0.2.0", tags, tags)
        self.assertEqual(result["previous_tag"], "v0.1.10")
        self.assertEqual(result["version_code"], "2000")
        for version in ["0.1.9", "0.1.10"]:
            with self.assertRaises(ValueError):
                release.release_info(version, tags, tags)
        with self.assertRaises(ValueError):
            release.release_info("0.2.0", tags, ["v0.1.9"])

    def test_invalid_or_injectable_versions(self):
        for version in ["0.0.0", "01.0.0", "1.1000.0", "2101.0.0", "1.2", "1.2.3-rc", "1.2.3\nother=bad", "1;echo bad"]:
            with self.assertRaises(ValueError):
                release.parse_version(version)


if __name__ == "__main__":
    unittest.main()
