package main

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"os"
	"os/exec"
	"strings"
	"testing"
	"time"

	"github.com/pierrec/lz4/v4"
	"github.com/quic-go/quic-go"
	"golang.org/x/crypto/ssh"
)

// This test runs only inside the throwaway Linux namespace constructed by
// tools/emulator-host.sh. Nothing listens on a LAN address. Both transports
// require an ephemeral secret distributed via adb run-as to the test APK.
func TestEmulatorHost(t *testing.T) {
	if os.Getenv("MOONSHIP_EMULATOR_FIXTURE") != "ephemeral" {
		t.Skip("use tools/emulator-host.sh")
	}
	if os.Getenv("HOME") != "/home/guest" || os.Getenv("MOONSHIP_RUNTIME_DIR") != "/home/guest/runtime" ||
		os.Getenv("MOONSHIP_SETTINGS") != "/home/guest/config/settings" || os.Getenv("MOONSHIP_RESTORE") != "/home/guest/state" {
		t.Fatal("expected a private emulator namespace")
	}
	if _, err := os.Stat("/control/private"); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 35*time.Minute)
	defer cancel()
	defer func() { _ = exec.Command("/moonship", "shutdown").Run() }()
	hello := make([]byte, 36)
	func() {
		cmd := exec.CommandContext(ctx, "/moonship", "bridge", "serve")
		out, err := cmd.StdoutPipe()
		if err != nil {
			t.Fatal(err)
		}
		in, err := cmd.StdinPipe()
		if err != nil {
			t.Fatal(err)
		}
		if err = cmd.Start(); err != nil {
			t.Fatal(err)
		}
		defer cmd.Wait()
		defer in.Close()
		if _, err = io.ReadFull(out, hello); err != nil || string(hello[:8]) != "MOONBR01" {
			t.Fatal("no isolated Core greeting", err)
		}
	}()
	prepareSimulatorImages(t)
	screens := loadVideoFixture(t)
	if _, err := os.Stat("/desktop-fixture.py"); err == nil {
		startDesktop(t, ctx)
	} else {
		serveTestChromium(t, ctx)
	}
	password := rand.Text()
	a := authority(t)
	direct := a.listen(t, workspaceProtocol, terminalProtocol, directProtocol)
	port, pin := testSSHServer(t, ctx, password, a, listenPort(direct))
	go func() {
		for {
			session, err := direct.Accept(ctx)
			if err != nil {
				return
			}
			go emulatorDirect(ctx, a, session, hello, screens)
		}
	}()
	makeCard := func() {
		invitationPort := a.listen(t, pairProtocol)
		i := testOffer(a, invitationPort)
		i.Host = "10.0.2.2"
		i.Name = "Moonship Lab"
		i.User = "guest"
		i.Alternate = ""
		_, _ = rand.Read(i.Nonce)
		codes := make(chan string, 1)
		go func() {
			_ = hostPairFor(ctx, a, invitationPort, i, listenPort(direct), codes, hello[8:24])
		}()
		project := ""
		if os.Remove("/control/new-project") == nil {
			project = testProject(t, ctx)
		}
		access, err := json.Marshal(map[string]any{
			"project": project,
			"direct":  i, "password": password, "pin": pin, "port": port,
		})
		if err != nil {
			t.Fatal(err)
		}
		if err = os.WriteFile("/control/.ready", access, 0600); err != nil {
			t.Fatal(err)
		}
		if err = os.Rename("/control/.ready", "/control/ready"); err != nil {
			t.Fatal(err)
		}
	}
	makeCard()
	for {
		select {
		case <-ctx.Done():
			return
		case <-time.After(150 * time.Millisecond):
			if _, err := os.Stat("/control/stop"); err == nil {
				return
			}
			if os.Remove("/control/new-card") == nil {
				makeCard()
			}
		}
	}
}

func startDesktop(t *testing.T, ctx context.Context) {
	// The GUI and its synthetic site can only see a private loopback
	// interface. PID namespace stays shared for terminal owner checks.
	desktop := exec.CommandContext(ctx, "bwrap", "--unshare-net", "--die-with-parent",
		"--ro-bind", "/", "/", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
		"--bind", "/home/guest", "/home/guest", "--bind", "/control", "/control",
		"--", "dbus-run-session", "--", "python3", "-I", "-S", "/desktop-fixture.py")
	desktop.Stdout, desktop.Stderr = os.Stdout, os.Stderr
	if err := desktop.Start(); err != nil {
		t.Fatal(err)
	}
	done := make(chan error, 1)
	go func() { done <- desktop.Wait() }()
	deadline := time.After(45 * time.Second)
	for {
		select {
		case err := <-done:
			t.Fatal("desktop exited during launch", err)
		case <-deadline:
			t.Fatal("desktop did not open")
		case <-time.After(100 * time.Millisecond):
			if _, err := os.Stat("/control/desktop-ready"); err == nil {
				return
			}
		}
	}
}

