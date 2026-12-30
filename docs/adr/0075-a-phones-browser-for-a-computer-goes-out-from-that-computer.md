# A phone's browser for a computer goes out from that computer, and a link asks which browser

A press on a link in a chat or a Terminal asked, on a phone, where the page should open, and neither answer was of use. “Open on This Phone” opened a browser of Moonship's own, over the phone's network, in which one was signed in nowhere, and a server on the computer needed a second yes, to a tunnel. “Open on Studio” opened the page on studio's screen, where nobody sat.

To ask is right: only the person knows whether they want the page as their phone opens it, or as the computer would. So the question stays, and its answers are **two browsers, both on the phone in hand**.

- **Open on This Phone** hands the link to the system, as any other app does. It opens in the app that it belongs to or in the person's own browser, where they are signed in.
- **Open via Studio** opens it in studio's browser on the phone. A web view of the phone draws the page, and everything the page loads goes out from studio: its network and its VPN are those that are reached, and a name is looked up there. The address bar says so. It is offered while studio is away too: the page waits for it, says that it is not connected, and comes by itself once it is.
- **A page of the computer itself is not asked about.** `localhost`, any name that ends so, `127.0.0.1`, `[::1]` and `0.0.0.0` in what studio shows are studio, and no other browser has that page. It opens at once.
- **The way out is a door on the phone's loopback**, as the window has one for each computer (ADR-0073): a SOCKS server that is told names as names. Another app of the phone could find it, so who comes has to know a name and a password that are made anew each time the App starts; where the system can give a web view neither, only connections of the App's own process are let in. No page is made before its door stands, and none goes out another way because of a failure.
- **A web view asks the phone itself for `127.…` and `[::1]`**, whatever its proxy, and some do for `localhost` too: an iPhone's asks the door for that one. Each such port gets one on the phone that leads to the computer's: the same number where that is free here. The door knows these numbers as well, so that both ways end at the same server. The address in sight is always the computer's. While a page of the computer is open, the other servers that run there have their ports here too, so that a page that asks its own API at another port finds it.
- **On the wire it is one connection to a host and a port.** By a sign-in it is SSH's `direct-tcpip`. By Direct it is channel 14: `{"host","port"}`, answered with a byte, 1 for “it stands”, 0 for “not allowed”, 4 for a name that leads nowhere and 5 for a place that does not answer, and then the bytes as they are, until each side has said its last: the other hears so at once, since not every answer tells how long it is. Through another computer it is `{"computer","what":"reach","host","port"}`, or `moonship bridge through NAME reach HOST PORT`. A host is 1 to 253 letters, digits and `.-_:` and does not begin with `-`: it becomes a word of a command.
- **A computer whose Moonship is of before this** gives the pages of its own servers as it did. For any other place the page says to update Moonship there.
- **Sign-ins are kept on the phone, one set for each computer**, apart from every other computer's and from the phone's own browser. **Clear Browser Data…** on the computer's page signs every site out, and all of it goes as the computer is removed.
- **A sign-in that a program of the computer began finds its way back by itself.** Such a link names the address that the browser is sent to at the end, a port of `localhost`. By way of studio that is studio. In the person's own browser it is the phone: so the phone listens at that very port for as long as the sign-in is open, and leads it to studio's, as the window does for another computer (`app/forwards.rs`). An iPhone puts an app to sleep that is behind another, and its ports with it: there the system's sign-in page opens over Moonship, which knows the person's sign-ins as Safari does. Android lets an app go on behind another for three minutes, and what is connected without Moonship there is held as long, until the person is back: the agent that waits would end with it.
- **Who gets in may open pages.** A phone that is let in has a Terminal, which reaches no less than a page does. On a Mac the switch for it is on unless somebody turned it off. The one that let a phone open links on the Mac's screen went with the answer that used it.

## Considered options

- **Leave out the question** and open every link one way. The person's own browser has their sign-ins and not the computer's network; the computer's has its network and not their sign-ins. Nothing in a link tells which one is needed.
- **Open the page in the browser of the computer, and send pictures of it to the phone.** Each touch would be as far away as the computer.
- **A port for each server of a list**, as it was: it leads to nothing but the computer's own servers, and a page that names another address breaks.
- **A VPN profile on the phone.** It would take the whole phone's traffic, and ask for a permission that has nothing to do with a page.
- **Safari's own view inside the app.** It knows no sign-ins of Safari's since iOS 11, and cannot be led through a door.

## Consequences

- A page loads over the line to the computer and from there: a computer on a slow line has slow pages.
- At most 48 connections are open at once, 24 through another computer. A web view keeps connections that it does not use, so for one more the one that was quiet longest is closed.
- What a page sends by UDP is not led this way. Pages do without HTTP/3, and WebRTC is taken from them, since it would go out from the phone past the door: a page that makes calls cannot make them here.
- An address that is typed without its scheme goes by `http` where hardly anything has a certificate: at a number, a name of one word, or one that ends in `.local`. Every other goes by `https`.
- Android has one way out for all web views of an app. The pages of one computer load at a time there: those of another are put away, and come back as they are seen.
- Two apps cannot listen at one port: where another app of the phone has the port that a sign-in comes back to, Moonship says so and names the other way.

## Addendum, 2026-12-31 (0.59): one set of sign-ins for each profile

The phone keeps sign-ins for each browser profile of a computer, where it kept one set for the computer ([ADR-0088](0088-a-person-chooses-a-pages-browser-profile-and-which-agents-may-use-it.md)). The way out stays one for the computer.
