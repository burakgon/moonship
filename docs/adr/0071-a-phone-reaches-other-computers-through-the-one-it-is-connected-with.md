# A phone reaches other computers through the one it is connected with

A person had connected several computers with each other, and their phone had one of them. Each phone had to be connected with each computer by itself: a code on a Mac, an address, a password and a host key on Linux. And a computer knew its phones by the hash of a certificate, so that of two phones in its list nobody could tell which was which.

Now a phone says who it is, and a computer lends it the ways it has itself.

- **A phone has an id and a name.** Its app makes the id once, and tells it with its model on every connection. The computer keeps a record of each phone under that id: what it is called, when it was here, and which computers it reaches through this one. Moonship Direct's own list stays what decides who gets in at all; the record says who that is.
- **One question, one answer.** `moonship network phone` reads what a phone says and answers what it reaches. A phone over SSH runs it itself, and Direct's listener runs the same for a phone whose certificate it has verified. So every decision is made in one place, in Rust, on both systems.
- **`moonship bridge through NAME` is the way.** It is a connection of its own over SSH, with the very arguments of the link to that computer: its saved address, its key, its host key. What goes over it is between the phone and that computer, from the first byte of the greeting: this one reads none of it. A phone that reached that computer itself before speaks the same with it.
- **A way that stands is no promise.** Every 0.4 seconds it looks whether the phone may still have it. A phone that is removed, or loses that computer, is off it within a second, also in the middle of a word. So is one whose record cannot be read: that is never taken for "all".
- **A person decides, and a program does not.** What a phone does is done by the person who holds it. A program in a Terminal is refused both commands, by where it runs, as with everything that only a person does.
- **An agent asks, and a person allows.** `moonship network connect` in a Terminal changes nothing. It leaves a question that the window and every phone that is here read. Whoever answers first answers for all, and it is that answer which makes the change: so it counts also where the agent's command has ended meanwhile, as many end one after a minute or two. The same question stands once, however often it is asked. Nothing is allowed by silence, and a No holds for ten minutes for all that was in the question.
- **"All" is a word of its own.** A phone that has all computers has the one that is added next year. A name that leaves this computer's list leaves the records too, so that another computer that gets the name later is not lent by an old press. Nor is "none" what stands before anybody has decided: a new phone's record says nothing of computers, which gives it none, and by which a person can still be asked.
- **A removed phone stays removed.** Direct lets it in no more. Over SSH it still signs in, as its key or its password is the account's and not Moonship's to take back; the record then says that it was removed, it is answered nothing but which computer this is, and only a person's press on it makes it known again. The question before **Remove…** says that of a phone that ever came that way: who lost it changes the password or the key too.

A phone with a Terminal on this computer could always reach what this computer reaches: it had only to type `ssh`. The way through makes that plain, countable and revocable, and gives nothing new.

## How a phone learns that something changed

The list of projects, which every phone reads again whenever it changes, has a number in it that is another one after each change that concerns a phone: a computer that came, went, answers or no longer does, a press on the computer, a question that waits. The phone then asks once. Nothing asks over and over, and a computer whose list has no number is an older one.

## On a Mac, over SSH

What sshd begins on a Mac has neither the keychain nor the agent by which the link signs in. There the way is begun by the Core, in the person's login, as a far end is (ADR-0067), and what sshd began carries its bytes. Over Direct it is begun by the App, which is in that login already.

## Considered options

- **Forward the port of the other computer's SSH server**: the phone would sign in there itself, with a host key to compare and a password to type for each computer, which is what a person did not want to do.
- **Put the phone's key on every computer**: then it reaches them while this one sleeps, but a press on one computer writes into `authorized_keys` of all others, and a phone that is lost has to be taken out everywhere. It can come later, beside this and on its own word.
- **Open the way over the link that stands already**: one connection less, but a second protocol inside the first, which an older Moonship over there would not know, and a phone's large download would hold up the window's keys.
- **Let the window hand out the bytes**: it has the link in hand, but a phone works while no window is open.
- **A connection of its own for each stream, by the link's own arguments** (chosen).

## Consequences

- Each stream signs in once more: about as long as the link took. One that sshd drops at its door, as it lets only some knock at once, is tried again for as long as a link would wait.
- The computer in between has to be awake. Where it is not, the phone says so once, and that the others are reached through it.
- Any Moonship on the other computer will do, also one of long ago: it is spoken to as by a phone that came itself. Which web servers run there is asked of its shell, so that this is true of them too.
- Screens and the pointer do not go this way. They are Direct's alone.
- What the phone sees of the other computer is what this computer's account may see there.
