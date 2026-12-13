import Foundation

/// Shared discovery only. The usage counter always runs its own numeric
/// projection and cannot enter the separate conversation reader.
enum AgentFiles {
    static let discovery = #"""
        import heapq, json, os, stat, sys
        provider = sys.argv[1]
        codex = provider == "codex"
        pi = provider == "pi"
        if codex: base = os.getenv("CODEX_HOME") or "~/.codex"
        elif pi: base = os.getenv("PI_CODING_AGENT_DIR") or "~/.pi/agent"
        else: base = os.getenv("CLAUDE_CONFIG_DIR") or "~/.claude"
        root = os.path.join(os.path.expanduser(base), "sessions" if codex or pi else "projects")

        def candidates():
            budget = 32000
            for path, dirs, files, fd in os.fwalk(root, follow_symlinks=False):
                budget -= 1 + len(dirs) + len(files)
                if budget < 0: return
                depth = path[len(root):].count(os.sep)
                if codex and depth < 3:
                    dirs[:] = [d for d in dirs if d.isdigit() and len(d) == (4 if depth == 0 else 2)]
                elif codex or depth >= 1:
                    dirs.clear()
                if not codex and depth != 1: continue
                for name in files:
                    if not name.endswith(".jsonl") or name.startswith("agent-"): continue
                    if codex and not name.startswith("rollout-"): continue
                    try:
                        s = os.stat(name, dir_fd=fd, follow_symlinks=False)
                    except OSError:
                        continue
                    if stat.S_ISREG(s.st_mode) and s.st_uid == os.getuid() and s.st_nlink == 1:
                        yield s.st_mtime_ns, os.path.join(path,name), s

        def check(current, previous):
            if (not os.path.samestat(current, previous) or current.st_nlink != 1 or
                    not stat.S_ISREG(current.st_mode) or current.st_uid != os.getuid()):
                raise OSError

        def reader(path, previous):
            fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            f = os.fdopen(fd, "rb")
            try:
                check(os.fstat(fd), previous)
            except OSError:
                f.close()
                raise
            return f

        """#
}
