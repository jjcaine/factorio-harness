package main

import (
	"bytes"
	"compress/gzip"
	"database/sql"
	"encoding/json"
	"log"
	"os"
	"time"

	_ "modernc.org/sqlite" // pure-Go SQLite: no cgo, so the binary stays static
)

// Store persists game history to SQLite. One goroutine owns the database;
// the hub hands it writes over a channel, the same pattern as the RCON client.
//
//	events    - the timeline (append-only)
//	samples   - the numbers we chart, every poll
//	snapshots - a full gzipped snapshot once a minute, for replaying the map later
type Store struct {
	db         *sql.DB
	writes     chan func(*sql.DB) error
	path       string
	exportPath string // consistent copy for backups, refreshed hourly
}

const schema = `
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY, t INTEGER NOT NULL, tick INTEGER NOT NULL,
  kind TEXT NOT NULL, level TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS samples (
  t INTEGER PRIMARY KEY, tick INTEGER NOT NULL,
  pollution REAL, evolution REAL, made TEXT);
CREATE TABLE IF NOT EXISTS snapshots (
  t INTEGER PRIMARY KEY, tick INTEGER NOT NULL, gz BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS events_t ON events(t);
`

func openStore(path string) (*Store, error) {
	db, err := sql.Open("sqlite", path)
	if err != nil {
		return nil, err
	}
	db.SetMaxOpenConns(1)
	if _, err := db.Exec(schema); err != nil {
		return nil, err
	}
	s := &Store{db: db, writes: make(chan func(*sql.DB) error, 256), path: path, exportPath: path + ".export"}
	go s.run()
	go s.exportLoop(time.Hour)
	return s, nil
}

// exportLoop writes a consistent copy of the database with VACUUM INTO.
// Copying the live file while it's being written (WAL mode) can produce a
// corrupt backup; the export is always a complete, consistent database.
// It runs through the writer goroutine so it never races a write.
func (s *Store) exportLoop(every time.Duration) {
	for {
		done := make(chan struct{})
		s.enqueue(func(db *sql.DB) error {
			defer close(done)
			tmp := s.exportPath + ".tmp"
			_ = os.Remove(tmp)
			if _, err := db.Exec(`VACUUM INTO ?`, tmp); err != nil {
				return err
			}
			return os.Rename(tmp, s.exportPath)
		})
		<-done
		time.Sleep(every)
	}
}

func (s *Store) rowCounts() map[string]int64 {
	out := map[string]int64{}
	for _, t := range []string{"events", "samples", "snapshots"} {
		var n int64
		if s.db.QueryRow(`SELECT count(*) FROM `+t).Scan(&n) == nil {
			out[t] = n
		}
	}
	return out
}

func (s *Store) run() {
	for w := range s.writes {
		if err := w(s.db); err != nil {
			log.Printf("store: %v", err)
		}
	}
}

// enqueue never blocks the poller: if the disk falls behind, we drop and log.
func (s *Store) enqueue(w func(*sql.DB) error) {
	select {
	case s.writes <- w:
	default:
		log.Print("store: write queue full, dropping a write")
	}
}

func (s *Store) addEvents(evs []Event) {
	if len(evs) == 0 {
		return
	}
	s.enqueue(func(db *sql.DB) error {
		tx, err := db.Begin()
		if err != nil {
			return err
		}
		for _, e := range evs {
			if _, err := tx.Exec(`INSERT INTO events(t,tick,kind,level,text) VALUES(?,?,?,?,?)`, e.Time, e.Tick, e.Kind, e.Level, e.Text); err != nil {
				_ = tx.Rollback()
				return err
			}
		}
		return tx.Commit()
	})
}

func (s *Store) addSample(p point) {
	made, _ := json.Marshal(p.Made)
	s.enqueue(func(db *sql.DB) error {
		_, err := db.Exec(`INSERT OR REPLACE INTO samples(t,tick,pollution,evolution,made) VALUES(?,?,?,?,?)`, p.Time, p.Tick, p.Pollution, p.Evolution, string(made))
		return err
	})
}

func (s *Store) addSnapshot(t, tick int64, raw []byte) {
	var buf bytes.Buffer
	zw := gzip.NewWriter(&buf)
	_, _ = zw.Write(raw)
	_ = zw.Close()
	gz := buf.Bytes()
	s.enqueue(func(db *sql.DB) error {
		_, err := db.Exec(`INSERT OR REPLACE INTO snapshots(t,tick,gz) VALUES(?,?,?)`, t, tick, gz)
		return err
	})
}

// recentEvents and recentSamples load history at startup, so a bridge restart
// doesn't wipe the HUD.
func (s *Store) recentEvents(n int) []Event {
	rows, err := s.db.Query(`SELECT t,tick,kind,level,text FROM (SELECT * FROM events ORDER BY id DESC LIMIT ?) ORDER BY id`, n)
	if err != nil {
		log.Printf("store: %v", err)
		return nil
	}
	defer rows.Close()
	var out []Event
	for rows.Next() {
		var e Event
		if rows.Scan(&e.Time, &e.Tick, &e.Kind, &e.Level, &e.Text) == nil {
			out = append(out, e)
		}
	}
	return out
}

func (s *Store) recentSamples(since time.Duration) []point {
	cutoff := time.Now().Add(-since).UnixMilli()
	rows, err := s.db.Query(`SELECT t,tick,pollution,evolution,made FROM samples WHERE t >= ? ORDER BY t`, cutoff)
	if err != nil {
		log.Printf("store: %v", err)
		return nil
	}
	defer rows.Close()
	var out []point
	for rows.Next() {
		var p point
		var made string
		if rows.Scan(&p.Time, &p.Tick, &p.Pollution, &p.Evolution, &made) == nil {
			_ = json.Unmarshal([]byte(made), &p.Made)
			out = append(out, p)
		}
	}
	return out
}
