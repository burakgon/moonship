# A window is told a variable's value for the profile it shows

0.27 set a profile's variables on the Agents page as chips with their names alone: a value was written once and never shown again (ADR-0029), so a value could not be read, nor put right where it stood. Adding one took a button, a field for the name, Return, a field without a label for the value, and Return again, after which the value was gone from sight. Its owner found it very hard to understand and to use. T3 Code, and the other peers, show a variable as a row of a name and a value, both in sight and both changed in place.

From 0.28:

- **A profile's variables are rows of a name and its value**, in the profile's detail and in the form that makes one, with an empty row last to type the next in. A row is changed where it stands, and kept on Return and when it is left, as every field of a profile is.
- **The window asks the computer of the profile it shows for its variables' values**, once for the profile and again when its names change, and for one value alone when its eye is pressed or when it is called anew. It asks only where that computer sets profiles up, as the page asks every change: in the background, the window waiting for nothing. A bridge relays the question as it relays every question of profiles.
- **A value that may be a key is not told with the others**: one whose name has a part between `_` with `KEY`, `TOKEN`, `SECRET`, `PASSW`, `PWD` or `CREDENTIAL` in it, in any case, or a part that is `AUTH` or `PAT`; and, whatever its name, one whose value begins as issued keys do (`sk-`, `ghp_`, `gho_`, `ghs_`, `github_pat_`, `glpat-`, `xoxb-`, `xoxp-`, `AKIA`, `AIza`, `hf_`) or is an address with a password in it (`postgresql://reader:word@host/data`). More is hidden than is a key, as `KEYBOARD_LAYOUT`: a value shown by mistake on a screen others see costs more than a press on an eye. Its row is twelve dots and an eye; the eye asks for that value alone and shows it until it is pressed again. A value typed is shown while it is typed and follows the rule once it is kept.
- **The list every window and phone reads is unchanged**: a profile's variables by their names alone, byte for byte as in 0.27. A phone is never told a value, and neither is a window of a profile it does not show.
- **A variable is called anew in its place**: `rename` keeps where it stands in the file and what it holds.

## Considered options

- **Values in the list**: one listing for everything, and every value of every profile on every phone and in every window, whether it is looked at or not.
- **No value ever shown, as in 0.27**: the value cannot be read or put right, which is what was found hard.
- **Every value told, keys too, dotted by the window alone**: a key would reach every window that shows the profile, though nobody pressed its eye.
- **This one** (chosen).

## Consequences

- The Core answers three more words of `profiles`: `values ID`, with each variable's value or, for one that looks like a key, that it is hidden; `value ID NAME`, with that one value; and `rename ID OLD NEW`, which answers the list as every change does. An earlier Core refuses them as words it does not know.
- A window shows a profile of a computer of before 0.28 as before, by its variables' names: every value dotted, no eye, the name no field, and a value typed replaces the one there.
- `moonship profiles` and the file stay as they were. Nothing set before is lost or written anew.
- A name refused says what a name is: letters, digits and `_`, not beginning with a digit.
