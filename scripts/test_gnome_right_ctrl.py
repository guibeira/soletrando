import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("gnome_right_ctrl", Path(__file__).with_name("gnome-right-ctrl.py"))
ctrl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ctrl)


class RightCtrlTests(unittest.TestCase):
    def test_preserves_other_options_and_restores_original_list(self):
        original = ctrl.parse_options("['compose:ralt', 'caps:escape']")
        enabled = ctrl.options_for(original, True)
        self.assertEqual(enabled, [*original, ctrl.OPTION])
        self.assertEqual(ctrl.options_for(enabled, True), enabled)
        self.assertEqual(ctrl.options_for(enabled, False), original)
        self.assertEqual(ctrl.parse_options("@as []"), [])

    def test_never_overwrites_existing_rules(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            rules = root / "rules/evdev"
            rules.parent.mkdir()
            rules.write_text("existing layout")
            with self.assertRaises(ValueError):
                ctrl.install_mapping(root)
            self.assertEqual(rules.read_text(), "existing layout")
            self.assertFalse((root / "symbols/soletrando").exists())

    def test_idempotent_files(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            ctrl.install_mapping(root)
            ctrl.install_mapping(root)
            for path, expected in ctrl.FILES.items():
                self.assertEqual((root / path).read_text(), expected)


if __name__ == "__main__":
    unittest.main()
