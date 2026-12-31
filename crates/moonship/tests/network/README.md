# What a phone and a computer say to each other

One sample of each message in `src/network/message.rs`, where every field is
explained. The tests of the computer's program, of the iPhone's app and of
Android's read these files, so a change of one is a change for all three.

A message is sent behind its length: four bytes, the most significant first.
A field nobody knows is skipped, and so is a value nobody knows of a field
that is known. A number is at most 2^53, `revision` among them: more than 32
bits hold.

| File | What it is |
|---|---|
| `phone.json` | The phone's message, with all it can want in `do` but `forget`. `link` is the phone's key on the road (ADR 0087), without an older app: by that it comes in from then on. |
| `phone-least.json` | The least it says: it only asks. |
| `phone-later.json` | From a later app: of its five wants two are known, `{"use":["studio"]}` and the No to question 8; its `kind` counts as `phone`. |
| `phone-again.json` | One press on Connect Again, on a phone that was removed there: it is known again, and has these computers, in this order. Where a computer cannot be given, the phone is known all the same, and `failed` says why (`answer-failed.json`). |
| `phone-forget.json` | A person removed that computer on the phone: the computer forgets the phone, as if it had been removed there. It is said last. The answer is `answer-removed.json`, and comes before the connection ends. Said again it is no fault, and has the same answer. A phone forgets nobody but itself. One that a person adds that computer to again says `{"join":true}` first. |
| `answer.json` | The computer's answer: one computer that is reached, one that does not answer now, one that a person disconnected and that was never reached (it has no `id`), and a question about another phone. `link` in `here` is how the phone finds this computer on the road from now on: missing where the phone told no key, where this computer has no such way, and where that takes longer than a moment, in which case it is told the next time. |
| `answer-alone.json` | From a computer that is connected with no other. |
| `answer-failed.json` | One thing the phone wanted could not be done. |
| `answer-removed.json` | To a phone that was removed on that computer, or has itself forgotten there: no `you`, no `computers`. Only `{"join":true}`, which a person's press sends, makes it known there again. |
| `answer-later.json` | From a later computer: a `kind` nobody knows is drawn as a desktop, a `state` nobody knows counts as `away`, the rest is skipped. |
| `through-terminal.json`, `through-files.json`, `through-web.json`, `through-reach.json`, `through-servers.json`, `through-devices.json` | What opens channel 13. Over SSH the same is said as `moonship bridge through NAME [files \| web PORT \| reach HOST PORT \| servers \| devices] --phone ID`. |
| `through-refused.json` | What follows the `0` on channel 13. Over SSH the sentence is on stderr, and the exit status is 1. |
| `servers.json` | What `servers` answers after the `1`, as channel 9 does. |
| `who.json` | How a phone says what it is while it is being connected over Direct, and what may be shown of a name. See below. |
| `list.json` | A list of projects as a phone reads it: `network` in it is the `revision`, missing with an older Moonship. |

## While a phone is being connected over Direct

The Mac shows a code, the phone reads it, and both show six digits. For the
person who compares them the phone says what it is, where both ends know how:

1. The phone offers two protocols in its handshake, `moonship-pair-2` and
   `moonship-pair-1`, in this order. An older end of either kind knows only
   the second, and then everything is as it was.
2. The phone sends the invitation's nonce and its public key (32 + 65 bytes),
   reads the challenge (32), and sends its signature (64). The text that is
   signed begins with `moonship-pair-1` in both protocols, so the digits are
   made the same way.
3. Only where `moonship-pair-2` was agreed on, one message follows right
   behind the signature, behind its length as every other: `says` of
   `who.json`, 1 KiB at most, `kind` being `phone`, `fold` or `tablet`. The
   Mac waits for it, and shows the digits then.

The name is a claim until the digits are confirmed. `names` of `who.json` says
what may be shown of one: letters that show nothing or turn the text around
them are gone, spaces, tabs, line ends and control characters between words are
one space, there is none at either end, and it is 64 characters at most. The
phone does this before it says its name, and the Mac again with what it hears.
Where nothing is left the Mac says "your phone".
