package main

import (
	"bytes"
	"image/jpeg"
	"image/png"
	"os"
	"testing"
)

// The shell fixtures need only a few known-size surfaces. Reuse the
// drawing from the browser fixture without invoking platform tools.
func prepareSimulatorImages(t *testing.T) {
	t.Helper()
	data := (&testChromium{width: 480, height: 880}).image(false)
	if err := os.WriteFile("/control/view.png", data, 0600); err != nil {
		t.Fatal(err)
	}
	for _, screen := range []struct {
		width int
		file  string
	}{{440, "cover"}, {960, "inside"}} {
		data := (&testChromium{width: screen.width, height: 880}).image(false)
		surface, err := png.Decode(bytes.NewReader(data))
		if err != nil {
			t.Fatal(err)
		}
		var frame bytes.Buffer
		if err := jpeg.Encode(&frame, surface, nil); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile("/control/"+screen.file+".jpg", frame.Bytes(), 0600); err != nil {
			t.Fatal(err)
		}
	}
}
