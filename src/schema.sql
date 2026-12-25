PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS staff (
    id INTEGER PRIMARY KEY,
    team TEXT NOT NULL,
    role TEXT NOT NULL CHECK(role IN ('Manager','Administrator')),
    credential BLOB NOT NULL UNIQUE,
    UNIQUE(team, role)
);
CREATE TABLE IF NOT EXISTS revisions (
    id INTEGER PRIMARY KEY,
    team TEXT NOT NULL,
    version INTEGER NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('Draft','Submitted','Rejected','Approved')),
    title TEXT NOT NULL, venue TEXT NOT NULL, zone TEXT NOT NULL,
    starts TEXT NOT NULL, ends TEXT NOT NULL,
    seats INTEGER NOT NULL CHECK(seats > 0), question TEXT NOT NULL,
    automatic INTEGER NOT NULL DEFAULT 0 CHECK(automatic IN (0,1)),
    note TEXT NOT NULL DEFAULT '', decided TEXT,
    UNIQUE(team, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS published ON revisions(team, version) WHERE state='Approved';
CREATE TABLE IF NOT EXISTS guests (
    id INTEGER PRIMARY KEY,
    team TEXT NOT NULL, revision INTEGER NOT NULL,
    name TEXT NOT NULL, email TEXT NOT NULL, answer TEXT NOT NULL,
    accepted INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(team, revision) REFERENCES revisions(team, id),
    UNIQUE(team, email)
);
