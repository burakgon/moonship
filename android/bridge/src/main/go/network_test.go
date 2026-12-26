package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os/exec"
	"testing"
	"time"

	"github.com/burakgon/moonship/tailnet"
)

// asked has the network do what word says, as Kotlin does.
func asked(t *testing.T, word string, more tailnetAsk) (result, tailnet.State) {
	t.Helper()
	id := reserve()
	defer release(id)
	message, _ := json.Marshal(request{Op: "tailnet", Command: word, Timeout: 20000, Tailnet: &more})
	var out result
	var state tailnet.State
	if err := json.Unmarshal(run(id, message), &out); err != nil || out.Error != "" {
		t.Fatalf("%s: %v %v", word, out.Error, err)
	}
	if err := json.Unmarshal(out.Tailnet, &state); err != nil {
		t.Fatal(err)
	}
	return out, state
}

func TestSSHAndTheDirectWayGoThroughThePhonesOwnNetwork(t *testing.T) {
	login, _ := sshFixture(t)
	a := authority(t)
	l := a.listen(t, directProtocol)
	pass := a.admits(t, l)
	command := exec.Command("go", "run", "./lab", "studio",
		fmt.Sprintf("tcp:22=127.0.0.1:%d", login.Port), fmt.Sprintf("udp:47761=127.0.0.1:%d", listenPort(l)))
	command.Dir = "../../../../../tailnet"
	input, err := command.StdinPipe()
	if err != nil {
		t.Fatal(err)
	}
	output, err := command.StdoutPipe()
	if err != nil {
		t.Fatal(err)
	}
	if err = command.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { input.Close(); _ = command.Wait() })
	control, err := bufio.NewReader(output).ReadString('\n')
	if err != nil {
		t.Fatal(err)
	}
	how := tailnetAsk{Folder: t.TempDir(), Key: bytes.Repeat([]byte{7}, 32), Name: "moonship-phone", Control: control[:len(control)-1]}
	if _, state := asked(t, "known", how); state.Is != tailnet.Off || state.SignedIn {
		t.Fatalf("before a sign-in: %+v", state)
	}
	_, state := asked(t, "start", how)
	defer phone.Stop()
	for signed := false; state.Is != tailnet.On; _, state = asked(t, "wait", tailnetAsk{After: state.Serial}) {
		if state.Is == tailnet.Failed {
			t.Fatalf("%+v", state)
		}
		if state.URL != "" && !signed {
			signed = true
			answer, err := http.Get(state.URL + "?yes")
			if err != nil {
				t.Fatal(err)
			}
			answer.Body.Close()
		}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	host := "studio.moonship-lab.ts.net"
	login.Host, login.Port = host, 22
	shell, err := openSSH(ctx, login, &result{})
	if err != nil {
		t.Fatal(err)
	}
	shell.stop()

	pass.Grant.Port = 47761
	went := make(chan error, 1)
	go func() {
		conn, err := l.Accept(ctx)
		if err != nil {
			went <- err
			return
		}
		stream, err := conn.AcceptStream(ctx)
		if err == nil {
			_, err = io.ReadFull(stream, make([]byte, 10))
		}
		if err == nil {
			_, err = stream.Write(append([]byte{1}, bytes.Repeat([]byte("moonship"), 20000)...))
			_ = stream.Close()
		}
		went <- err
	}()
	way, err := direct(ctx, request{Host: host, Channel: 1, Ticket: pass}, &result{})
	if err != nil {
		t.Fatal(err)
	}
	read, err := io.ReadAll(way.read)
	if told := <-went; told != nil || err != nil || len(read) != 160000 {
		t.Fatalf("%d bytes: %v %v", len(read), err, told)
	}
	way.stop()

	if out, state := asked(t, "signOut", tailnetAsk{}); out.Why != "" || state.SignedIn {
		t.Fatalf("after signing out: %q %+v", out.Why, state)
	}
	// Signed out, such a host is as every other: here nobody knows it.
	if conn, err := dialed(ctx, host, 22); conn != nil || err != nil {
		t.Fatalf("not signed in, and yet %v %v", conn, err)
	}
}
