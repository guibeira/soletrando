import importlib.util
from pathlib import Path
import tempfile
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

    def test_apply_version_updates_only_release_metadata(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            files = ["Cargo.toml", "Cargo.lock", "android/app/build.gradle.kts", "packaging/macos/Info.plist"]
            repo = Path(__file__).resolve().parent.parent
            for name in files:
                target = root / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes((repo / name).read_bytes())
            release.apply_version("0.1.0", root)
            before = (root / "Cargo.lock").read_text()
            release.apply_version("1.2.3", root)
            self.assertIn('name = "soletrando"\nversion = "1.2.3"', (root / "Cargo.toml").read_text())
            self.assertIn('name = "soletrando"\nversion = "1.2.3"', (root / "Cargo.lock").read_text())
            lock = (root / "Cargo.lock").read_text()
            self.assertEqual(len(before.splitlines()), len(lock.splitlines()))
            self.assertEqual(sum(a != b for a, b in zip(before.splitlines(), lock.splitlines())), 1)
            self.assertIn('?: 1002003', (root / "android/app/build.gradle.kts").read_text())
            self.assertIn('?: "1.2.3"', (root / "android/app/build.gradle.kts").read_text())
            self.assertEqual((root / "packaging/macos/Info.plist").read_text().count("<string>1.2.3</string>"), 2)
            release.apply_version("1.2.3", root)  # Safe if the metadata already matches.


if __name__ == "__main__":
    unittest.main()
