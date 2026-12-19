# A person chooses who hears their words, and a Terminal still never gets a Return

ADR 0040 said two things of talking instead of typing: speech is heard by the Mac's own recognizer, on the device alone; and in a Terminal the words land as one pasted line, never with a Return. The owner has decided against the first. The two products the owner makes, OpenDictate on the desktop and OpenTranscriptor on the iPhone, and both peers, T3 Code and Orca, let a person choose who hears: a model on the computer, a service with their own key, a server of their own, another computer. Moonship alone did not, and Linux had nothing.

From 0.30:

- **Settings › Voice lists who may hear, each row saying where the words go**: Apple Speech (on a Mac, on the device); a Whisper model downloaded to this computer and run on it (ADR 0045); another computer of the person's, which hears with its own models and keys over the connection the window already has; OpenRouter, OpenAI, Groq, Mistral, ElevenLabs and Grok with the person's key; and their own server at any OpenAI-compatible address. The choice is kept per device, in its settings file.
- **Nothing is sent anywhere the person did not choose, and nothing falls back to another place.** Where who was chosen cannot hear, the field says why and offers Settings.
- **A key is kept in the login keychain on a Mac and in a file only its owner may read on Linux**, never in the settings file, never sent to a phone, never drawn after it is saved. A service is called through the system's own `curl`, the key on its standard input, never in its arguments.
- **Words come as they are said where the hearer can** (Apple Speech, a Whisper model fast enough), and once the person stops where it cannot (every service); the strip under the field says which. A recording a service could not hear is kept for Try Again.
- **Tidying is the person's**: as heard, without filler words, or rewritten by a model of a service of theirs, with the words as heard one press away.
- **Linux has the whole of it**, recording through the system's own recorder (`pw-record`, `parec` or `arecord`).
- **In a Terminal the words are typed at the cursor as one pasted line, never with a Return**, whoever hears them. This half of ADR 0040 stands.

## Considered options

- **The Mac's recognizer alone** (ADR 0040): the owner's own products and both peers offer more; Linux has nothing.
- **Services alone**: the sound of a person's work leaves the computer, under a key they must pay for.
- **Falling back to another hearer when the chosen one fails**: words sent somewhere the person did not choose.
- **This one** (chosen).

## Consequences

- ADR 0040's first half is replaced; its second half, the Terminal's, stands.
- The settings file gains `voice-hears`, `voice-models`, `voice-server`, `voice-microphone` and `voice-tidy`; a Linux file has talking's lines too.
- Another computer answers `Request::Voice` through its bridge, beside its Core: what it can hear with, a recording to hear, its services' models, a key given to it. A Moonship before 0.30 answers that it does not know it, and the window says to update it.
- The far end of a Bridge serves the requests about talking only to a sender that says it judges them (`MOONSHIP_BRIDGE_GATES`, from 0.30), where a program inside a Terminal is refused before they leave its computer. A sender before 0.30 judges none of them, so it is told to update Moonship rather than served.
- The key of the person's own server is kept with the address it was given for, as one item, and is sent to that address alone. On a Mac, where the item sits in the keychain, a program that changes the settings file cannot send it elsewhere; anywhere, an address changed by mistake does not take the key with it. On Linux the item sits in a file that a program of the same person can also write: there the binding is no barrier to such a program.
- What only a person may do with keys, models and locked variables rests on Moonship telling a person from a program in a Terminal, and that has a limit. A program is told by its processes: it is one wherever a Keeper of any Moonship stands above it, whatever runtime folder it names, or wherever its session or its terminal is a Terminal's. A program that leaves all of these on purpose, with a new session and a double fork, `launchctl`, `systemd-run --user`, `at` or cron, is taken for a person, as it has been since 0.28. Closing that needs a secret only the App holds and never puts in a Terminal's environment, which this release does not have. So a locked variable is kept out of the profiles file, out of every answer to a window, a phone or a program, and away from a program that only asks; it is not kept from a program that sets out to escape its Terminal, nor from the agent the profile starts, which is given its value.
- A second limit: what the Core itself starts is no Terminal's and passes for a person, as it has since 0.28. Among it are the Git hooks of a repository a person allowed to run them: once they are allowed, a program in a Terminal that edits `.git/hooks` has its words run by the Core, and from there it may ask what only a person may. Allowing a repository's hooks trusts whatever can write to that repository.
