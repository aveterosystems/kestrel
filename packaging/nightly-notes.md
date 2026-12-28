**Kestrel Nightly has what was merged in the last hours.** It's for trying changes before a release, so expect rough edges.

- **Work on copies, or keep your projects in version control.** Kestrel saves into your KiCad files.
- **It's a second app beside Kestrel**, with settings of its own.
- **It updates itself.** It asks GitHub for a newer one at the start and every hour, and installs it when you quit or choose **Restart to update**. It sends nothing about you or your design. You can switch this off in **About**.

| System | Download | The first time |
|---|---|---|
| macOS 12 or newer, Apple processor | `Kestrel-Nightly-macos-arm64.dmg` | Drag Kestrel Nightly to Applications and open it. macOS stops it, because it isn't signed by a registered developer. Then choose **Open Anyway** in System Settings, under Privacy & Security. |
| Windows 10 or 11, 64 bit | `Kestrel-Nightly-windows-x86_64.zip` | Unpack it and open `Kestrel Nightly.exe`. If Windows warns that it doesn't know the program, choose **More info** and **Run anyway**. |
| Linux, 64 bit, with glibc 2.39 or newer | `Kestrel-Nightly-linux-x86_64.tar.gz` | `tar -xzf Kestrel-Nightly-linux-x86_64.tar.gz -C ~/.local --strip-components 1`, then start `kestrel-nightly`. It needs a Vulkan driver. |

If a system is missing here, GitHub had no computer free to build it. Take the nightly before this one.
