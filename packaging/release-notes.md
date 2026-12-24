**This is an early build.** Keep your projects in version control, and run KiCad's own checks before you order anything.

| System | Download | The first time |
|---|---|---|
| macOS 12 or newer, Apple processor | `Kestrel-macos-arm64.dmg` | Drag Kestrel to Applications and open it. macOS stops it, because it is not signed by a registered developer. Then choose **Open Anyway** in System Settings, under Privacy & Security. |
| Windows 10 or 11, 64 bit | `Kestrel-windows-x86_64.zip` | Unpack it and open `Kestrel.exe`. If Windows warns that it does not know the program, choose **More info** and **Run anyway**. |
| Linux, 64 bit, with glibc 2.39 or newer | `Kestrel-linux-x86_64.tar.gz` | `tar -xzf Kestrel-linux-x86_64.tar.gz -C ~/.local --strip-components 1`, then start `kestrel`. It needs a Vulkan driver. |

For all part models in 3D, have KiCad 10 installed.
