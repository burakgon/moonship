# Simulators and emulators stand in Moonship, and one process of a computer shows them to everybody

An agent that works on an app tries it on a simulator or an emulator, and what it did there stood in another program's window, or in none where it was started without one. The person saw it only on the computer that ran it, with that window in sight. A phone could have the simulator's window as one of a Mac's screens (ADR-0011): a film of a window, which had to be open, with a tap that moved the Mac's pointer. An emulator on a Linux computer was seen by nobody.

So a device is a thing of Moonship's own now, like a Terminal: it stands beside the session, in the hand of whoever wants it, and there is one of it for everybody.

- **Devices is a tab of the right panel, beside Changes and Files,** where the computer of the session in front has any. The device in front fills the panel, those that run are one press apart, and all others are in a list. It is the device's own screen, not a picture of a window, so none has to be open.
- **Nothing is set up, and nothing is taken over.** Moonship shows what Xcode and the Android SDK have, whoever made or started it, and makes, renames, empties and deletes devices as those do. A device goes on when the panel closes and when Moonship quits.
- **One process of the computer has all of them:** `moonship devices keep`. The window, a phone, another computer, a command and an agent's tool come to its socket with the same words and see the same screen. The first who comes begins it, and it ends a while after the last has gone. The Core and the windows wait for nothing of it and do not end with it.
- **What reaches into Apple's side is a program of its own,** `moonship-simulator`. It uses names that Apple documents nowhere, for the list of the simulators, for the memory a display is drawn into and for what stands on it in words, and any new Xcode may change them. A fault there ends that program, which is begun again, and never a window or a session. Nothing of Xcode's is changed for it.
- **To the simulator Moonship is a touch screen, a keyboard and the buttons at the side.** A small part of that program runs inside it for this, begun by Xcode's own `simctl`. So several fingers can touch it, a swipe comes in from an edge, no app has to be prepared, the Mac's pointer stays where it is, and macOS has no permission to ask for.
- **An emulator is spoken to as Android Studio speaks to its own,** over the channel it opens on its computer alone, with the word it wants for that. Its pictures come into a file in memory. What that takes of HTTP/2 and protobuf is written out here, and no library came for it.
- **Near, no picture is encoded.** A window on a Mac has the helper's layer in its own, and one on Linux draws from the emulator's file. A device that stands still costs nothing.
- **Far, it is a film that follows the line.** It is H.264 in the packets in which a phone has had a Mac's screens before, made by the Mac's encoder, or by the emulator's own where there is none. Whoever looks says of each picture that it was seen, and from that the computer knows how long the way is and what it carries. It makes the pictures lighter, then smaller, and keeps none waiting in the line, since a picture that waits is a finger that is ahead of its screen.
- **It takes the connection that is there:** a stream of its own beside the sessions to another computer and to a phone, or a command over SSH. No port is opened for it, and a phone has the devices of a computer it reaches through another one too (ADR-0071).
- **An agent uses the very device the person sees,** with `moonship device` or four tools over MCP. It reads the screen in words from the system's own tree for screen readers, taps what it names, and measures in points as an app's code does. What it uses says which session that is, over the device. When it starts one the panel stays as it was, and the tab gets a dot (as for its pages, ADR-0089).
- **A person and an agent may both touch it.** Nobody has to take it over first, and nothing is locked.

## Considered options

- **Film the window of Apple's Simulator and of the emulator, as Screens does.** The window has to be open on that computer, macOS asks for the right to record the screen and to move the pointer, there is one finger, and a computer that nobody sits at has no window.
- **Put their windows into Moonship's.** Neither system lets one program put another's window into its own. Android Studio can, because its emulator is told to draw for it, and that is the way taken here.
- **A server for each kind of device and its page in the browser beside the session.** Several are good, and two showed how Apple's side can be reached: parts of serve-sim and idb are in the helper, with their licences. But each is one more thing to install, stands on an open port of the computer, serves one system, and a phone's app or an agent on another computer has nothing of it.
- **A test runner on the device, as WebDriverAgent or Appium's is,** for what stands on the screen. It is an app of its own that has to be built and put on each device, begins after half a minute and is in the way of what is tried.
- **All of it in the window's process.** A changed name in Xcode would end every window, and a phone or an agent would need one open.
- **All of it in the Core.** The Core keeps the sessions, and nothing that may fall belongs into it.
- **This one** (chosen).

## Consequences

- A new Xcode can take the pictures, the touches or the words of the screen away until Moonship is brought up to it. A test tries the packed program with the Xcode at hand before each release. Where it fails for somebody, the panel says what does not come, and the device goes on in Xcode's own window.
- Whoever may type into a computer's Terminals from another device may use its simulators and emulators from there as well. There is no second permission.
- An emulator on Linux is drawn by the graphics card where somebody is signed in at that computer, and by its processor elsewhere, which is several cores while something moves.
- Both computers need a Moonship of this version. An older one there is told by its sentence, not by an empty panel.
- Real phones on a cable are not among the devices. They want a trust of their own and other ways, and wait for a decision of their own.
