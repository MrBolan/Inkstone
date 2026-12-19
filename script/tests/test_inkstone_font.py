import hashlib
import io
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile


prepare = runpy.run_path(str(Path(__file__).parents[1] / "prepare-inkstone-font"))["prepare"]


class PrepareFontTest(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.dest = Path(root.name) / "icons"
        self.scratch = Path(root.name) / ".build"
        files = {"test.ttf": b"font", "LICENSE": b"notice"}
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as package:
            for name, content in files.items():
                package.writestr(name, content)
            package.writestr("../unexpected", b"ignored")
        self.archive = archive.getvalue()
        constants = patch.dict(prepare.__globals__, {
            "FILES": {k: hashlib.sha256(v).hexdigest() for k, v in files.items()},
            "ARCHIVE_SHA256": hashlib.sha256(self.archive).hexdigest(),
        })
        constants.start()
        self.addCleanup(constants.stop)

    def test_verified_cache_and_repair(self):
        with patch.object(subprocess, "check_output", return_value=self.archive) as fetch:
            prepare(self.dest, self.scratch)
            self.assertEqual({p.name for p in self.dest.iterdir()}, {"test.ttf", "LICENSE"})
            self.assertFalse((self.dest.parent / "unexpected").exists())
            prepare(self.dest, self.scratch)
            fetch.assert_called_once()
            (self.dest / "test.ttf").write_bytes(b"corrupted")
            prepare(self.dest, self.scratch)
            self.assertEqual(fetch.call_count, 2)
            self.assertEqual((self.dest / "test.ttf").read_bytes(), b"font")

    def test_reject_bad_archive_before_extraction(self):
        with patch.object(subprocess, "check_output", return_value=b"wrong"):
            with self.assertRaisesRegex(SystemExit, "archive failed SHA-256"):
                prepare(self.dest, self.scratch)
        self.assertFalse(self.dest.exists())

    def test_reject_bad_member_without_installing_any_files(self):
        prepare.__globals__["FILES"]["LICENSE"] = "0" * 64
        with patch.object(subprocess, "check_output", return_value=self.archive):
            with self.assertRaisesRegex(SystemExit, "LICENSE failed SHA-256"):
                prepare(self.dest, self.scratch)
        self.assertEqual(list(self.dest.iterdir()), [])
        self.assertEqual(list(self.scratch.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
