# Speech is heard on the Mac alone, and never presses Return in a Terminal

Its first half, that speech is heard on the Mac alone, is replaced by ADR 0047 (0.30): a person chooses who hears. Its second half, the Terminal's, stands.

0.29 lets a person talk instead of typing: into a chat's field, the New workspace page's field, or a Terminal. T3 Code hears speech with a model it downloads, through a cloud service with a key of the person's (OpenAI, Grok, OpenRouter, ElevenLabs), or with Apple's recognizer on macOS 26. Orca downloads models of its own, or sends the audio to OpenAI's cloud.

What a person says to their agents is their work: code, names of customers, things not yet public. And a Terminal runs what it is given: a word heard wrong, followed by a Return, is a command run.

From 0.29:

- **Speech is heard by the Mac's own recognizer, on the device alone** (`SFSpeechRecognizer` with `requiresOnDeviceRecognition`). Nothing is downloaded by Moonship, no key is asked for, and no sound or word is sent anywhere.
- **macOS asks for the microphone and for speech recognition the first time the person talks**, never before. Refused, the microphone turns amber and opens the page of System Settings where it is allowed.
- **The words stand where the person was typing, to be read before they go.** In a chat they wait in its field: Return sends them, and Send when I stop, off at first, sends them as the talking ends.
- **In a Terminal the words are typed at the cursor as one pasted line, never with a Return**, whatever the settings say. Return while talking only stops; the line waits for the person's own Return.
- **Linux has no recognizer of the system**, so there the button, the key, the menu item and the settings are absent.

## Considered options

- **A cloud service**, as both peers offer: the sound of the person's work leaves the computer, under a key they must get and pay for.
- **A model Moonship downloads**, as both peers do: hundreds of megabytes, and a runtime for it that Moonship does not have (ADR-0001).
- **Apple's newer SpeechAnalyzer**: callable from Swift alone, where the rest of Moonship's calls to macOS are made from Rust. The older recognizer's on-device mode is whole.
- **The same Send when I stop in a Terminal**: a heard word followed by a Return is a command run unread.
- **This one** (chosen).

## Consequences

- A language is heard only where macOS has it for dictation on the device; the person adds it in System Settings › Keyboard › Dictation, and Moonship says so.
- How well it hears is macOS's. Names the person adds in Your words, and the names of their projects and workspaces, are told to it to expect.
- A Linux computer's settings file has none of the six `voice` lines.
