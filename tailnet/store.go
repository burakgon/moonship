package tailnet

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/json"
	"errors"
	"net/netip"
	"os"
	"path/filepath"
	"sync"

	"tailscale.com/ipn"
)

// store is what the library keeps between two runs, the keys of this device
// among it: in one file that is sealed with a key of the system's keychain.
type store struct {
	mu    sync.Mutex
	path  string
	seal  cipher.AEAD
	kept  map[ipn.StateKey][]byte
	whose State
}

// whoKey is the entry of the file that is Moonship's own: whose the sign-in
// is, for a screen that shows it before the network answers.
const whoKey = ipn.StateKey("moonship-who")

// openStore reads the file in folder. One that key does not open, as after a
// backup went to another phone, is as good as none: a person signs in again.
func openStore(folder string, key []byte) (*store, error) {
	if folder == "" || len(key) != 32 {
		return nil, errors.New("no place or no key for the sign-in")
	}
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, err
	}
	seal, err := cipher.NewGCM(block)
	if err != nil {
		return nil, err
	}
	if err := os.MkdirAll(folder, 0o700); err != nil {
		return nil, err
	}
	s := &store{path: filepath.Join(folder, "signed-in"), seal: seal, kept: map[ipn.StateKey][]byte{}}
	sealed, err := os.ReadFile(s.path)
	if err != nil || len(sealed) < seal.NonceSize() {
		return s, nil
	}
	plain, err := seal.Open(nil, sealed[:seal.NonceSize()], sealed[seal.NonceSize():], nil)
	if err != nil || json.Unmarshal(plain, &s.kept) != nil || s.kept == nil {
		s.kept = map[ipn.StateKey][]byte{}
	}
	_ = json.Unmarshal(s.kept[whoKey], &s.whose)
	for i, computer := range s.whose.Computers {
		if address, err := netip.ParseAddr(computer.Address); err == nil {
			s.whose.Computers[i].all = []netip.Addr{address}
		}
	}
	return s, nil
}

// ReadState implements ipn.StateStore.
func (s *store) ReadState(id ipn.StateKey) ([]byte, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	kept, there := s.kept[id]
	if !there {
		return nil, ipn.ErrStateNotExist
	}
	return append([]byte(nil), kept...), nil
}

// WriteState implements ipn.StateStore.
func (s *store) WriteState(id ipn.StateKey, bytes []byte) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.writeLocked(id, bytes)
}

func (s *store) writeLocked(id ipn.StateKey, bytes []byte) error {
	if bytes == nil {
		delete(s.kept, id)
	} else {
		s.kept[id] = append([]byte(nil), bytes...)
	}
	plain, err := json.Marshal(s.kept)
	if err != nil {
		return err
	}
	nonce := make([]byte, s.seal.NonceSize())
	if _, err := rand.Read(nonce); err != nil {
		return err
	}
	file, err := os.OpenFile(s.path+".new", os.O_WRONLY|os.O_CREATE|os.O_TRUNC, 0o600)
	if err != nil {
		return err
	}
	_, err = file.Write(s.seal.Seal(nonce, nonce, plain, nil))
	if err == nil {
		err = file.Sync()
	}
	if closed := file.Close(); err == nil {
		err = closed
	}
	if err != nil {
		return err
	}
	return os.Rename(s.path+".new", s.path)
}

// who is whose the sign-in is, as it was kept last.
func (s *store) who() State {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.whose
}

// keep keeps whose it is, with the other computers as they were listed.
func (s *store) keep(state State) {
	whose := State{SignedIn: true, Account: state.Account, Network: state.Network, Name: state.Name, Address: state.Address}
	for _, computer := range state.Computers {
		computer.Online = false
		whose.Computers = append(whose.Computers, computer)
	}
	told, err := json.Marshal(whose)
	if err != nil {
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if string(told) == string(s.kept[whoKey]) {
		return
	}
	s.whose = whose
	_ = s.writeLocked(whoKey, told)
}
