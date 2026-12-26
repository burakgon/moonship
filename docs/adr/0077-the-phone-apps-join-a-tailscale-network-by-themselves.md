# The phone apps join a person's Tailscale network by themselves

Who wants to reach a computer from outside its network has it on Tailscale, and until now needed Tailscale's own app on the phone, too: another app, a VPN that the system asks about, and one that has to be on whenever Moonship is used, in place of any other VPN. For many this is the step at which they stop.

Tailscale's library runs as a device of a network in a program's own process (`tsnet`). So the phone app is such a device. A person presses **Sign In to Tailscale**, signs in on Tailscale's page, which closes by itself, and the computers of that network are reached from anywhere. The system knows of no VPN, and nothing else of the phone goes through it.

- **One module for both phones** (`tailnet/`, Go). It has the library with only what this needs, how it stands as one state with a number, and what an app does: start, stop, sign out, wait for a change, and connect. Android's connections are Go already and dial through it in the same library. The iPhone has it as an archive of C functions (`tailnet/ios`).
- **On the iPhone a connection goes through a door.** Apple's QUIC, NIO and Mosh take an address to connect to and nothing else. So the module opens a port of 127.0.0.1 that leads to one port of one computer, for one connection, and closes with it. For datagrams it takes only the sender that came first, and drops one that is larger than the network carries, so that QUIC finds the size that arrives. Another app that came to a door in that moment would stand where any device of the network does: before a computer that asks who it is.
- **Its way is tried first, and is never the only one.** An address of the network (100.64.0.0/10, fd7a:115c:a1e0::/48, a name of `ts.net` or of the list) goes through it while it is on. While it is starting that is waited for. Where a person has something to do first, or the network has no such computer, the phone's own way is tried as before: Tailscale's app may be there as well, and a second network of the person's.
- **What is kept is sealed.** The state holds the device's keys. It lies in one file, sealed by AES-GCM with 32 bytes that the system's keychain or keystore keeps, on this device alone and in no backup. A phone that is restored elsewhere signs in anew, and two phones are never one device.
- **Signing out is told to the network**, also where it was switched off: it is started once more for that. Where the network cannot be reached, the app says that it lists this phone until somebody removes it there.
- **What a person has to do is said in plain words**: that somebody has to approve the phone, that Tailnet Lock wants a signature, with the line that gives it, or that the sign-in has run out.
- **It lists the computers of the network**, so nothing has to be typed to add one. Before, a computer that was connected had to read that list out, or a person saved it to a file there: the file is gone, and the reading remains for who has not signed in.
- **Nothing is sent to the library's makers** but what the network itself needs: its logs are switched off.

## Considered options

- **Leave it to Tailscale's app.** It works, and still does. It costs a second app, a VPN permission and the phone's one place for a VPN.
- **A VPN of Moonship's own** (Network Extension, VpnService). It would carry other apps, too, which nobody asked of it, and takes the same place.
- **A relay of Moonship's own.** It would need a server that somebody runs, and an account with it. Moonship has neither.
- **A proxy in the app (SOCKS) instead of doors.** Apple's QUIC takes no proxy for datagrams that a program can stand behind.

## Consequences

- The iPhone app is some 20 MB larger, Android's as much for each processor. Go is needed to build the iPhone app; Android needed it already.
- On the iPhone it rests with the app. Back in front it is told so, looks for its ways anew, and the connections that waited are tried at once. On Android it stops a minute after the app is out of sight, unless a computer is connected.
- It speaks to a network by Tailscale's server. A server of one's own (Headscale) and subnet routes have no field yet.
- The tests run against a network of their own on this computer (`tailnet/lab`), with Tailscale's own test server. No account is used.
