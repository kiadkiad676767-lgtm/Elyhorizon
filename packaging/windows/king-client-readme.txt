King Client

The Windows installer includes the King Client launcher, the native Minecraft 26.4.1 game package,
the Horizon resource preparer, and the Java 25 preparation toolchain. The JDK's license and notices
are included under `runtime`.

The first launch downloads Minecraft 26.4.1 files and assets from Mojang, then prepares them for the
native client. This can take several minutes. The resulting files and saves are kept in the launcher's
user-data directory. Microsoft account sessions are handed to the game through a private stdin pipe;
they are not placed in process arguments or written to disk by the launcher.

The launcher can also download the matching portable native package from the corresponding King
Client release if the bundled package is unavailable:
https://github.com/kiadkiad676767-lgtm/KingClient/releases

Offline profiles work only with offline-mode servers. The in-game wardrobe reads the selected
account's catalog, ownership, and equipped cosmetics when the cosmetics service is available.
Launcher HUD preferences and stock Java Edition launching are not integrated with the native game.
