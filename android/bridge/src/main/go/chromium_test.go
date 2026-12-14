package main

import (
	"bytes"
	"context"
	"encoding/binary"
	"encoding/json"
	"image"
	"image/color"
	"image/draw"
	"image/png"
	"io"
	"net"
	"os"
	"os/exec"
	"strconv"
	"strings"
	"testing"
	"time"
)

// Substitute only the installed desktop's browser socket inside the
// disposable emulator namespace. The Rust Core launches the real Helper
// on the original PTY and SSH launches the real relay from ChromiumTools.
func serveTestChromium(t *testing.T, ctx context.Context) {
	socket, err := net.Listen("unix", "/home/guest/runtime/browser.sock")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = socket.Close() })
	go func() {
		var state testChromium
		for {
			peer, err := socket.Accept()
			if err != nil {
				return
			}
			_ = peer.SetDeadline(time.Now().Add(6 * time.Second))
			data, err := io.ReadAll(io.LimitReader(peer, 8192))
			if err == nil {
				result := state.execute(ctx, strings.Split(string(data), "\x00"))
				code := byte(0)
				if result == nil {
					code = 1
					result = []byte("Action unavailable")
				}
				header := binary.BigEndian.AppendUint32([]byte{code}, uint32(len(result)))
				_, _ = peer.Write(header)
				_, _ = peer.Write(result)
			}
			_ = peer.Close()
		}
	}()
}

type testChromium struct {
	recording     bool
	saved         bool
	last          string
	width, height int
}

func (s *testChromium) execute(ctx context.Context, values []string) []byte {
	if len(values) == 2 && values[0] == "0" && values[1] == "status" {
		return []byte("available\n")
	}
	if len(values) < 2 {
		return nil
	}
	id, err := strconv.Atoi(values[0])
	if err != nil || id <= 0 {
		return nil
	}
	args := values[1:]
	if len(args) == 1 && args[0] == "list" {
		url := "https://preview.example.test/route?private=1"
		if _, err := os.Stat("/home/guest/navigation-changed"); err == nil {
			url += "&second=true"
		}
		reply, _ := json.Marshal([]map[string]any{{
			"page": 73, "terminal": 14, "title": "Atlas itinerary", "url": url, "visible": 1,
			"selected": true, "recording": s.recording, "feedback": 0,
		}})
		return reply
	}
	if len(args) < 2 || args[1] != "73" {
		return nil
	}
	switch args[0] {
	case "screenshot", "fullpage":
		return s.image(args[0] == "fullpage")
	case "text":
		return []byte("\"Atlas\\nA trip to the coast\"")
	case "network", "console", "picked":
		return []byte(`[{"status":"ready","method":"GET"}]`)
	case "feedback":
		reply, _ := json.Marshal(map[string]any{"action": s.last, "saved": s.saved})
		return reply
	case "snapshot":
		name := "Save trip"
		if _, err := os.Stat("/home/guest/button-changed"); err == nil {
			name = "Save changes"
		}
		reply, _ := json.Marshal([]map[string]any{
			{"id": "@1", "role": "button", "name": name, "pressed": s.saved},
			{"id": "@2", "role": "textbox", "name": "Route title", "readonly": 0},
			{"id": "@3", "role": "combobox", "name": "Transport", "disabled": "false"},
			{"id": "@4", "role": "button", "name": "Locked", "disabled": true},
		})
		return reply
	case "click", "hover":
		if len(args) != 3 || args[2] != "@1" {
			return nil
		}
		if args[0] == "click" {
			s.saved = !s.saved
		}
	case "fill":
		if len(args) != 4 || args[2] != "@2" || args[3] != "İzmir '26" {
			return nil
		}
	case "select":
		if len(args) != 4 || args[2] != "@3" || args[3] != "ferry" {
			return nil
		}
	case "viewport":
		switch strings.Join(args[2:], " ") {
		case "reset":
			s.width, s.height = 0, 0
		case "390 844":
			s.width, s.height = 390, 844
		case "820 1180":
			s.width, s.height = 820, 1180
		default:
			return nil
		}
	case "record":
		if len(args) != 3 {
			return nil
		}
		if args[2] == "start" && !s.recording {
			s.recording = true
			break
		}
		if args[2] != "stop" || !s.recording {
			return nil
		}
		s.recording = false
		file, err := os.CreateTemp("/tmp", "page-*.mp4")
		if err != nil {
			return nil
		}
		_ = file.Close()
		defer os.Remove(file.Name())
		cmd := exec.CommandContext(ctx, "/usr/bin/ffmpeg", "-nostdin", "-loglevel", "error", "-y",
			"-f", "lavfi", "-i", "color=c=0x184940:s=360x640:r=12", "-t", "1",
			"-c:v", "libx264", "-threads", "1", "-pix_fmt", "yuv420p", "-an", file.Name())
		if cmd.Run() != nil {
			return nil
		}
		data, _ := os.ReadFile(file.Name())
		return data
	case "scroll", "show", "reload", "back", "forward", "stop", "devtools":
	default:
		return nil
	}
	s.last = args[0]
	return []byte("ok")
}

func (s *testChromium) image(full bool) []byte {
	w, h := s.width, s.height
	if w == 0 {
		w, h = 800, 500
	}
	if full {
		h *= 2
	}
	canvas := image.NewRGBA(image.Rect(0, 0, w, h))
	block := func(x, y, a, b int, c color.RGBA) {
		draw.Draw(canvas, image.Rect(x, y, a, b), &image.Uniform{C: c}, image.Point{}, draw.Src)
	}
	paper := color.RGBA{243, 241, 233, 255}
	pine := color.RGBA{24, 73, 64, 255}
	sun := color.RGBA{230, 204, 115, 255}
	block(0, 0, w, h, paper)
	block(32, 32, w-32, h/2, pine)
	block(48, 66, w*2/3, 80, paper)
	block(48, 90, w/2, 100, paper)
	if s.saved {
		sun = color.RGBA{84, 197, 130, 255}
	}
	block(48, h/2-74, 198, h/2-26, sun)
	for y := h/2 + 38; y < h-60; y += 75 {
		block(36, y, w/2, y+13, pine)
		block(36, y+28, w-64, y+31, pine)
	}
	var data bytes.Buffer
	_ = png.Encode(&data, canvas)
	return data.Bytes()
}