// A fresh local repository, created strictly within the test namespace.
func testProject(t *testing.T, ctx context.Context) string {
	t.Helper()
	folder, err := os.MkdirTemp("/home/guest", "Orbit-")
	if err != nil {
		t.Fatal(err)
	}
	run := func(args ...string) {
		cmd := exec.CommandContext(ctx, "/usr/bin/git", args...)
		cmd.Dir = folder
		if err := cmd.Run(); err != nil {
			t.Fatal("create test repository", err)
		}
	}
	save := func(name, value string) {
		if err := os.WriteFile(folder+"/"+name, []byte(value), 0600); err != nil {
			t.Fatal(err)
		}
	}
	run("init", "-q", "--initial-branch=main")
	run("config", "user.name", "Test")
	run("config", "user.email", "test@example.invalid")
	run("config", "commit.gpgSign", "false")
	save("orbit.kt", "fun orbit(distance: Int) = distance\n")
	_, projectsErr := os.Stat("/control/test-projects")
	if _, err := os.Stat("/control/test-views"); err == nil || projectsErr == nil {
		for _, name := range []string{"Sources/Views", "Tests", "Docs"} {
			if err := os.MkdirAll(folder+"/"+name, 0700); err != nil {
				t.Fatal(err)
			}
		}
		save("Sources/Views/Orbit.swift", "import Foundation\nstruct Orbit {\n    let title = \"Moonship\"\n    var count: Int\n}\n")
		save("Tests/Orbit.swift", "Tests only\n")
		save("Docs/İçerik.md", "# İçerik\nTürkçe açıklama 🪐\n")
		save("Docs/Field.txt", "\ufeffThe first line\r\nThe second line\r\n")
		save("Docs/Large.txt", strings.Repeat("line for editing\n", 30000))
		save("Docs/Conflict.txt", "Original\n")
		save(".gitignore", ".env\n*.tmp\n")
		save(".env", "excluded")
		run("add", "Sources", "Tests", "Docs", ".gitignore")
	}
	run("add", "orbit.kt")
	run("commit", "-qm", "First orbit")
	run("branch", "stable")
	if projectsErr == nil {
		run("remote", "add", "origin", "https://github.com/team/Orbit.git")
	}
	save("orbit.kt", "const val MIN = 3\n\nfun orbit(distance: Int) = distance.coerceAtLeast(MIN)\n")
	run("add", "orbit.kt")
	run("commit", "-qm", "Keep a safe distance")
	save("orbit.kt", "const val MIN = 5\n\nfun orbit(distance: Int) = distance.coerceAtLeast(MIN)\n")
	save("README.md", "# Orbit\n")
	return folder
}

func testSSHServer(t *testing.T, ctx context.Context, password string, auth *testAuthority, port uint16) (int, string) {
	_, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	hostKey, err := ssh.NewSignerFromKey(private)
	if err != nil {
		t.Fatal(err)
	}
	cfg := &ssh.ServerConfig{MaxAuthTries: 2, PasswordCallback: func(c ssh.ConnMetadata, given []byte) (*ssh.Permissions, error) {
		if c.User() != "guest" || subtle.ConstantTimeCompare(given, []byte(password)) != 1 {
			return nil, authentication
		}
		return nil, nil
	}}
	cfg.AddHostKey(hostKey)
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = listener.Close() })
	go func() {
		for {
			socket, err := listener.Accept()
			if err != nil {
				return
			}
			go func() {
				defer socket.Close()
				conn, requests, global, err := ssh.NewServerConn(socket, cfg)
				if err != nil {
					return
				}
				defer conn.Close()
				go ssh.DiscardRequests(global)
				for req := range requests {
					if req.ChannelType() == "direct-tcpip" {
						go previewSSH(req)
						continue
					}
					if req.ChannelType() != "session" {
						_ = req.Reject(ssh.UnknownChannelType, "")
						continue
					}
					ch, messages, err := req.Accept()
					if err != nil {
						return
					}
					go emulatorSSH(ctx, ch, messages, auth, port, uint16(conn.RemoteAddr().(*net.TCPAddr).Port))
				}
			}()
		}
	}()
	return listener.Addr().(*net.TCPAddr).Port, ssh.FingerprintSHA256(hostKey.PublicKey())
}

