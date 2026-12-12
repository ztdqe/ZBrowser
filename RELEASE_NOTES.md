# Z Browser 0.3.11 Beta

### What's new
- External Windows links open in the running browser's active window, or start the browser with the requested URL.
- Improved website icons and page titles in tabs; compact tab widths for large sessions.
- Double-click completed downloads to open them; drag files to other apps (copy only).
- Updated ad and tracker blocking: adblock-rust, EasyList, EasyPrivacy and RU AdList.
- Cosmetic CSS filtering and a manual element picker.

- Stable downloads panel: no scroll jumps during progress updates.
- Save location picker enabled by default; can be disabled in Settings.
- No premature download timeout during file finalization; runtime security UI remains available.
- External application callbacks (e.g. GitHub Desktop sign-in) use WebView2’s native confirmation.


- Z's own download panel and progress notifications: no explicit opening of the WebView2 download panel. Per-file confirmation for EXE/MSI/MSIX from HTTPS pages on supporting runtimes. Older runtimes and other safety checks may still show native warnings.
- Security status distinguishes pending verification, blocks, failed checks and missing files. Completed installers have an Install button; unconfirmed files cannot be opened or dragged. Recoverable transfers can resume when the runtime permits it.
- SmartScreen and Windows antivirus are not disabled; each file-type confirmation is scoped to one save.

### Build fixes
- Updated the adblock-rust API call for version 0.13.6.
- Corrected the Windows Shell ILClone import for native file dragging.
- Windows x64 packaging supports old ZIP timestamps; release builds use the committed dependency lockfile.

### Installation
Download `ZBrowser-0.3.11-windows-x64.zip`, extract it and launch `Z Browser.exe`. Requires Windows x64 and Microsoft Edge WebView2 Runtime. SHA256SUMS.txt is provided for integrity verification.

This is a beta release. Ad blocking does not cover every advertisement; scriptlets and procedural cosmetic filters are not supported. Some extensions and native drag targets may be incompatible. The executable is unsigned; Google sign-in requires local OAuth configuration. Back up your browser profile before upgrading.

**Developed by ztdqe.**
