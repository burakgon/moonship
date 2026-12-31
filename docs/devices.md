# Simulators and emulators

The iOS simulators and Android emulators of a computer stand in Moonship, live,
beside your sessions. You use one with the pointer and the keyboard, your
agents use the same one with [commands](agent-tools.md#use-a-simulator-or-an-emulator),
and [your phone](#on-your-phone) shows it too.

There is nothing to set up. A Mac with Xcode has its simulators here, and any
computer with an Android SDK and its emulator has those: Moonship finds the ones
you made and the ones that run already, whoever started them. On a computer with
neither, none of this shows.

## Look at one

Choose **View ▸ Simulators and Emulators**, or the tab **Devices** beside
**Changes** and **Files** in the panel at the right. The device in front fills
the panel. Those that run stand above it, one press apart, and **All** has the
others: press one to start it.

An agent that starts a device never takes the panel from you. The tab gets a
dot, and the device is in front once you look. Beside its name stands which
session uses it, and a press goes there.

Drag the edge of the panel for a larger screen.

## Use it

- A press is a finger. Drag to swipe, also in from an edge.
- Hold ⌥ (Alt on Linux) for a second finger across from the first, and ⇧ with
  it to move both side by side. On a trackpad scroll with two fingers and spread
  them to zoom.
- Press its screen and type: the keys go to the device while its frame is blue,
  in the letters of your own keyboard. ⌘C and ⌘V copy and paste there. A press
  anywhere else gives the keys back.
- **More ▸ Paste** types what you copied here.
- Drop an `.app` or an `.apk` on it to install it, a picture or a film to put it
  into its photos, a link to open it there.

**Home**, **Lock**, **Rotate** and **Picture** stand under an iPhone, **Back**,
**Home**, **Recents** and **Rotate** under an Android phone. A foldable opens,
half opens and closes there as well.

**More**, or a right press on the screen, has the rest:

| | |
| --- | --- |
| **Open a Link…** | A web address, or a link into your app |
| **Install an App…**, **Apps…** | Install one, open, stop or uninstall those that are there, set what each may use, send one a notification |
| **Save Picture**, **Copy Picture** | The screen with all its pixels |
| **Record the Screen** | A film, until **Stop Recording** |
| **Logs in a Terminal** | What the device writes, or one of its apps |
| **Press** | Recent apps, lock, volume, rotate, shake |
| **Display** | Light and dark, text sizes, contrast, on Android also bold text, animations, touches and layout bounds, and a clean status bar for pictures |
| **Location** | A few cities, or any place by its latitude and longitude |
| **Face ID**, **Fingerprint** | One that is known, or is not |
| **Memory Warning** | Tells the apps that memory is short |

Pictures and films go into Downloads.

## Make one, rename one, empty one

**All ▸ +** makes a new simulator or emulator: choose the kind of device and its
system, and give it a name. A right press on one in the list, or **⋯** beside
it, renames, restarts, empties or deletes it. Emptying and deleting ask first.
What you do here holds in Xcode and in Android Studio as well.

A device goes on when you close the panel, or Moonship, until you shut it down.

## The devices of another computer

In a session on [another computer](bridges.md) **Devices** has that computer's
simulators and emulators, over the same connection: a Mac's simulators in the
window of a Linux computer too. The pictures come as a film whose sharpness
follows the line. Nothing has to be opened to the network for it.

Both computers need Moonship 0.61 or later.

## On your phone

The Moonship app has the devices of your computers as well: open **Devices**
under **+** in a session, or press the device that an agent works with in a
chat. Touch it as if it were in your hand.
[iPhone and iPad](../mobile/README.md#devices) · [Android](../android/README.md#devices) ·
[Türkçe](../mobile/KULLANIM.md#cihazlar).

## On Linux

An emulator needs `/dev/kvm`: your account has to be allowed to use it, on many
systems by joining the group `kvm`. Moonship looks for the SDK in
`ANDROID_HOME`, `ANDROID_SDK_ROOT`, `~/Android/Sdk`, `/opt/android-sdk` and
`/usr/lib/android-sdk`.

The graphics card draws for the emulator where the computer has one and somebody
is signed in at it. Elsewhere, as on a server, the processor does, which takes
several of its cores while something moves.

The devices of another computer are decoded with GStreamer. Its "libav" plugin
does it, or OpenH264, VA-API or NVIDIA's.

## When the screen does not come

- **The screen is off.** The device sleeps: press **Wake**.
- **Its screen does not come.** Press **Try Again**. The device itself goes on:
  Xcode's and Android Studio's own windows show it as before.
- An emulator that ends as it begins says why in its place. Most often another
  program has it open already, the disk is full, or `/dev/kvm` is not allowed.

Moonship runs what shows the devices apart from itself: a fault there ends the
picture for a moment, and never a session.
