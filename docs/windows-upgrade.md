# Upgrading Pecking Order on Windows

**Do not run the 0.9.61 or earlier uninstaller, including through Settings → Apps.** It can delete everything in the install folder, including unrelated files and subfolders.

## Upgrade from the published 0.9.61 installer

1. Close Pecking Order. Back up personal files stored in the install folder.
2. Run the 0.9.62 setup under the same Windows account. Keep the registered folder selected. Setup checks the uninstall command and file hashes and replaces the old uninstaller before changing the game files. Use the registered path without junctions or symlinks.
3. Wait for setup to finish successfully. Check that Settings → Apps shows **Pecking Order 0.9.62** before using it for removal. You can also use the new `Uninstall.exe` in the upgraded folder.

If setup fails or is interrupted, retry in the same folder. Close any program that has files in that folder open. Wait for a successful retry before using Settings → Apps for removal.

If setup flags a modified game or license file, move the named item to a safe location outside the installation folder and retry. If setup cannot verify the registered uninstaller, stop and use the portable ZIP from a separate folder. Never launch a saved copy of an old uninstaller.

## Registered installations of 0.9.60 or earlier

Setup blocks both an in-place upgrade and a second installation while 0.9.60 or an earlier version is registered. Use the portable ZIP from a separate folder and leave the old Apps entry alone.

## What the new uninstaller removes

Setup records SHA-256 hashes for installed files and shortcuts. Removal leaves changed files, unrelated files and subfolders in place. It removes the install folder only if setup created it and it is empty. Player settings and recordings in `%LOCALAPPDATA%\pecking-order` are kept.

If a program locks an installed file, close that program and run the uninstaller again. The uninstaller keeps the ownership record for the locked file so removal can resume.

Existing shortcuts and protocol handlers keep their targets. Setup can adopt 0.9.61 shortcuts pointing to this game without arguments and the matching `pecking-order://` command. Redirected registrations are preserved. If another application uses those names, launch the game directly from the install folder.

## Release validation

The [Windows installer workflow](../.github/workflows/installer.yml) runs on pull requests and pushes to `main`, and can be run manually. It builds two disposable setups, with and without a placeholder character license. Only a temporary script accepts the inert legacy game, uninstaller and character license hashes. Each setup runs on a separate GitHub-hosted Windows runner. Never ship the fixture artifacts.

For the release check, use a fresh account in a disposable Windows VM and local copies of both setups. Run PowerShell without elevation.

```powershell
.\tools\test-windows-installer.ps1 -Setup C:\test\Pecking-Order-0.9.62-Windows-x64-Setup.exe -LegacySetup C:\test\Pecking-Order-0.9.61-Windows-x64-Setup.exe
```

The script checks the published setup hash before installing 0.9.61. Before each removal it verifies the uninstaller against the clean candidate install and ownership record. Tests cover blocked 0.9.60 installs, redirected paths, unverified uninstallers, retries after locked upgrades and removals, and preservation of unrelated files and player data. Discard the VM after testing.
