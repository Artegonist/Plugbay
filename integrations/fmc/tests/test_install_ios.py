"""Installer checks use a synthetic FMC layout, never a user's checkout."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


INSTALLER = Path(__file__).resolve().parents[1] / 'install_ios.py'
SPEC = """name: FMCCompanion
packages:
  WireKit:
    path: WireKit
targets:
  FMCCompanion:
    dependencies:
      - package: WireKit
    entitlements:
      properties:
        com.apple.developer.weatherkit: true
    info:
      properties:
        ITSAppUsesNonExemptEncryption: false
"""
CONTENT = 'import SwiftUI\n// Synthetic Watch tab\n                    .tag(1)\n'


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'ios/App').mkdir(parents=True)
        self.project = self.root / 'ios/project.yml'
        self.content = self.root / 'ios/App/ContentView.swift'
        self.project.write_text(SPEC)
        self.content.write_text(CONTENT)

    def run_installer(self, *arguments):
        return subprocess.run(
            [sys.executable, str(INSTALLER), str(self.root), *arguments],
            capture_output=True, text=True, check=False,
        )

    def test_check_is_read_only_and_install_is_repeatable(self):
        result = self.run_installer('--check')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.project.read_text(), SPEC)
        self.assertFalse((self.root / 'ios/PlugbayBridge').exists())
        result = self.run_installer('--no-generate')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('com.apple.developer.healthkit: true', self.project.read_text())
        self.assertIn('NSHealthShareUsageDescription:', self.project.read_text())
        self.assertIn('NSAllowsLocalNetworking: true', self.project.read_text())
        self.assertIn('192.168.0.0/16:', self.project.read_text())
        self.assertIn('PlugbayBridgeView(transport: "FMC Companion")', self.content.read_text())
        package = self.root / 'ios/PlugbayBridge/Package.swift'
        self.assertTrue(package.is_file())
        # A rerun must preserve even local edits to an already installed package.
        package.write_text('// locally edited package\n')
        project = self.project.read_bytes()
        result = self.run_installer('--no-generate')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.project.read_bytes(), project)
        self.assertEqual(package.read_text(), '// locally edited package\n')

    def test_unsupported_layout_does_not_partially_install(self):
        self.content.write_text(CONTENT.replace('.tag(1)', '.tag(9)'))
        result = self.run_installer('--no-generate')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.project.read_text(), SPEC)
        self.assertFalse((self.root / 'ios/PlugbayBridge').exists())

    def test_existing_privacy_text_is_preserved(self):
        spec = SPEC + '        NSCameraUsageDescription: Existing explanation\n'
        self.project.write_text(spec)
        result = self.run_installer('--no-generate')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.project.read_text(), spec)
        self.assertEqual(self.content.read_text(), CONTENT)
        self.assertFalse((self.root / 'ios/PlugbayBridge').exists())


if __name__ == '__main__':
    unittest.main()
