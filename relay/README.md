# The relay for alerts to a closed phone

Once Moonship is closed on a phone, only Apple or Google can reach it, and
they take an alert for an app from its maker alone. This is that maker's part:
a small worker that hands on what a computer sends. The computer locks each
alert with a key that only the phone has
([ADR-0086](../docs/adr/0086-a-computer-sends-its-alerts-itself-through-a-relay-that-cannot-read-them.md)),
so the relay cannot read any of them.

## What it sees, and what it keeps

| | |
|---|---|
| It sees, of each alert | the network address of the computer that sends, the phone's token for the moment of sending, the time, which of three sizes the box has, whether it rings, and a mark by which one alert takes the place of another |
| It sees, about once a day as Moonship is opened on a phone | that phone's network address beside its token, and whether Apple or Google gave the token |
| It cannot see | what an alert says, which agent, project or computer it is about, what the computer or the phone is called, and who anyone is |
| It keeps | its own keys, and for a minute how often an address was rung and a network asked. No account, no database, no log |

Cloudflare runs it and could see the same. Apple and Google get the locked
box, the mark and the words "News from an agent".

An address is the phone's token, locked with a key that only the relay has: it
need not remember one. It is good for 90 days, and a phone gets a new one as
Moonship is opened there. Whoever stole one could ring that phone with those
words, ten times a minute at most, until it ends.

The words themselves are the relay's own. Whoever runs it, or has its key for
Apple or Google, could put any others on a phone whose token they noted, under
Moonship's name. They still could not read an alert, or make one that the
phone's key opens.

## Put it up

Apple and Google take alerts for an app from the team that signs it. So the
relay goes with a build of the phone apps: its address is a setting of the
build, and no field in Settings.

You need, in this order:

1. **The relay's own key**: `openssl rand -base64 32`. It opens and makes
   addresses, and reads no alert.
2. **Apple's push key.** At developer.apple.com, under Certificates,
   Identifiers & Profiles › Keys, add a key with **Apple Push Notifications
   service (APNs)** for both Sandbox and Production, and for this app alone
   where the page lets you choose. It can ring the apps it is for, and do
   nothing else in the account. The `.p8` file can be loaded once. Note its Key
   ID, and the Team ID under Membership details. The app's own identifier needs
   **Push Notifications** under Identifiers.
3. **Google's service account.** At console.firebase.google.com, add a
   project and in it the Android app with its `applicationId`. Project
   settings › Service accounts › Generate new private key gives a JSON file.
   Under Cloud Messaging the API (V1) must be enabled. The file opens the whole
   project, so keep nothing else in that one.
4. **An account at Cloudflare, and a domain of your own in it from the
   start.** The free plan is enough for the alerts: it takes 100,000 requests a
   day, each alert is one, and each phone asks for an address about once a day.
   But the relay's address is in every build, anyone can ask there, and what
   the relay refuses is counted as well. One computer could use up the day in
   minutes, and no phone would hear anything until midnight UTC. On a paid plan
   it would cost. So, before the first build:
   - Give the relay a name of that domain, such as `alerts.example.com`, and
     the build that name. It can lead elsewhere later without a new build.
   - Put a rate limiting rule before that name, among the domain's Security
     rules: a network address that asks more than 10 times in 10 seconds is
     blocked for 10 seconds. What the rule stops never reaches the relay and is
     not counted, and what it lets through from one address stays under 100,000
     a day.
   - Have yourself told how much it is used, under the account's Notifications,
     well before a day's requests are gone.

Then, in this folder:

```sh
npx wrangler login
npx wrangler deploy
npx wrangler secret put RELAY_KEY
npx wrangler secret put APPLE_KEY < AuthKey_XXXXXXXXXX.p8
npx wrangler secret put APPLE_KEY_ID
npx wrangler secret put APPLE_TEAM_ID
npx wrangler secret put APPLE_APP          # PRODUCT_BUNDLE_IDENTIFIER in mobile/project.yml
npx wrangler secret put GOOGLE_ACCOUNT < service-account.json
```

