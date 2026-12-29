#!/usr/bin/env python3
"""Add the optional Plugbay tab to a local FMC Companion iOS checkout.

Only project.yml, ContentView.swift, generated Xcode project/plists and the new
PlugbayBridge package are changed. No transport, login, credentials or device
protocol files are opened. Review with git diff before building your own app.
"""
import argparse
from pathlib import Path
import shutil
import subprocess


def replace_once(text, old, new, label):
    if text.count(old) != 1:
        raise ValueError(f'{label}: unsupported source layout; no files were changed')
    return text.replace(old, new, 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout', type=Path, help='Local clone of fmctools/companion')
    parser.add_argument('--check', action='store_true', help='Validate compatibility without changes')
    parser.add_argument('--no-generate', action='store_true', help='Run xcodegen yourself afterwards')
    args = parser.parse_args()
    root = args.checkout.resolve()
    project = root / 'ios/project.yml'
    content = root / 'ios/App/ContentView.swift'
    package = root / 'ios/PlugbayBridge'
    kit = Path(__file__).resolve().parents[2] / 'mobile/apple'
    try:
        spec = project.read_text()
        app = content.read_text()
        if 'import PlugbayBridgeKit' in app:
            if '  PlugbayBridge:' in spec and package.is_dir():
                print('Plugbay is already integrated; existing files were left unchanged.')
                return
            raise ValueError('Incomplete integration; inspect your checkout before retrying')
        if package.exists():
            raise ValueError('ios/PlugbayBridge already exists; refusing to overwrite it')
        spec = replace_once(spec, 'packages:\n', 'packages:\n  PlugbayBridge:\n    path: PlugbayBridge\n', 'packages')
        spec = replace_once(spec, '      - package: WireKit\n',
                            '      - package: WireKit\n      - package: PlugbayBridge\n        product: PlugbayBridgeKit\n', 'dependencies')
        spec = replace_once(spec, '        com.apple.developer.weatherkit: true\n',
                            '        com.apple.developer.weatherkit: true\n        com.apple.developer.healthkit: true\n', 'capabilities')
        additions = ('        NSHealthShareUsageDescription: Plugbay reads your selected Apple Health source and sends the history only to the computer you connect.\n'
                     '        NSCameraUsageDescription: Scan a Plugbay pairing QR code on your computer.\n'
                     '        NSLocalNetworkUsageDescription: Send selected history to your computer over an encrypted local connection.\n'
                     '        NSAppTransportSecurity:\n'
                     '          NSAllowsLocalNetworking: true\n'
                     '          NSExceptionDomains:\n')
        # TLS is mandatory in the client; these local ranges allow the pinned
        # temporary certificate through ATS without a global network exception.
        for network in ['10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16', '169.254.0.0/16', '127.0.0.0/8']:
            additions += f'            {network}:\n              NSExceptionAllowsInsecureHTTPLoads: true\n'
        for name in ['NSHealthShareUsageDescription:', 'NSCameraUsageDescription:', 'NSLocalNetworkUsageDescription:', 'NSAppTransportSecurity:']:
            if name in spec:
                raise ValueError(f'{name} already exists; preserve your existing description and integrate manually')
        spec = replace_once(spec, '        ITSAppUsesNonExemptEncryption: false\n',
                            additions + '        ITSAppUsesNonExemptEncryption: false\n', 'privacy descriptions')
        app = replace_once(app, 'import SwiftUI\n', 'import SwiftUI\nimport PlugbayBridgeKit\n', 'Swift import')
        app = replace_once(app, '                    .tag(1)\n',
                           '                    .tag(1)\n'
                           '                PlugbayBridgeView(transport: "FMC Companion")\n'
                           '                    .tabItem { Label("Plugbay", systemImage: "desktopcomputer") }\n'
                           '                    .tag(4)\n', 'Watch tab')
        if not (kit / 'Package.swift').is_file():
            raise ValueError('Run this installer from a complete Plugbay checkout')
        if args.check:
            print('Compatible: project.yml and the Watch tab match the supported FMC layout.')
            return
        if not args.no_generate and shutil.which('xcodegen') is None:
            raise ValueError('Install xcodegen or use --no-generate; no files were changed')
        package.mkdir()
        shutil.copy2(kit / 'Package.swift', package / 'Package.swift')
        shutil.copytree(kit / 'Sources', package / 'Sources')
        shutil.copytree(kit / 'Tests', package / 'Tests')
        project.write_text(spec)
        content.write_text(app)
        if not args.no_generate:
            subprocess.run(['xcodegen', 'generate', '--spec', str(project), '--project', str(project.parent)], check=True)
        print('Added the experimental Plugbay tab. Review git diff and enable HealthKit for your signing App ID in Xcode.')
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    main()
