# Choose between a commit and the latest remote tip when starting a workspace

The picker on a phone can stay open while the branch it shows advances.
Its key identifies the project, branch and commit the user saw. Updating
that commit silently would change the meaning of an existing request.
Fetching when the form opens would make even a local choice wait for a
server, sometimes several, and the answer could already be out of date
when the user presses Return.

Keep the picker local. A client that sees `workspaceTasks` in Projects can
ask for `--latest KEY` when creating the workspace. The computer checks
the original key and the requested program first. Only for a remote copy,
it then gives Git three seconds to refresh that one reference. Failure
leaves the original commit as the starting point. The answer gives the
commit actually checked out and says whether the server answered.

## Consequences

- `--base KEY` and existing binary requests keep their meaning. A changed
  local reference still calls for a fresh look at the starting point.
- The default can prefer a configured remote copy when it includes every
  local commit, even when the copies were equal at the last fetch. Local
  work ahead of that copy stays the default.
- A successful refresh updates the local remote reference. It leaves the
  current branch, working files, tags and Git's FETCH_HEAD alone.