Nothing of these goes into a file of the repository. Cloudflare keeps them as
secrets of the worker and shows them to nobody again, you included: have a
copy of your own where you keep passwords. Without Google's, or without
Apple's four, the relay serves the other phones alone. Until all is set, it
answers with the name of what is missing.

`wrangler deploy` prints an address under `workers.dev`, which no rule of
yours stands before. Under Domains & Routes in the worker's settings, add the
name of your own domain and turn that address off. A later `wrangler deploy`
may turn it on again: look there after each.

### See that it works, without a phone

```sh
RELAY=https://…
TOKEN=$(printf '0fa1%.0s' {1..16})
BOX=$(head -c 541 /dev/urandom | base64 | tr -d '\n')
ADDRESS=$(curl -s $RELAY/v1/address -d "{\"for\":\"apple\",\"token\":\"$TOKEN\"}" | sed 's/.*"address":"\([^"]*\)".*/\1/')
curl -s $RELAY/v1/send -d "{\"address\":\"$ADDRESS\",\"box\":\"$BOX\",\"mark\":\"$(printf '5a%.0s' {1..16})\",\"how\":\"loud\",\"keep\":60}"
```

The token is made up. `{"answer":"gone"}` means that Apple took the relay's
key and says there is no such phone: all is well. An `error` says what Apple
does not like, such as `Apple: 403 InvalidProviderToken` where the key, its ID
and the team do not belong together. The same with `apple-test`, and with
`google` and any 100 letters as the token.

## Change a key, or stop it

- **The relay's key**, once in 90 days at most: put the old one into
  `RELAY_KEY_BEFORE` first, then the new one into `RELAY_KEY`. The addresses
  given before stay good. After 90 days,
  `npx wrangler secret delete RELAY_KEY_BEFORE`. An address that neither key
  opens gets no answer: its computer keeps the phone and says that nothing goes
  out, until the right key is back or Moonship is opened on the phone.
- **Apple's**: a team can have two. Add the new one, set `APPLE_KEY` and
  `APPLE_KEY_ID`, then revoke the old one.
- **Google's**: generate another, set `GOOGLE_ACCOUNT`, then delete the old one.
- **Stop it for everyone**: `npx wrangler delete`. Computers find no relay,
  phones and windows say that alerts are not going out, and every notification
  still waits in the list of its computer.

A person needs none of this to stop their own: Agent Alerts in Moonship's
Settings on the phone, or Computers and Phones in those of the computer.

## Try it here

```sh
node --test relay/relay.test.mjs   # all of it, with Apple and Google played in the same process
node relay/try.mjs 8788            # the relay at http://127.0.0.1:8788, which prints what each phone would get
```

A computer takes an address with `http` only where it leads to itself. Type
`gone`, `slow`, `fault` or `silent` into `try.mjs` to see what follows when
Apple or Google say so, and `sent` to end it.

## What it is asked

Two requests, `POST` with a JSON object of 8 KiB at most.

`/v1/address`, from a phone: `{"for":"apple","token":"…"}`. `for` is `apple`,
`apple-test` for a build run from Xcode, or `google`. The answer is
`{"answer":"address","address":"…","until":1774276000}`.

`/v1/send`, from a computer:
`{"address":"…","box":"<base64>","mark":"<32 hex digits>","how":"loud","keep":86400}`.
`how` is `loud`, `quiet` for one that rings nothing, or `later` for one that
can wait until the phone is awake. `keep` is for how many seconds Apple or
Google go on trying a phone that is off.

| `answer` | What it means |
|---|---|
| `sent` | Apple or Google took it |
| `gone` | Moonship is no longer on that phone |
| `ended` | the address ran out |
| `slow down`, with `after` | not taken: again after so many seconds |

These come with status 200. With 400 comes the `error` of a request it does
not take, which is not to be sent again. Everything else is no answer, such as
503 for an address that no key of the relay opens: a computer tries again
later.
