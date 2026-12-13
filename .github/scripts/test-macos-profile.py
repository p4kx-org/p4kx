"""Exercise the macOS package profile check with synthetic settings."""

from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase, main

from macos_profile import prepare, settings_file, verify


class ProfileTest(TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "GUI profilé"
        prepare(self.root)
        self.path = settings_file(self.root)

    def test_saved_preferences(self):
        self.path.write_text("update_check=false\nextraction_conversion=true\n", encoding="utf-8")
        verify(self.root)

    def test_existing_profile_is_never_reused(self):
        with self.assertRaises(FileExistsError):
            prepare(self.root)

    def test_unchanged_seed(self):
        with self.assertRaises(ValueError):
            verify(self.root)

    def test_missing_settings(self):
        self.path.unlink()
        with self.assertRaises(ValueError):
            verify(self.root)

    def test_link_to_external_settings(self):
        external = self.root.parent / "external.toml"
        external.write_text("extraction_conversion=true\nupdate_check=false", encoding="utf-8")
        self.path.unlink()
        try:
            self.path.symlink_to(external)
        except OSError as error:
            if getattr(error, "winerror", None) == 1314:
                self.skipTest("Windows requires permission to create a symbolic link")
            raise
        with self.assertRaises(ValueError):
            verify(self.root)

    def test_invalid_settings(self):
        for content in (
            "update_check=false",
            "extraction_conversion=false\nupdate_check=false",
            "extraction_conversion=1\nupdate_check=false",
            "extraction_conversion=true\nupdate_check=true",
            "extraction_conversion=true\nupdate_check=false\nupdate_check=false",
        ):
            with self.subTest(content=content), self.assertRaises(ValueError):
                self.path.write_text(content, encoding="utf-8")
                verify(self.root)


if __name__ == "__main__":
    main()
