# A picture lies on the text printed for it, and the Terminal names Ghostty first

A chat shows the pictures a person gave an agent and those it made. In a Terminal the same conversation said “[Image #1]”, though Claude Code draws them in kitty and in Ghostty. Two things stood in the way. The engine refused the one form of kitty's graphics that agents draw with: an image that is put nowhere on the screen and shown wherever the program prints certain characters for it. And Claude Code asks a terminal for its name, and draws only where the answer begins with one it knows.

- **An image is drawn on the cells that hold its placeholders** (`vt/src/held.rs`): U+10EEEE, with marks for the row and the column, in a color that is the image's number. It is fit whole in the box the program named, its proportions kept, and each cell shows its own part. To the screen these cells are text. They scroll, wrap, are written over and come back from the history as all others do, and the picture with them. The characters are never drawn as letters, and whoever copies, searches or reads the screen gets a blank for each.
- **Asked for its name (XTVERSION), the Terminal answers `ghostty (Moonship VERSION)`.** Programs compare the beginning of the answer with a list, as sites once did with browsers', which is why every browser says Mozilla. The environment says Moonship as before.
- **Two variables speak to agents that ask nobody**: `PI_IMAGE_PROTOCOL=kitty`, since Pi goes by the names it knows, and `CLAUDE_CODE_IMAGE_THUMBNAILS=1`, since Claude Code has its pictures off here and there. A value the person set goes before both.
- **What the Keeper keeps of a screen has the last images put on it, 1 MiB of their data at most.** An agent sends a picture once. Without this it stood empty in an agent that went on through an update or a crash. An agent's own are small, some tens of kilobytes each, since it scales them to their cells. Larger ones are gone after it, as all were: with every image a checkpoint would have tens of megabytes.
- **Phones draw them too, and so does a window that shows a Terminal of another computer.** The image comes in the output itself, so nothing has to be fetched.

## Considered options

- **`CLAUDE_CODE_FORCE_TERMINAL_IMAGES=1`**, with which Claude Code draws whatever the terminal is called. A variable goes on to all that is started from the Terminal, to tmux and to the terminal in an editor, which draw nothing. It does not reach a shell that was open before, nor one behind ssh. The name is asked of the one that draws.
- **Answer `Moonship VERSION` and wait** until the agents have it in their lists. Any answer that did not begin with a known name was refused, also `Moonship VERSION (ghostty)`.
- **Name kitty.** What a program does for kitty alone is more than Moonship has: moving pictures, and images by a file or by shared memory.
- **Draw the pictures ourselves where “[Image #1]” stands**, from the agent's record. It would be a guess on where the agent's lines are, in a program that draws them anew at every key.

## Consequences

- Claude Code draws in its full-screen form alone; in the other “[Image #1]” stays. One that is running has asked already, and draws once it is started anew. In tmux it is tmux that is asked, and nothing is drawn.
- Programs that know Ghostty by this answer take the Terminal for it. timg and yazi draw pictures without being told to. What one does for Ghostty alone and Moonship cannot do is for Moonship to learn.
- A window or a phone with an earlier Moonship shows signs where the picture is, until it is updated.
- Codex draws no pictures in any terminal.
- Images placed relative to others are still refused.
