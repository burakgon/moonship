//go:build !android

package tailnet

// prepare is for Android alone: every other system tells a program what the
// library asks it.
func prepare() {}

// Way is for Android as well.
func Way(string) {}
