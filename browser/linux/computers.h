// The browsers of other computers. Each is that computer's, as its Terminals
// are, and its pages are drawn here.
#pragma once
#include "page.h"

struct _cef_request_context_t;

// What it needs of Chromium's library, once that is loaded: "" or what is
// missing there.
std::string loadComputers();
// All of them, each time one changes, as the App writes them:
// {"computers":[{"name", "folder", "door"}], "gone":[folder]}. Answers which
// folders of `gone` are still there, one a line.
std::string setComputers(const std::string &list);
// Has `then` a new reference to what the pages of `computer` are made in, once
// Chromium has read its folder: at once where it has. Else none, and why.
typedef std::function<void(struct _cef_request_context_t *context, const std::string &why)> Has;
void withComputer(const std::string &computer, Has then);
// The folders nobody has any more, before Chromium starts.
void forgetComputers();
// Before Chromium's library ends.
void closeComputers();
