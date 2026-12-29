"""Tests for sexcrandr integration helpers (find_kicad_cli fallback and missing-CLI error)."""

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "deploy/sexcrandr"))

from kicad_mcp import model_dirs  # noqa: E402
from kicad_mcp.sexcrandr import integration  # noqa: E402


class FindKicadCliTest(unittest.TestCase):
    def test_falls_back_to_backplane_home_when_standard_is_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            bundled = home / ".local/share/backplane/kicad/bin/kicad-cli"
            bundled.parent.mkdir(parents=True)
            bundled.write_text("#!/bin/sh\nexit 0\n")
            bundled.chmod(0o755)
            with (
                mock.patch.dict(os.environ, {}, clear=True),
                mock.patch.object(integration.cli_tools, "kicad_cli_path", return_value=None),
                mock.patch.object(integration.Path, "home", return_value=home),
            ):
                self.assertEqual(integration.find_kicad_cli(), str(bundled))

    def test_raises_file_not_found_when_no_kicad_cli_exists(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with (
                mock.patch.dict(os.environ, {}, clear=True),
                mock.patch.object(integration.cli_tools, "kicad_cli_path", return_value=None),
                mock.patch.object(integration.Path, "home", return_value=home),
            ):
                with self.assertRaises(FileNotFoundError):
                    integration.find_kicad_cli()


    def test_raises_file_not_found_when_standard_is_not_executable(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            fake_cli = home / "kicad-cli"
            fake_cli.write_text("#!/bin/sh\nexit 0\n")
            fake_cli.chmod(0o644)
            with (
                mock.patch.dict(os.environ, {}, clear=True),
                mock.patch.object(integration.cli_tools, "kicad_cli_path", return_value=str(fake_cli)),
                mock.patch.object(integration.Path, "home", return_value=home),
            ):
                with self.assertRaises(FileNotFoundError):
                    integration.find_kicad_cli()

    def test_takes_the_newest_installed_kicad_on_windows(self):
        with tempfile.TemporaryDirectory() as tmp:
            for version in ("9.0", "10.0"):
                cli = Path(tmp, "KiCad", version, "bin", "kicad-cli.exe")
                cli.parent.mkdir(parents=True)
                cli.touch()
            with mock.patch.dict(os.environ, {"ProgramFiles": tmp}, clear=True):
                self.assertEqual(integration.cli_tools.windows_kicad_cli(), str(Path(tmp, "KiCad/10.0/bin/kicad-cli.exe")))
            with mock.patch.dict(os.environ, {}, clear=True):
                self.assertIsNone(integration.cli_tools.windows_kicad_cli())


class ModelDirsTest(unittest.TestCase):
    BOARD = b'(model "${KICAD10_3DMODEL_DIR}/R.3dshapes/R1.wrl") (model "${KICAD10_3DMODEL_DIR}/C.3dshapes/C1.step") (model "${KIPRJMOD}/x.step")'

    def choose(self, tmp, env, board=BOARD):
        """The library of a KiCad under Program Files, chosen for a runtime that has none of its own."""
        with mock.patch.dict(os.environ, {"ProgramFiles": tmp, **env}, clear=True), mock.patch.object(model_dirs.Path, "home", return_value=Path(tmp)):
            got = model_dirs.choose(str(Path(tmp, "runtime/bin/kicad-cli")), board)
            return got, os.environ.get("KICAD10_3DMODEL_DIR")

    def test_a_variable_or_a_kicad_without_the_models_gives_way_to_the_library_that_has_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            stale, lib = Path(tmp, "stale"), Path(tmp, "KiCad/10.0/share/kicad/3dmodels")
            for d in (stale, Path(tmp, "runtime/share/kicad/3dmodels/C.3dshapes"), lib / "R.3dshapes", lib / "C.3dshapes"):
                d.mkdir(parents=True)
            (lib / "R.3dshapes/R1.step").touch()
            (lib / "C.3dshapes/C1.step").touch()
            for env in ({}, {"KICAD10_3DMODEL_DIR": str(stale)}, {"KICAD10_3DMODEL_DIR": str(Path(tmp, "gone"))}):
                self.assertEqual(self.choose(tmp, env), ({"none": False, "missing": [], "looked": []}, str(lib)))

    def test_a_folder_that_serves_stays_and_nothing_found_says_where_it_looked(self):
        with tempfile.TemporaryDirectory() as tmp:
            mine, lib = Path(tmp, "mine"), Path(tmp, "KiCad/10.0/share/kicad/3dmodels")
            for d in (mine / "C.3dshapes", lib / "C.3dshapes"):
                d.mkdir(parents=True)
                (d / "C1.step").touch()
            got, var = self.choose(tmp, {"KICAD10_3DMODEL_DIR": str(mine)})
            self.assertEqual((var, got["none"], got["missing"]), (str(mine), False, ["R.3dshapes/R1.wrl"]))
            got, var = self.choose(tmp, {}, b'(model "${KICAD10_3DMODEL_DIR}/L.3dshapes/L1.step")')
            self.assertEqual((var, got["none"], got["looked"]), (None, True, [str(lib)]))


if __name__ == "__main__":
    unittest.main()
