# A Plugin has a screen of each project, told step by step, and its buttons name only what it has

ADR-0081 gave a Plugin a panel of rows beside a project. A sweep of post-quantum-migrate is an hour of work of an agent over some two hundred technologies, and the panel showed only what came of it, once it was over; the agent's Terminal was the only place to see what it was doing, and its report was an HTML file one opened oneself. D16 had planned a page of the Plugin's own in the window, with a bridge of JavaScript to Moonship.

From 0.49 a Plugin has a screen of each project that Moonship draws, as it draws the panel.

- **A run is told step by step, by whoever runs it.** `moonship plugin begin <id> [--by <who>]` begins a run anew for the project of the folder it is asked in; `step <id> <step> <state>` with `--label` and `--detail` tells a step as `waiting`, `running`, `done`, `failed` or `skipped`; `finding <id> <json>` tells what it found, one with the id of another in its place; `end <id>` ends it. A script of the Plugin and an agent told its skill say the same words, at the same time if they like. The skill says them only inside Moonship, and works as before elsewhere.
- **A run is a file of lines, each appended in one write.** Two that tell at once lose nothing, and no lock is needed. It is kept beside the Plugin's data of the same project, apart from its values, and only the last run is kept. A run of more than 1 MiB is told no more until it begins again.
- **What is read of it is capped and cleaned**, as the panel's rows are: 300 steps, 500 findings, a title of 200 characters and a detail of 2000, no control characters. Any program here can write it.
- **A finding's buttons name only what the Plugin has**, as any program could write one: `run` a command of its manifest with at most 200 characters of input, `ask` the chosen agent with a skill of its manifest, `copy` the words shown, `open` a file of the project by a path in it, `link` an http(s) address, and `page` an HTML file of the Plugin or of the project's `reports/`, in Moonship's browser. `moonship plugin finding` refuses any other; the window reads none other; each is checked again where it is done, by the Core of the computer of the folder, and `run` still only while the Plugin is as it was allowed.
- **Its screen is Moonship's own**: a head with Sweep and the agent, or the script, that runs it; the steps as a list of things to do, the one at work turning; the findings by tone, each with its evidence and its buttons; under them the rows its panel keeps, as the last report.
- **The screen stands in the panel beside the Terminals**, narrow, while its Plugins side shows: the first Plugin that is on and names a screen has it there, of the project in front. See All, Search and the actions' menu open it whole in the window's middle, for what the panel cuts short.
- **An agent the screen starts is a Chat in front**, where it has one here, with `--chat` in the Plugin's word: what it does and asks is seen and answered there, while the panel beside it tells its steps. The screen in the middle steps aside for it. Claude Code is told the skill by its slash, any other agent in words; an agent with no Chat here starts in a Terminal.
- **A run is read by its screen alone.** A step is no change of the list of projects, which every window and phone reads whole. The screen, in the panel or whole, asks the computer of its folder for the run with `projects plugin-run`, every 0.7 seconds while it goes on and every 3 otherwise, with the stamp it has: the answer is `same` where nothing changed.
- **An HTML page of a Plugin opens in Moonship's browser, from the computer that has it.** A small server on that computer's loopback serves the files a `page` may name, and nothing else, under a path no other program knows; the page goes out from there as every page of that computer does (ADR-0073).
- **Commands still run in Tabs of their own** (ADR-0080): the screen is where they are seen, not where they run.

## Considered options

- **A page of the Plugin in the window, with a bridge of JavaScript** (D16): its own drawing, its own script that has to be trusted with what the bridge gives, and a second way of doing what Moonship's own drawing does.
- **Moonship runs a Plugin's scripts itself and reads what they print**: no Terminal to look into, and an agent would still need words of its own.
- **The run as a value of the Plugin's data**, set whole each time: two that tell at once lose what the other told, and every step would be a change of the list of projects.
- **Buttons that run what a finding says**: any program here could write a button.
- **This one** (chosen).

## Consequences

- A Plugin's HTML that loads anything but its own files loads it from the network of the computer that has it.
- A finding's `open` and `page` name paths relative to the project or the Plugin; one that leaves them is not read.
- A run and a page of a folder on another computer are answered by the Bridge that serves it there, whose page server lives as long as that Bridge. This is not tested yet.
- A Moonship of before 0.49 knows none of these words: a skill that tells its steps there fails quietly, as it only tells them inside Moonship.
