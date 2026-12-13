import Foundation

extension ConversationReader {
    /// OpenCode keeps its chats in a local database. The SSH computer does
    /// the read-only projection. No export file or running gateway is needed.
    static let openCode = #"""
        import json, os, stat, sys
        """# + "\n" + projection + #"""
            import pathlib, sqlite3
            path = pathlib.Path(os.getenv("XDG_DATA_HOME") or "~/.local/share").expanduser() / "opencode/opencode.db"
            if not path.exists() and mode == "list":
                transmit([])
                sys.exit(0)
            source = path.lstat()
            def check():
                s = path.lstat()
                if (not os.path.samestat(s,source) or not stat.S_ISREG(s.st_mode) or s.st_nlink != 1
                        or s.st_uid != os.getuid()): raise OSError
            check()
            db = sqlite3.connect(path.as_uri()+"?mode=ro",uri=True,timeout=1,isolation_level=None)
            db.execute("PRAGMA trusted_schema=OFF")
            db.execute("PRAGMA query_only=ON")
            db.execute("PRAGMA temp_store=MEMORY")
            if db.execute("PRAGMA trusted_schema").fetchone() != (0,): raise OSError
            if hasattr(db,"setlimit"): db.setlimit(sqlite3.SQLITE_LIMIT_LENGTH, 8 << 20)
            budget = time.monotonic()+2
            db.set_progress_handler(lambda: int(time.monotonic() > budget),2000)
            tables = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table' LIMIT 512")}
            v2 = {"session_v2","session_message","session_part"} <= tables
            if not v2 and not {"session","message","part"} <= tables: raise ValueError
            sessions = "session_v2" if v2 else "session"
            statement = ("SELECT id, directory, substr(title,1,240), time_updated, time_created FROM "+sessions+
                         " WHERE parent_id IS NULL AND time_archived IS NULL AND revert IS NULL AND length(directory)<=4096")
            def session(row):
                uid,folder,title,modified,created = row
                if type(uid) is not str or not re.fullmatch("ses_[a-f0-9]{12}[A-Za-z0-9]{14}",uid): return
                if (type(folder) is not str or not folder.startswith("/") or os.path.normpath(folder)!=folder
                        or not folder.isprintable() or len(folder.encode())>4096): return
                if type(modified) is not int or type(created) is not int: return
                identity = ["opencode",source.st_dev,source.st_ino,uid,folder,created]
                key = hashlib.sha256(json.dumps(identity).encode()).hexdigest()
                return key,uid,folder,dict(id=key,project=os.path.basename(folder)[:160] or "/",
                                           title=title_excerpt(title or ""),modified=modified//1000)

            def parts(uid,mid):
                if v2:
                    rows = db.execute("SELECT data FROM session_part WHERE session_id=? AND message_id=? AND type='text' "
                                      "AND length(data)<=524288 ORDER BY ordinal LIMIT 64", (uid,mid))
                else:
                    rows = db.execute("SELECT data FROM part WHERE session_id=? AND message_id=? "
                                      "AND length(data)<=524288 ORDER BY id LIMIT 64", (uid,mid))
                for (data,) in rows:
                    part = record(data)
                    if part.get("type") == "text" and not part.get("synthetic") and not part.get("ignored"):
                        yield part.get("text")

            def messages(uid):
                if v2:
                    rows = db.execute("SELECT id,type,data FROM session_message WHERE session_id=? "
                                      "AND type IN ('user','assistant') AND length(data)<=524288 ORDER BY seq DESC LIMIT 128",(uid,))
                else:
                    rows = db.execute("SELECT id,NULL,data FROM message WHERE session_id=? AND length(data)<=524288 "
                                      "ORDER BY time_created DESC, id DESC LIMIT 128",(uid,))
                for index,(mid,role,raw) in enumerate(rows):
                    if index == 127:
                        yield None
                        return
                    data = record(raw)
                    if not v2: role = data.get("role")
                    if role not in ("user","assistant") or data.get("synthetic"): continue
                    if v2 and role == "user":
                        values = [data.get("text")]
                    elif v2 and type(data.get("content")) is list and data["content"]:
                        values = [item.get("text") for item in data["content"] if type(item) is dict
                                  and item.get("type")=="text" and not item.get("synthetic") and not item.get("ignored")]
                    else:
                        values = parts(uid,mid)
                    text = ""
                    for value in values:
                        if type(value) is str: text += "\n"+clean(value)
                        if len(text)>32768: break
                    if text.strip(): yield role, text.strip()

            check()
            found = []
            target = None
            for row in db.execute(statement+" ORDER BY time_updated DESC LIMIT 24"):
                entry = session(row)
                if not entry: continue
                if mode=="list":
                    found.append(entry[3])
                    if len(found)>=12: break
                elif entry[0]==chosen:
                    target = entry
                    break
            if mode=="list":
                transmit(found)
                sys.exit(0)
            if not target: sys.exit(3)
            key,uid,folder,_ = target
            until = time.monotonic()+300
            version = previous = None
            while True:
                budget = time.monotonic()+2
                check()
                stamp = db.execute("PRAGMA data_version").fetchone()
                if version != stamp:
                    db.execute("BEGIN")
                    row = db.execute(statement+" AND id=?", (uid,)).fetchone()
                    if not row or session(row)[:3] != (key,uid,folder): sys.exit(3)
                    if mode=="verify":
                        transmit([key,uid,folder])
                        sys.exit(0)
                    page = snapshot(messages(uid),key,uid,folder)
                    db.execute("COMMIT")
                    if page != previous:
                        transmit(page)
                        previous = page
                    version = stamp
                if mode != "follow" or time.monotonic()>=until or select.select([0],[],[],1.5)[0]: break
            db.close()
            """#
}
