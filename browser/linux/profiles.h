// The browser's profiles: the person's own and those of other computers'
// browsers, whose pages are drawn here. A page says the one it is in as the
// window does: "default", "private" or an id of the person's, "@NAME" for the
// Default of computer NAME and "@NAME/ID" for each other of that one.
#pragma once
#include "page.h"

struct _cef_request_context_t;

// What it needs of Chromium's library, once that is loaded: "" or what is
// missing there.
std::string loadProfiles();
// The person's, each time one changes, as the App writes them:
// {"profiles":[{"id", "name", "folder"}], "default": id,
// "terminals":{TERMINAL: id}, "gone":[folder]}. Answers which folders of
// `gone` are still there, one a line.
std::string setProfiles(const std::string &list);
// Those of other computers, all of them, each time one changes:
// {"computers":[{"name", "folder", "door", "profiles":[{"id", "folder"}]}],
// "gone":[folder]}. Answers as above.
std::string setComputers(const std::string &list);
// The computer whose browser a profile is of, by its name: "" for this one.
std::string computerOf(const std::string &profile);
// Whether it is Private, of this computer or another.
bool keepsNothing(const std::string &profile);
// A profile as the window or an agent names it: "" where there is none.
std::string profileNamed(const std::string &name);
// The one that pages opened from a Terminal go in: its project's, or the
// default.
std::string profileFor(unsigned terminal);
// The folder it keeps what it has in, there or not yet: "" for Private.
std::string profileFolder(const std::string &profile);
// Has `then` a new reference to what the pages of `profile` are made in, once
// Chromium has read its folder: at once where it has. Else none, and why.
typedef std::function<void(struct _cef_request_context_t *context, const std::string &why)> Has;
void withProfile(const std::string &profile, Has then);
// A page closed: what Private kept goes with its last one.
void leftProfile(const P &page);
// Cookies of another browser go into a profile, as the App writes them:
// {"profile", "replace":[host], "cookies":[{"url", "name", "value", "domain",
// "path", "secure", "httponly", "expires", "samesite"}]}. One at a time:
// whether it began. `importResult` has what came of it once PageImported was
// told.
bool importCookies(const std::string &words);
std::string importResult();
// The folders nobody has any more, before Chromium starts.
void forgetFolders();
// Before Chromium's library ends.
void closeProfiles();
