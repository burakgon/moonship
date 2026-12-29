# A computer stays awake while its agents work

An agent that works for an hour is left alone for an hour: that is the point of it. A laptop on its own goes to sleep after a few minutes without a key pressed, and the agent stops in the middle of its turn. People kept a `caffeinate` running in another tab, or changed the system's settings and forgot to change them back.

From 0.26 the computer that runs an agent keeps itself from idle sleep while the agent works.

- **While any agent of a computer's Terminals works, and a minute after the last one stopped.** The minute keeps the pause between two turns from ending the hold and starting it anew.
- **With the system's own tool**: `caffeinate` on macOS, `systemd-inhibit` on Linux, as one child that holds until it is ended or Moonship ends. Where the tool is not there, nothing holds.
- **Idle sleep only.** The display may sleep as it does, and a closed lid or the person's own Sleep still sends the computer to sleep.
- **A chat's own program holds while its turn runs**, since a chat outlives its Core's update.
- **Starting and ending the hold never waits in the Core's loop**: a thread of its own does it, and the Core only tells it whether an agent works.
- **It is told**: the bar at the bottom shows a cup exactly while the computer in front is kept awake.
- `awake = agents | off` in the settings, “Keep awake while agents work” in Settings, and the cup's menu.

## Considered options

- **Awake while Moonship runs**: Moonship runs for weeks, so the computer would never sleep.
- **A switch that the person turns on and off**: one more thing to remember, and the one that is forgotten at night.
- **Nothing**, as before: the agent stops when nobody watches.
- **This one** (chosen).

## Consequences

- It is on by default. A laptop on battery stays awake as long as an agent works there.
- An agent that waits for an answer does not work: the computer may sleep while it waits, and the question is there when it wakes. A question that went to a phone keeps it awake for half an hour more, for the answer (ADR-0086).
- The hold is each computer's own: a window that shows another computer keeps neither of them awake by showing it.
