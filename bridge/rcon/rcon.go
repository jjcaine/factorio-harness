// Package rcon is a minimal client for Factorio's RCON (Source RCON protocol).
//
// One goroutine owns the TCP connection. Everyone else sends it requests over
// a channel and waits for the reply on a per-request channel. That way no two
// commands ever interleave on the wire, and we never need a mutex.
package rcon

import (
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"time"
)

const (
	typeAuth    = 3
	typeCommand = 2
)

type request struct {
	command string
	reply   chan result
}

type result struct {
	body string
	err  error
}

// Client sends commands to the game. Safe to use from many goroutines.
type Client struct {
	addr     string
	password string
	requests chan request
}

// New starts the connection-owning goroutine and returns immediately.
// The goroutine connects lazily and reconnects after any error.
func New(addr, password string) *Client {
	c := &Client{addr: addr, password: password, requests: make(chan request)}
	go c.run()
	return c
}

// Exec runs one console command (e.g. "/silent-command rcon.print(1)") and
// returns whatever the game printed.
func (c *Client) Exec(command string, timeout time.Duration) (string, error) {
	req := request{command: command, reply: make(chan result, 1)}
	select {
	case c.requests <- req:
	case <-time.After(timeout):
		return "", errors.New("rcon: busy, request not accepted in time")
	}
	select {
	case r := <-req.reply:
		return r.body, r.err
	case <-time.After(timeout):
		return "", errors.New("rcon: timed out waiting for reply")
	}
}

func (c *Client) run() {
	var conn net.Conn
	var nextID int32 = 1
	for req := range c.requests {
		if conn == nil {
			var err error
			conn, err = c.dial()
			if err != nil {
				req.reply <- result{err: err}
				continue
			}
		}
		nextID++
		body, err := roundTrip(conn, nextID, typeCommand, req.command)
		if err != nil {
			log.Printf("rcon: dropping connection: %v", err)
			_ = conn.Close()
			conn = nil
		}
		req.reply <- result{body: body, err: err}
	}
}

func (c *Client) dial() (net.Conn, error) {
	conn, err := net.DialTimeout("tcp", c.addr, 5*time.Second)
	if err != nil {
		return nil, fmt.Errorf("rcon: dial %s: %w", c.addr, err)
	}
	if _, err := roundTrip(conn, 1, typeAuth, c.password); err != nil {
		_ = conn.Close()
		return nil, fmt.Errorf("rcon: auth: %w", err)
	}
	log.Printf("rcon: connected to %s", c.addr)
	return conn, nil
}

// roundTrip writes one packet and reads one reply packet.
// Packet layout: int32 size | int32 id | int32 type | body | 0x00 0x00
func roundTrip(conn net.Conn, id, kind int32, body string) (string, error) {
	_ = conn.SetDeadline(time.Now().Add(30 * time.Second))

	payload := make([]byte, 0, 10+len(body))
	payload = binary.LittleEndian.AppendUint32(payload, uint32(id))
	payload = binary.LittleEndian.AppendUint32(payload, uint32(kind))
	payload = append(payload, body...)
	payload = append(payload, 0, 0)

	packet := binary.LittleEndian.AppendUint32(nil, uint32(len(payload)))
	packet = append(packet, payload...)
	if _, err := conn.Write(packet); err != nil {
		return "", err
	}

	var size int32
	if err := binary.Read(conn, binary.LittleEndian, &size); err != nil {
		return "", err
	}
	buf := make([]byte, size)
	if _, err := io.ReadFull(conn, buf); err != nil {
		return "", err
	}
	replyID := int32(binary.LittleEndian.Uint32(buf[0:4]))
	if replyID == -1 {
		return "", errors.New("authentication rejected")
	}
	return string(buf[8 : len(buf)-2]), nil
}
