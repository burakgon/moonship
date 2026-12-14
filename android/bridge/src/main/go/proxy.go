package main

import (
	"bufio"
	"context"
	"crypto/tls"
	"encoding/base64"
	"encoding/binary"
	"io"
	"net"
	"net/netip"
	"strconv"
	"strings"
	"time"
	"unicode"
)

type proxyConfig struct {
	Kind, Host, Username, Password string
	Port                           int
}

func (p *proxyConfig) dial(ctx context.Context, host string, port int) (net.Conn, error) {
	if !validHost(p.Host) || p.Port <= 0 || p.Port > 65535 || len(p.Username) > 255 || len(p.Password) > 255 ||
		(p.Password != "" && p.Username == "") || strings.ContainsFunc(p.Username+p.Password, unicode.IsControl) {
		return nil, invalid
	}
	dialer := net.Dialer{KeepAlive: 15 * time.Second}
	raw, err := dialer.DialContext(ctx, "tcp", net.JoinHostPort(p.Host, strconv.Itoa(p.Port)))
	if err != nil {
		return nil, err
	}
	stop := context.AfterFunc(ctx, func() { _ = raw.Close() })
	success := false
	defer func() {
		stop()
		if !success {
			_ = raw.Close()
		}
	}()
	var conn net.Conn = raw
	switch p.Kind {
	case "SOCKS5":
		err = p.socks(conn, host, port)
	case "HTTP", "HTTPS":
		if p.Kind == "HTTPS" {
			encrypted := tls.Client(raw, &tls.Config{ServerName: p.Host, MinVersion: tls.VersionTLS12})
			if encrypted.HandshakeContext(ctx) != nil {
				return nil, badProxy
			}
			conn = encrypted
		}
		conn, err = p.connect(conn, host, port)
	default:
		return nil, invalid
	}
	if err != nil || !stop() {
		return nil, badProxy
	}
	success = true
	return conn, nil
}

func (p *proxyConfig) socks(conn net.Conn, host string, port int) error {
	var method byte
	if p.Username != "" {
		method = 2
	}
	if _, err := conn.Write([]byte{5, 1, method}); err != nil {
		return err
	}
	var answer [4]byte
	if _, err := io.ReadFull(conn, answer[:2]); err != nil || answer[0] != 5 || answer[1] != method {
		return badProxy
	}
	if method == 2 {
		auth := append([]byte{1, byte(len(p.Username))}, p.Username...)
		auth = append(auth, byte(len(p.Password)))
		auth = append(auth, p.Password...)
		if _, err := conn.Write(auth); err != nil {
			return err
		}
		if _, err := io.ReadFull(conn, answer[:2]); err != nil || answer[0] != 1 || answer[1] != 0 {
			return badProxy
		}
	}
	message := []byte{5, 1, 0}
	if address, err := netip.ParseAddr(host); err == nil {
		if address.Is4() {
			message = append(message, 1)
		} else {
			message = append(message, 4)
		}
		message = append(message, address.AsSlice()...)
	} else {
		message = append(message, 3, byte(len(host)))
		message = append(message, host...)
	}
	message = binary.BigEndian.AppendUint16(message, uint16(port))
	if _, err := conn.Write(message); err != nil {
		return err
	}
	if _, err := io.ReadFull(conn, answer[:]); err != nil || answer[0] != 5 || answer[1] != 0 || answer[2] != 0 {
		return badProxy
	}
	var n int64
	switch answer[3] {
	case 1:
		n = 4
	case 4:
		n = 16
	case 3:
		if _, err := io.ReadFull(conn, answer[:1]); err != nil {
			return badProxy
		}
		n = int64(answer[0])
	default:
		return badProxy
	}
	_, err := io.CopyN(io.Discard, conn, n+2)
	return err
}

type buffered struct {
	net.Conn
	source *bufio.Reader
}

func (b *buffered) Read(dst []byte) (int, error) { return b.source.Read(dst) }

func (p *proxyConfig) connect(conn net.Conn, host string, port int) (net.Conn, error) {
	target := net.JoinHostPort(host, strconv.Itoa(port))
	headers := "CONNECT " + target + " HTTP/1.1\r\nHost: " + target + "\r\n"
	if p.Username != "" {
		token := base64.StdEncoding.EncodeToString([]byte(p.Username + ":" + p.Password))
		headers += "Proxy-Authorization: Basic " + token + "\r\n"
	}
	if _, err := io.WriteString(conn, headers+"\r\n"); err != nil {
		return nil, err
	}
	reader := bufio.NewReaderSize(conn, 8192)
	for total := 0; total < 8192; {
		line, err := reader.ReadSlice('\n')
		if err != nil || len(line)+total > 8192 {
			return nil, badProxy
		}
		if total == 0 {
			status := strings.Fields(string(line))
			if len(status) < 2 || (status[0] != "HTTP/1.0" && status[0] != "HTTP/1.1") || status[1] != "200" {
				return nil, badProxy
			}
		} else if string(line) == "\r\n" {
			return &buffered{conn, reader}, nil
		}
		total += len(line)
	}
	return nil, badProxy
}
