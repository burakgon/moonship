import Foundation

/// Called only after the user requests local conversations. Return an
/// allowlisted projection, never a line from a log. The file stays open for
/// an explicit live view, with no repeated directory walks during playback.
enum ConversationReader {
    static let projection = #"""
        import hashlib, re, select, time
        chosen, mode = sys.argv[2:4]
        uuid = re.compile(r"[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}")
        def record(line):
            try:
                if line and len(line) <= 524288:
                    item = json.loads(line)
                    if type(item) is dict: return item
            except (RecursionError, ValueError, UnicodeError):
                pass
            return {}

        def clean(s):
            return "".join(c for c in s if c >= " " or c in "\n\t")

        def transmit(obj):
            sys.stdout.buffer.write(json.dumps(obj, ensure_ascii=False, separators=(",",":")).encode() + b"\n")
            sys.stdout.buffer.flush()

        def title_excerpt(s):
            return " ".join("".join(c if c.isprintable() else " " for c in s).split())[:140]

        def snapshot(items, key, uid, folder, partial=False):
            entries, cost = [], 0
            for item in items:
                if not item:
                    partial = True
                    break
                role, text = item
                size = len(text.encode())
                if size > 32768:
                    text = text.encode()[:32760].decode("utf-8","ignore") + "…"
                    partial = True
                cost += len(text.encode())
                if len(entries)>=64 or cost>196608:
                    partial = True
                    break
                entries.append(dict(role=role, text=text))
            return dict(key=key, session=uid, folder=folder, partial=partial, messages=entries[::-1])

        """#

    static let script =
        AgentFiles.discovery + projection + #"""
            def visible(r, uid):
                if r.get("isSidechain") or r.get("isMeta") or r.get("isCompactSummary"): return
                kind = r.get("type")
                if codex:
                    event = r.get("payload")
                    if kind != "event_msg" or type(event) is not dict: return
                    role = {"user_message":"user","agent_message":"assistant"}.get(event.get("type"))
                    content = event.get("message")
                else:
                    if pi and kind != "message": return
                    if not pi and r.get("sessionId") != uid: return
                    msg = r.get("message")
                    if type(msg) is not dict: return
                    role = msg.get("role")
                    if not pi and role != kind: return
                    content = msg.get("content")
                    if type(content) is list:
                        if role == "user" and any(type(b) is dict and b.get("type") in
                                ("tool_result","toolResult","tool_use","thinking") for b in content): return
                        content = "\n".join(b["text"] for b in content if type(b) is dict and
                                            b.get("type")=="text" and type(b.get("text")) is str)
                if role not in ("user","assistant") or type(content) is not str: return
                text = clean(content).strip()
                if not text or (role=="user" and text.startswith(("<local-command", "<command-",
                            "<system-reminder", "<task-notification", "<environment_context"))): return
                return role, text

            def metadata(f, path, s):
                f.seek(0)
                lines = f.read(524288).split(b"\n")[:-1]
                uid = folder = title = ""
                for line in lines:
                    r = record(line)
                    if not r or r.get("isSidechain") or r.get("isMeta"): continue
                    if not uid:
                        if codex:
                            if r.get("type") != "session_meta": continue
                            meta = r.get("payload")
                            if type(meta) is not dict or type(meta.get("source")) is dict and "subagent" in meta["source"]: return
                        elif pi:
                            if r.get("type") != "session": continue
                            meta = r
                        else:
                            if r.get("type") not in ("user","assistant"): continue
                            meta = r
                        uid = meta.get("id" if codex or pi else "sessionId")
                        folder = meta.get("cwd")
                        if type(uid) is not str or not uuid.fullmatch(uid): return
                        name = os.path.basename(path)
                        if codex and not name.endswith("-"+uid+".jsonl"): return
                        if pi and not name.endswith("_"+uid+".jsonl"): return
                        if not pi and not codex and name != uid+".jsonl": return
                        if (type(folder) is not str or not folder.startswith("/") or
                                os.path.normpath(folder) != folder or not folder.isprintable() or
                                len(folder.encode())>4096): return
                    item = visible(r, uid)
                    if item and item[0] == "user":
                        title = title_excerpt(item[1])
                        break
                if not uid: return
                identity = [provider,path,s.st_dev,s.st_ino,uid,folder]
                key = hashlib.sha256(json.dumps(identity).encode()).hexdigest()
                return key,uid,folder,title

            def conversation(f, s, key, uid, folder):
                start = max(0, s.st_size - (4<<20))
                f.seek(start)
                lines = f.read((4<<20)).split(b"\n")[:-1]
                if start: lines = lines[1:]
                return snapshot(dialog(lines,uid),key,uid,folder,bool(start))

            def dialog(lines,uid):
                parent = None
                for index in range(len(lines)-1,-1,-1):
                    r = record(lines[index])
                    if not r: continue
                    if pi:
                        ident = r.get("id")
                        if type(ident) is not str or "parentId" not in r: continue
                        if parent is not None and parent != ident: continue
                        parent = r.get("parentId") or False
                    if codex and r.get("type") == "event_msg":
                        data = r.get("payload")
                        if type(data) is dict and data.get("type")=="thread_rolled_back":
                            yield None
                            return
                    item = visible(r,uid)
                    if item: yield item

            def follow(f,path,s,key,uid,folder):
                last = previous = None
                until = time.monotonic() + 300
                while True:
                    current = os.fstat(f.fileno())
                    check(current,s)
                    check(os.stat(path,follow_symlinks=False),s)
                    stamp = (current.st_size,current.st_mtime_ns)
                    if stamp != last:
                        if last and (current.st_size < last[0] or metadata(f,path,current)[:3] != (key,uid,folder)): return
                        snapshot = conversation(f,current,key,uid,folder)
                        if previous != snapshot:
                            transmit(snapshot)
                            previous = snapshot
                        last = stamp
                    if mode != "follow" or time.monotonic() >= until or select.select([0],[],[],1.5)[0]: return

            def main():
                found = []
                if os.path.isdir(root):
                    for _,path,s in heapq.nlargest(24,candidates()):
                        try:
                            with reader(path,s) as f:
                                entry = metadata(f,path,s)
                                if not entry: continue
                                key,uid,folder,title = entry
                                if mode == "list":
                                    found.append(dict(id=key,project=os.path.basename(folder)[:160] or "/",
                                                      title=title,modified=int(s.st_mtime)))
                                    if len(found) >= 12: break
                                elif key == chosen:
                                    if mode == "verify": transmit([key,uid,folder])
                                    else: follow(f,path,s,key,uid,folder)
                                    return
                        except (OSError, TypeError, ValueError, UnicodeError):
                            continue
                if mode == "list": transmit(found)
                else: sys.exit(3)
            main()
            """#
}
