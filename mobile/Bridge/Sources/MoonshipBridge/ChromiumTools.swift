import Foundation

/// One private, short-lived pipe between a verified SSH channel and a
/// non-focused Moonship Helper. No Internet listener, browser protocol
/// access, changes to the host profile, files containing page contents
/// or terminal escape sequences. The Helper speaks the CLI's local wire
/// format. The desktop verifies its live terminal ancestry on every call.
/// Form values never appear in the process arguments or shell history.
enum ChromiumTools {
    static let relay = #"""
        import os,select,socket,sys
        directory=sys.argv[1]
        address=directory+"/stream"
        os.mkdir(directory,0o700)
        try:
            with socket.socket(socket.AF_UNIX) as listener:
                listener.settimeout(12)
                listener.bind(address)
                listener.listen(1)
                os.write(1,b"R\0\0\0\0")
                channel,_=listener.accept()
        finally:
            try: os.unlink(address)
            except FileNotFoundError: pass
            os.rmdir(directory)
        with channel:
            while True:
                ready,_,_=select.select([0,channel],[],[],120)
                if not ready: break
                if 0 in ready:
                    data=os.read(0,32768)
                    if not data: break
                    channel.sendall(data)
                if channel in ready:
                    data=memoryview(channel.recv(65536))
                    if not data: break
                    while data:
                        data=data[os.write(1,data):]
        """#

    /// Only concrete page numbers and the actions offered by the phone.
    /// A restarted browser can reuse page numbers. Stop at a new instance.
    static let worker = #"""
        import atexit,json,os,re,socket,struct,subprocess,sys
        exe=os.environ["MOONSHIP_EXE"]
        terminal=os.environ["MOONSHIP_TERMINAL"]
        browser=os.path.join(os.environ["MOONSHIP_RUNTIME_DIR"],"browser.sock")
        core=os.path.join(os.environ["MOONSHIP_RUNTIME_DIR"],"core.sock")
        owner=os.stat(core)
        @atexit.register
        def release():
            # The phone may have been force-quit without sending Close.
            # Only ask the same running Core to release our own terminal.
            try:
                if os.path.samestat(owner,os.stat(core)) and terminal.isdecimal():
                    subprocess.run([exe,"close",terminal],stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=3)
            except (OSError,subprocess.TimeoutExpired):
                pass
        def instance():
            if not os.path.samestat(owner,os.stat(core)): raise OSError("Workspace changed")
            s=os.stat(browser)
            return s.st_dev,s.st_ino,s.st_ctime_ns
        def permitted(args):
            if type(args)!=list or not args or not all(type(v)==str for v in args): return False
            if args==["list"]: return True
            if len(args)<2 or not re.fullmatch("[1-9][0-9]{0,9}",args[1]): return False
            op=args[0]
            tail=args[2:]
            if op in ("screenshot","fullpage"): return not tail
            if op=="viewport": return tail in (["reset"],["390","844"],["820","1180"])
            if op=="scroll": return tail in (["0","480"],["0","-480"])
            if op in ("click","hover","fill","select"):
                edit=op in ("fill","select")
                if len(tail)!=(2 if edit else 1) or not re.fullmatch("@[1-9][0-9]{0,9}",tail[0]): return False
                if int(tail[0][1:])>2147483647: return False
                if not edit: return True
                return len(tail[1].encode())<=2048 and not re.search(r"[\x00-\x1f\x7f-\x9f\u2028\u2029]",tail[1])
            if op=="record": return tail in (["start"],["stop"])
            return not tail and op in ("show","reload","back","forward","stop","devtools",
                                        "text","picked","console","network","snapshot","feedback")
        def exchange(args):
            # Same private socket, owner and framing as moonship browser.
            request="\0".join([terminal,*args]).encode("utf-8")
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(3)
                client.connect(browser)
                if instance()!=identity: raise OSError("Browser changed")
                client.sendall(request)
                client.shutdown(socket.SHUT_WR)
                client.settimeout(40)
                with client.makefile("rb") as source:
                    code,size=struct.unpack(">BI",source.read(5))
                    if size>32*1024*1024: raise OSError("Reply too large")
                    data=source.read(size)
                    if len(data)!=size: raise OSError("Incomplete browser reply")
                    return code,data
        def reply(kind,body):
            channel.sendall(kind+struct.pack(">I",len(body)))
            if body: channel.sendall(body)
        with socket.socket(socket.AF_UNIX) as channel:
            channel.settimeout(130)
            channel.connect(sys.argv[1]+"/stream")
            identity=instance()
            reply(b"T",terminal.encode("ascii"))
            with channel.makefile("rb") as stream:
                while True:
                    line=stream.readline(8192)
                    if not line or not line.endswith(b"\n") or instance()!=identity: break
                    args=json.loads(line)
                    if args==["awake"]: continue
                    if not permitted(args): break
                    code,body=exchange(args)
                    if instance()!=identity: break
                    if code:
                        reply(b"E",re.sub(rb"[\x00-\x1f\x7f]",b" ",body[:8192]))
                    else:
                        reply(b"D",body)
                    del body,line,args
        """#

    static func launch(directory: String) -> String {
        "exec python3 -I -u -S -c " + Shell.quote(relay) + " " + Shell.quote(directory)
    }
    static func helper(directory: String) -> [String] {
        ["/usr/bin/env", "python3", "-I", "-u", "-S", "-c", worker, directory]
    }
}
