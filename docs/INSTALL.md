# Install Lumotake

## Windows

You need Windows 10 version 2004 or newer, or Windows 11, on an x64 PC. The installer may download Microsoft's WebView2 if your PC does not have it.

1. Download `Lumotake_<version>_x64-setup.exe` and `SHA256SUMS.txt` from [Releases](https://github.com/fabwaseem/lumotake/releases).
2. Check the file, see below.
3. Run it. It installs for your user only and does not need administrator rights.

### The warning from Windows

The installer is not signed, because a certificate costs money. SmartScreen may say "Windows protected your PC". That is what it says about every unsigned program few people have downloaded. If the checksum matches, choose **More info**, then **Run anyway**. If it does not match, delete the file.

### Check the checksum

In PowerShell, in the folder with the download:

```powershell
Get-FileHash .\Lumotake_0.1.0_x64-setup.exe -Algorithm SHA256
```

The long value must be the same as the one next to the file name in `SHA256SUMS.txt`. Upper and lower case do not matter.

## Linux and macOS

There is no app for these systems yet. See the [roadmap](../ROADMAP.md).

## Remove it

Use **Settings, Apps** in Windows. Your recordings stay in `%LOCALAPPDATA%\app.lumotake.desktop`, or where you moved the library. Delete that folder if you do not want them any more.
