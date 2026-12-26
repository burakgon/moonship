package main

import (
	"bufio"
	"bytes"
	"encoding/binary"
	"encoding/json"
	"io"
	"net/http"
	"strings"
	"time"

	"github.com/quic-go/quic-go"
	"golang.org/x/crypto/ssh"
)

// The emulator's preview server has no network socket. Exercise the real
// protocol with a fixed HTML app and refuse all other forwarding targets.
const previewReport = "p3\ncVite\ntIPv4\nn127.0.0.1:4173\np4\ncPython3\ntIPv6\nn[::1]:9292\np5\ncUnknown\nn*:2020\n"
const previewInventory = `[{"port":4173,"runtime":"Vite","ipv6":false},{"port":9292,"runtime":"Python","ipv6":true}]`

const previewHTML = `<!doctype html>
<html lang="en"><head><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Atlas · Preview</title>
<style>
body{color:#18263a;background:#f3f1e9;font:17px system-ui;margin:0}
main{padding:28px;margin:auto;max-width:580px}
nav{display:flex;justify-content:space-between;align-items:center;font-weight:700}
header{margin:38px auto 26px;padding:23px;border-radius:24px;background:#184940;color:white}
h1{font-size:40px;line-height:1.12;margin:16px auto;letter-spacing:-1px}
button{font:600 17px system-ui;background:#e6cc73;color:#102a20;border:none;border-radius:24px;padding:11px 16px}
a{color:inherit}h2{font-size:24px}
</style></head><body><main>
<nav><span>ATLAS</span><a href="/evening">Itinerary</a></nav>
<header><div>FRI 17 · JUNE</div><h1 id="title">An evening on the coast</h1>
<p>Walk to the lighthouse before sunset.</p>
<button id="visit" onclick="fetch('/check',{method:'POST',body:'checked'}).then(r=>r.text()).then(text=>this.textContent=text)">Save trip</button>
</header>
<h2>Harbour walk</h2><p id="distance">Coastal trail · 4.2 km</p>
<script>fetch('/detail').then(r=>r.text()).then(t=>document.querySelector('#distance').textContent=t)</script>
</main></body></html>`

func previewRequest(input io.Reader, output io.Writer) {
	req, err := http.ReadRequest(bufio.NewReader(io.LimitReader(input, 65536)))
	if err != nil {
		return
	}
	defer req.Body.Close()
	content := "text/plain; charset=utf-8"
	status, body := 200, ""
	switch req.URL.Path {
	case "/":
		content, body = "text/html; charset=utf-8", previewHTML
	case "/detail":
		body = "Coastal trail · 4.2 km · Ferry at 18:00"
	case "/check":
		data, err := io.ReadAll(io.LimitReader(req.Body, 64))
		if err != nil || req.Method != "POST" || string(data) != "checked" {
			return
		}
		body = "Trip saved"
	case "/evening":
		content = "text/html; charset=utf-8"
		body = `<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1"><title>Evening plan</title></head><body><h1>Evening plan</h1><p>Board the ferry at 18:00</p><a href="/">Atlas</a></body></html>`
	case "/bytes":
		content, body = "application/octet-stream", strings.Repeat("01a", 180000)
	default:
		status = 404
	}
	response := &http.Response{StatusCode: status, Proto: "HTTP/1.1", ProtoMajor: 1, ProtoMinor: 1, Header: http.Header{
		"Content-Type": {content}, "Cache-Control": {"no-store"},
	}, Close: true, ContentLength: int64(len(body)), Body: io.NopCloser(strings.NewReader(body))}
	_ = response.Write(output)
}

// "localhost" leads to all of a computer's own addresses.
func previewAt(host string, port int) bool {
	return host == "localhost" && (port == 4173 || port == 9292) || host == "::1" && port == 9292
}

func previewSSH(req ssh.NewChannel) {
	var dest struct {
		Host   string
		Port   uint32
		Origin string
		Local  uint32
	}
	if ssh.Unmarshal(req.ExtraData(), &dest) != nil || !previewAt(dest.Host, int(dest.Port)) {
		_ = req.Reject(ssh.ConnectionFailed, "Connection refused")
		return
	}
	stream, messages, err := req.Accept()
	if err != nil {
		return
	}
	defer stream.Close()
	go ssh.DiscardRequests(messages)
	previewRequest(stream, stream)
}

type testFrameReader struct {
	reader io.Reader
	frame  *bytes.Reader
}

func readTestFrame(r io.Reader, limit uint32) ([]byte, error) {
	var header [4]byte
	if _, err := io.ReadFull(r, header[:]); err != nil {
		return nil, err
	}
	n := binary.BigEndian.Uint32(header[:])
	if n < 1 || n > limit {
		return nil, io.EOF
	}
	data := make([]byte, n)
	_, err := io.ReadFull(r, data)
	return data, err
}
func (r *testFrameReader) Read(p []byte) (int, error) {
	if r.frame == nil || r.frame.Len() == 0 {
		data, err := readTestFrame(r.reader, 65536)
		if err != nil {
			return 0, err
		}
		r.frame = bytes.NewReader(data)
	}
	return r.frame.Read(p)
}

type testFrameWriter struct{ writer io.Writer }

func (w testFrameWriter) Write(p []byte) (int, error) {
	n := 0
	for len(p) > 0 {
		size := min(len(p), 23761)
		msg := binary.BigEndian.AppendUint32(nil, uint32(size))
		if _, err := w.writer.Write(append(msg, p[:size]...)); err != nil {
			return n, err
		}
		n += size
		p = p[size:]
	}
	return n, nil
}
func previewDirect(s *quic.Stream) {
	_ = s.SetDeadline(time.Now().Add(12 * time.Second))
	opening, err := readTestFrame(s, 4096)
	var entry struct {
		Port    int
		Runtime string
		IPv6    bool
	}
	if err != nil || json.Unmarshal(opening, &entry) != nil ||
		!((entry.Port == 4173 && entry.Runtime == "Vite" && !entry.IPv6) ||
			(entry.Port == 9292 && entry.Runtime == "Python" && entry.IPv6)) {
		_, _ = s.Write([]byte{0})
		return
	}
	_, _ = s.Write([]byte{1})
	previewRequest(&testFrameReader{reader: s}, testFrameWriter{s})
	_, _ = s.Write(make([]byte, 4))
}

func previewReach(s *quic.Stream) {
	_ = s.SetDeadline(time.Now().Add(12 * time.Second))
	opening, err := readTestFrame(s, 4096)
	var place struct {
		Host string
		Port int
	}
	if err != nil || json.Unmarshal(opening, &place) != nil || !previewAt(place.Host, place.Port) {
		_, _ = s.Write([]byte{5})
		return
	}
	_, _ = s.Write([]byte{1})
	previewRequest(s, s)
}