// Only this disposable, authenticated fixture can enroll a client. Parse the
// synthetic helper request as data without executing the command or reading
// from a desktop installation. Only the client's public key crosses SSH.
func enrollFixture(auth *testAuthority, port uint16, command string) []byte {
	if _, err := os.Stat("/control/test-enroll"); err != nil {
		return nil
	}
	const helper = `exec "$(if [ -x /Applications/Moonship.app/Contents/Helpers/moonship-direct ]; then printf '%s' /Applications/Moonship.app/Contents/Helpers/moonship-direct; else printf '%s' "$HOME/Applications/Moonship.app/Contents/Helpers/moonship-direct"; fi)" `
	if value, ok := strings.CutPrefix(command, helper+"revoke '"); ok {
		pin, err := os.ReadFile("/control/enrolled-certificate")
		if err != nil || value != base64.StdEncoding.EncodeToString(pin)+"'" ||
			os.Remove("/home/guest/refuse-revocation") == nil {
			return nil
		}
		if os.Remove("/control/enrolled-certificate") != nil {
			return nil
		}
		return []byte{}
	}
	value, ok := strings.CutPrefix(command, helper+"authorize '")
	if !ok {
		return nil
	}
	raw, ok := strings.CutSuffix(value, "'")
	if !ok || len(raw) != 88 {
		return nil
	}
	key, err := base64.StdEncoding.DecodeString(raw)
	if err != nil {
		return nil
	}
	public, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), key)
	if err != nil {
		return nil
	}
	cert, err := issue(auth, public)
	if err != nil {
		return nil
	}
	pin := sha256.Sum256(cert)
	if os.WriteFile("/control/enrolled-certificate", pin[:], 0600) != nil {
		return nil
	}
	response, _ := json.Marshal(grant{
		Version: 1, Certificate: cert, Server: auth.pin, Port: port, Expires: time.Now().Unix() + 3600,
	})
	return response
}

// Synthetic directory reports. The fixture never calls the computer's real
// Tailscale client or reads its sockets, credentials or configuration.
const fixtureTailStatus = `{"BackendState":"Running","Self":{"HostName":"Studio","DNSName":"studio.lab.example.","Online":true,"OS":"linux","TailscaleIPs":["100.90.1.4"]},"Peer":{"a":{"HostName":"Gökyüzü","Online":true,"OS":"macOS","TailscaleIPs":["100.81.3.2"],"sshHostKeys":["example"]},"b":{"HostName":"Mobile","Online":true,"OS":"android","TailscaleIPs":["100.80.1.9"]}}}`
const fixtureTailDirectory = `[{"name":"Studio","address":"100.90.1.4","dns":"studio.lab.example","system":"linux","publishedSSH":false,"source":true},{"name":"Gökyüzü","address":"100.81.3.2","system":"macOS","publishedSSH":true,"source":false}]`

// moonship begins it for a phone, and says by which connection that came, as
// sshd does: only to one that came from elsewhere it tells that it knows of
// phones, and is asked for the road.
func moonship(ctx context.Context, from uint16, words ...string) *exec.Cmd {
	cmd := exec.CommandContext(ctx, "/moonship", words...)
	cmd.Env = append(os.Environ(), fmt.Sprintf("SSH_CONNECTION=127.0.0.1 %d 127.0.0.1 22", from))
	return cmd
}

