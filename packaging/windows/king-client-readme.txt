King Client Launcher

The Windows installer includes the King launcher, native Horizon client, Horizon resource preparer,
and Java 25 preparation toolchain. The JDK's license and notices are included under `runtime`.
The Updates button checks the King Client releases in:
https://github.com/kiadkiad676767-lgtm/Elyhorizon

In Settings, select the Minecraft Java game folder where you already installed Minecraft 26.3, then
choose Prepare Horizon Resources. King prepares Horizon's resource format from the files already on
your computer. The game files are not included in this installer and are not downloaded.

If an update is published, the launcher downloads the native client package for your Windows
platform, checks the package against the release's SHA256SUMS file, and installs it into your user
data folder. The native saves/settings folder and offline player name are configurable in the launcher.

Offline profiles work only with offline-mode servers. Microsoft authentication, Java Edition
launching, saved servers, and in-game application of launcher HUD/cosmetic preferences are not
integrated yet. Memory and several display preferences are saved but are not currently passed to
the native game runtime.
