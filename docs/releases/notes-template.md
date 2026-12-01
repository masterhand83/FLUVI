## Runtime and security requirements

These packages are unsigned or ad-hoc signed. macOS packages are not notarized.
They are not publicly trusted releases. Gatekeeper, SmartScreen, antivirus, or
organization policy can block them. Do not disable security controls.
Developer ID signing and Apple notarization must be set up and tested before
describing macOS downloads as publicly trusted. No signing secrets are used by
this initial workflow.

- **Windows x64:** Windows 10 or later for v1. Test v2 on the supported Windows
  edition before publication. Both apps use portable EXEs. Run the v2 EXE
  directly; no installation or extraction is needed. Its license notices are
  embedded and can be read by opening the EXE with an archive tool such as 7-Zip.
- **Ubuntu 24.04 x64:** v1 AppImage needs `libfuse2t64` and an approved AppArmor
  policy. The DEB needs administrator approval to install. The v2 TAR.GZ is not
  a self-contained installer. It needs glibc 2.39 or later, fontconfig, X11 or
  Wayland, xkbcommon, a Vulkan/EGL graphics driver, and a working desktop portal
  for native file dialogs. See `docs/releases/desktop.md` for package names.
- **macOS:** Separate arm64 and x64 builds, not universal binaries. The native
  build baseline is macOS 15. Test on matching hardware. Mount the DMG and copy
  the app to a writable Applications folder.
- **v1 network access:** Existing CDN access remains required for PixiJS,
  JSZip, Pyodide, and scientific Python packages. This is not a fully offline app.
  Node.js and Python are not required on user systems.
- **v2 resources:** Fonts, help, locales, campus data, shaders, themes, and building
  artwork are embedded. Linked reference images still need network access.
  System fonts affect exported plots.

## Verification limits and manual acceptance

See `release.json` and the Actions diagnostics for automated check results and
limits. Software GPU tests do not prove physical GPU compatibility. Native file
dialogs, AppImage FUSE/AppArmor behavior, DEB installation, downloaded-app
Gatekeeper behavior, and clean-system acceptance require manual checks.

Before publishing, complete `docs/releases/desktop.md` and the v1 platform
checklists in `docs/v1/desktop.md`. Record tester, date, OS version, architecture,
package hash, signing status, and result. Review these notes before publication.