func emulatorSSH(ctx context.Context, stream ssh.Channel, messages <-chan *ssh.Request, auth *testAuthority, port, from uint16) {
	defer stream.Close()
	for msg := range messages {
		if msg.Type == "pty-req" || msg.Type == "window-change" {
			if msg.WantReply {
				_ = msg.Reply(true, nil)
			}
			continue
		}
		var cmd *exec.Cmd
		var payload struct{ Text string }
		switch msg.Type {
		case "exec":
			if ssh.Unmarshal(msg.Payload, &payload) == nil {
				if enrolled := enrollFixture(auth, port, payload.Text); enrolled != nil {
					_ = msg.Reply(true, nil)
					go ssh.DiscardRequests(messages)
					_, _ = stream.Write(enrolled)
					_, _ = stream.SendRequest("exit-status", false, binary.BigEndian.AppendUint32(nil, 0))
					return
				}
				switch {
				case strings.HasPrefix(payload.Text, "for tool in \"$HOME/.local/bin/tailscale\" ") &&
					strings.Contains(payload.Text, "exec \"$tool\" status --json;"):
					cmd = exec.CommandContext(ctx, "/usr/bin/printf", "%s", fixtureTailStatus)
				case strings.HasPrefix(payload.Text, "for tool in /usr/sbin/lsof") && strings.Contains(payload.Text, "-iTCP -sTCP:LISTEN -Fpcnt"):
					cmd = exec.CommandContext(ctx, "/usr/bin/printf", "%s", previewReport)
				case strings.HasPrefix(payload.Text, "exec xcrun ") ||
					strings.HasPrefix(payload.Text, "exec /bin/sh -c '") &&
						(strings.Contains(payload.Text, "devicehubctl") || strings.Contains(payload.Text, "xcrun simctl io") ||
							strings.Contains(payload.Text, "adb ")):
					cmd = exec.CommandContext(ctx, "/bin/sh", "-c", payload.Text)
				case strings.HasPrefix(payload.Text, "exec /bin/sh -c '\nIFS= read -r address || exit 1\n") &&
					strings.Contains(payload.Text, "Linux) exec xdg-open \"$address\" ;;"):
					// Exercise the fixed command with only the local recorder in PATH.
					cmd = exec.CommandContext(ctx, "/bin/sh", "-c", payload.Text)
					cmd.Env = []string{"PATH=/home/guest/bin", "HOME=/home/guest"}
				case strings.HasSuffix(payload.Text, " moonship browser status"):
					cmd = exec.CommandContext(ctx, "/moonship", "browser", "status")
				case strings.HasPrefix(payload.Text, "exec python3 -I -u -S -c '") && strings.Contains(payload.Text, "/tmp/moonship-page-"):
					cmd = exec.CommandContext(ctx, "/bin/sh", "-c", payload.Text)
				case strings.HasSuffix(payload.Text, " moonship bridge serve"):
					cmd = moonship(ctx, from, "bridge", "serve")
				case strings.HasSuffix(payload.Text, " moonship network phone"):
					cmd = moonship(ctx, from, "network", "phone")
				case strings.HasPrefix(payload.Text, "exec python3 -I -S -c '") && strings.HasSuffix(payload.Text, " 2>/dev/null"):
					// Runs under the same disposable namespace as the interactive shell.
					cmd = exec.CommandContext(ctx, "/bin/sh", "-c", payload.Text)
				case strings.Contains(payload.Text, " moonship skill "):
					_, rest, _ := strings.Cut(payload.Text, " moonship skill ")
					cmd = exec.CommandContext(ctx, "/moonship", append([]string{"skill"}, strings.Fields(rest)...)...)
				}
			}
		case "subsystem":
			if ssh.Unmarshal(msg.Payload, &payload) == nil && payload.Text == "sftp" {
				cmd = exec.CommandContext(ctx, "/usr/lib/ssh/sftp-server")
			}
		case "shell":
			cmd = exec.CommandContext(ctx, "/usr/bin/script", "-qfec", "exec /bin/sh -i", "/dev/null")
		}
		if cmd == nil {
			if msg.WantReply {
				_ = msg.Reply(false, nil)
			}
			continue
		}
		_ = msg.Reply(true, nil)
		go ssh.DiscardRequests(messages)
		status := uint32(0)
		if err := emulatorProcess(cmd, stream, stream); err != nil {
			status = 1
		}
		_, _ = stream.SendRequest("exit-status", false, binary.BigEndian.AppendUint32(nil, status))
		return
	}
}

func emulatorProcess(cmd *exec.Cmd, input io.Reader, output io.Writer) error {
	if cmd.Path == "/moonship" && len(cmd.Args) == 3 && cmd.Args[1] == "bridge" && cmd.Args[2] == "serve" {
		if _, err := os.Stat("/control/test-views"); err == nil {
			cmd.Path = "/home/guest/bin/nav-client"
			cmd.Args = []string{cmd.Path, "bridge"}
		}
	}
	source, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	cmd.Stdout = output
	if err = cmd.Start(); err != nil {
		return err
	}
	go func() {
		_, _ = io.Copy(source, input)
		_ = source.Close()
	}()
	return cmd.Wait()
}

