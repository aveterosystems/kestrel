**This is an early build**, to try and to tell us about.

- **Keep your projects in version control.** Kestrel saves into your KiCad files.
- **Run KiCad's own checks before you order anything.** No board has been made from these files yet.
- **Take temperatures as a guide only.** Against one set of published measurements, rises came out up to 41 % too high and 45 % too low.
- **Windows and Linux are only tried by machine so far.** If you use Kestrel there, we would like to hear how it goes.

You cannot yet draw a board outline or a copper area, route pairs, or edit footprints and symbols. Do those in KiCad, on the same files.

If something goes wrong, choose **Report a problem** in the Help menu. After a crash it shows you the report, which stays on your computer unless you send it.

| System | Download | The first time |
|---|---|---|
| macOS 12 or newer, Apple processor | `Kestrel-macos-arm64.dmg` | Drag Kestrel to Applications and open it. macOS stops it, because it is not signed by a registered developer. Then choose **Open Anyway** in System Settings, under Privacy & Security. |
| Windows 10 or 11, 64 bit | `Kestrel-windows-x86_64.zip` | Unpack it and open `Kestrel.exe`. If Windows warns that it does not know the program, choose **More info** and **Run anyway**. |
| Linux, 64 bit, with glibc 2.39 or newer | `Kestrel-linux-x86_64.tar.gz` | `tar -xzf Kestrel-linux-x86_64.tar.gz -C ~/.local --strip-components 1`, then start `kestrel`. It needs a Vulkan driver. |

For all part models in 3D, have KiCad 10 installed.
