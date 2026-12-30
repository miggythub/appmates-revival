# AppMATes Revival

Cars 2 AppMATes was an iPad game by Disney from 2011. You drove real toy cars on
the glass. It needs an old iPad and is no longer sold. This unofficial fan project
makes it playable on Android tablets, **with two fingers instead of the toys**.

It is a modified version of [touchHLE](https://touchhle.org/), an open-source
emulator for early iPhone and iPad apps, plus a small Android app around it.

**You need your own copy of the game.** This project contains no game files.
Please don't ask for them here, or post links to them.

## Install

Needs a 64-bit ARM Android device with Android 7 or newer, and about 500 MB of free
space. A tablet is best: the game was made for a 10-inch screen.

1. Have your **Cars 2 AppMATes 2.1.0** `.ipa` file ready. It must be a decrypted
   copy. The app tells you if it isn't.
2. Copy the `.ipa` to the tablet, for example into **Download**.
3. On the tablet, open this project's **Releases** page and download the `.apk`.
4. Open the `.apk`. If Android asks, allow installing apps from your browser or
   file manager, then tap **Install**.
5. Open **AppMATes Revival**, tap **Choose game file** and pick the `.ipa`. It is
   copied once.
6. Choose any cheats you want and tap **Play**.

**Updates** install over the old version and keep your progress. **Uninstalling
deletes it.**

## How to drive

1. Tap the little car in the bottom left corner, then **Change Car**, and pick one.
2. Put two fingers on the glass, one on each side of the car, as if you were
   holding it.
3. Slide or turn both fingers to drive.

If you get stuck against another car, drag your car clear of it.

## What works

- The tutorial, free driving, day and night, and Ramone's and the other shops
- Buying items; coins and items are kept after closing the game
- A full race
- Cheats: everything unlocked, starting coins, high speed, skip the tutorial, jump to
  the map pin, and more

**Not fully tested:** the mini games, most missions and the other races. Leaving a
shop froze once on an earlier version. A fix is in, but the cause was never confirmed.

## Tested on

One Honor tablet (ELN-W09, Android 13, 4 GB of memory). Reports from other devices
are welcome: open an issue, say which device you have, and attach the file from
**Save a problem report** on the start screen.

## Please don't take this to the touchHLE team

touchHLE's developers did not make, check or approve these changes, and they can't
support them. Their project also
[doesn't accept AI-written code](docs/touchHLE/CONTRIBUTING.md), and the changes
here were written by an AI. So:

- Report problems **here**, not to touchHLE.
- **Don't send code from this project to touchHLE.**
- For any other old app, use the [real touchHLE](https://touchhle.org/).

## Building and helping out

See [BUILDING.md](BUILDING.md). Please never commit game files.

## Credits

- **[touchHLE](https://github.com/touchHLE/touchHLE)**, by hikari_no_yume and its
  contributors. It does the hardest part, and none of this would exist without it.
  Its own README, with thanks to the projects it builds on, is in
  [docs/touchHLE](docs/touchHLE/README.md).
- **[SDL](https://libsdl.org/)**, including the Java files in
  `appmates-android/src/org/libsdl`.
- **The game:** Cars 2 AppMATes, by Disney. Names and artwork belong to their owners.
  This project is not affiliated with or endorsed by Disney, Pixar or Apple, and is
  free.
- **The changes here:** directed and tested by
  [miggythub](https://github.com/miggythub), and written by **Claude Opus 5.6**, an
  AI model by Anthropic.

## License

The source code is under the [Mozilla Public License 2.0](LICENSE), like touchHLE.
As with touchHLE, the built app is under the GNU General Public License, version 3
or later ([text](licenses/GPL-3.0.txt)). The libraries in `touchHLE_dylibs/`, the
fonts in `touchHLE_fonts/` and the projects in `vendor/` have their own licenses,
found in those folders.