type fixtureBlocks struct{ out io.Writer }

func (b fixtureBlocks) Write(data []byte) (int, error) {
	total := 0
	for len(data) > 0 {
		n := min(len(data), 32768)
		block := data[:n]
		compressed := make([]byte, lz4.CompressBlockBound(n))
		size, err := lz4.CompressBlock(block, compressed, nil)
		if err != nil {
			return total, err
		}
		if size > 0 && size < n {
			block = compressed[:size]
		}
		frame := binary.BigEndian.AppendUint32(nil, uint32(n))
		frame = binary.BigEndian.AppendUint32(frame, uint32(len(block)))
		if _, err = b.out.Write(append(frame, block...)); err != nil {
			return total, err
		}
		total += n
		data = data[n:]
	}
	return total, nil
}

func emulatorDirect(ctx context.Context, a *testAuthority, conn *quic.Conn, hello []byte, screens *videoFixture) {
	defer conn.CloseWithError(0, "")
	certs := conn.ConnectionState().TLS.PeerCertificates
	if len(certs) != 1 {
		return
	}
	leaf := certs[0]
	if a.cert.Leaf.CheckSignature(leaf.SignatureAlgorithm, leaf.RawTBSCertificate, leaf.Signature) != nil {
		return
	}
	s, err := conn.AcceptStream(ctx)
	if err != nil {
		return
	}
	head := make([]byte, 10)
	if _, err = io.ReadFull(s, head); err != nil || string(head[:9]) != "MSDIRECT\x01" {
		return
	}
	var output io.Writer = s
	if conn.ConnectionState().TLS.NegotiatedProtocol != directProtocol {
		output = fixtureBlocks{s}
	}
	var in io.Reader = s
	// Each channel is a connection of its own here. All of them are the same
	// phone's, which this says as one connection of sshd's would.
	key := sha256.Sum256(leaf.RawSubjectPublicKeyInfo)
	from := binary.BigEndian.Uint16(key[:]) | 1024
	switch head[9] {
	case 1, 8:
		if _, err := os.Stat("/control/test-enroll"); err == nil {
			if os.Remove("/home/guest/drop-direct-once") == nil {
				return
			}
			if os.Remove("/home/guest/change-keeper-once") == nil {
				_, _ = s.Write([]byte{2})
				break // Gracefully deliver the rejection before QUIC closes.
			}
		}
		if head[9] == 8 {
			proof := make([]byte, 86)
			if _, err = io.ReadFull(s, proof); err != nil {
				return
			}
			if !bytes.Equal(hello, proof[:36]) {
				_, _ = s.Write([]byte{2})
				break // Gracefully deliver the rejection before QUIC closes.
			}
			in = io.MultiReader(bytes.NewReader(proof[36:]), s)
		}
		_, _ = s.Write([]byte{1})
		_ = emulatorProcess(moonship(ctx, from, "bridge", "serve"), in, output)
	case 2:
		_, _ = s.Write([]byte{1})
		_, _ = io.CopyN(output, s, 8)
	case 3:
		_, _ = s.Write([]byte{1})
		_, _ = (testFrameWriter{s}).Write([]byte(fixtureTailDirectory))
	case 4, 5, 6:
		screens.serve(conn.Context(), s, head[9], leaf.RawSubjectPublicKeyInfo)
	case 7:
		previewDirect(s)
	case 9:
		_, _ = s.Write([]byte{1})
		_, _ = (testFrameWriter{s}).Write([]byte(previewInventory))
	case 11:
		_, _ = s.Write([]byte{1})
		_ = emulatorProcess(exec.CommandContext(ctx, "/usr/lib/ssh/sftp-server"), in, output)
	case 12:
		// Who the phone is, and where the road finds this computer from then
		// on. Nobody here has seen its certificate: its word is taken, as it
		// is of one that signs in.
		_, _ = s.Write([]byte{1})
		_ = emulatorProcess(moonship(ctx, from, "network", "phone"), in, output)
	case 14:
		previewReach(s)
	default:
		_, _ = s.Write([]byte{0})
	}
	_ = s.Close()
	select {
	case <-conn.Context().Done():
	case <-time.After(time.Second):
	}
}
