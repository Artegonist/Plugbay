# Vendored sources

Only official GitHub checkouts were read. No submodules, downloaded binaries or runtime downloads.

- bluebloom: 77f21da61f563b1d785a00d7fc39ff3be08c7ed9
- LHDC-V5-Encoder: 8e54afbf3ffd6cb3747607fa8ffc46c62987c7b6
- BlueCaster: c7eef3058a2ee4377d57816b358c6513b8afb9c7

BlueBloom Engine, driver and wrappers: MIT (see Vendor/BlueBloom/LICENSE).
Sony libldac: Apache-2.0 + NOTICE. AOSP SBC encoder: Apache-2.0 + NOTICE.
libfreeaptx: LGPL-2.1-or-later (COPYING); full corresponding source is included and the application is GPL-3.0.
LHDC-V5-Encoder: Apache-2.0, with KISS FFT BSD-3-Clause notices retained in source and LICENSE.kissfft.
BlueCaster is a read-only protocol reference; none of its code is copied.

Changes to vendored sources: SwiftPM header layout; Plugbay driver UID/bundle/factory identity and display name;
LHDC API extensions for intermediate kbps and frame size, restoring an index after an intermediate rate;
probe completion and cancelled explicit takeover return the headphones to the system.
AudioOutput.swift and MicrophoneWatcher.swift are adapted from the same bluebloom revision.
No DSP or cryptography changes.
