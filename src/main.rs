mod views;

use jiff::{civil::DateTime, tz::TimeZone};
use laravel::{
    Application,
    foundation::ApplicationBuilder,
    http::{Request, Response},
};
use rusqlite::{Connection, OptionalExtension, Result, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, process::ExitCode};

const DB: &str = "storage/eventide.sqlite";

fn configure() -> ApplicationBuilder {
    Application::configure().with_routing(|routing, _| {
        routing
            .web(|route| {
                route.get("/", |r: Request| async move {
                    Ok::<_, laravel::Error>(views::login(&r.session()?.token(), false))
                });
                route.post("/login", login);
                route.post("/logout", |r: Request| async move {
                    r.session()?.invalidate()?;
                    Ok::<_, laravel::Error>(redirect("/"))
                });
                route.get("/staff", staff);
                route.post("/staff", staff);
                route.get("/event/{team}", public);
                route.post("/event/{team}", public);
            })
            .health("/up");
    })
}

fn main() -> ExitCode {
    if std::path::Path::new(DB).exists() {
        let mut db = Connection::open(DB).expect("Open database");
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        if tx.table_exists(None, "revisions").unwrap()
            && !tx.column_exists(None, "revisions", "automatic").unwrap()
        {
            tx.execute_batch("ALTER TABLE revisions ADD COLUMN automatic INTEGER NOT NULL DEFAULT 0 CHECK(automatic IN (0,1))").expect("Upgrade booking policy");
        }
        tx.commit().unwrap();
    }
    if std::env::args().nth(1).as_deref() == Some("team:create") {
        let team = std::env::args().nth(2).unwrap_or_default();
        if !(1..=64).contains(&team.len())
            || !team
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            eprintln!(
                "Use team:create <team-slug> with lowercase letters, digits or hyphens (1–64)."
            );
            return ExitCode::FAILURE;
        }
        std::fs::create_dir_all("storage").expect("Create storage directory");
        let mut db = Connection::open(DB).expect("Open database");
        db.execute_batch(include_str!("schema.sql"))
            .expect("Initialize database");
        let tx = db.transaction().unwrap();
        let keys =
            ["Manager", "Administrator"].map(|role| (role, uuid::Uuid::new_v4().to_string()));
        for (role, key) in &keys {
            tx.execute(
                "INSERT INTO staff(team,role,credential) VALUES(?,?,?)",
                params![team, role, Sha256::digest(key).as_slice()],
            )
            .expect("Create a new team with an unused slug");
        }
        tx.commit().unwrap();
        for (role, key) in keys {
            println!("{role}: {key}");
        }
        return ExitCode::SUCCESS;
    }
    configure().run()
}

fn redirect(path: &'static str) -> Response {
    Response::new("")
        .with_status(303)
        .with_header("location", path)
}

// Take the write lock before reading policy or counting seats, including across processes.
async fn database(
    write: bool,
    action: impl FnOnce(&Connection) -> Result<Response> + Send + 'static,
) -> Response {
    let result = tokio::task::spawn_blocking(move || -> Result<Response> {
        let mut db = Connection::open_with_flags(DB, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.pragma_update(None, "foreign_keys", true)?;
        let tx = db.transaction_with_behavior(if write {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })?;
        let response = action(&tx)?;
        tx.commit()?;
        Ok(response)
    })
    .await;
    match result {
        Ok(Ok(response)) => response,
        error => {
            eprintln!("Database request failed: {error:?}");
            Response::new("Service unavailable. Please retry.").with_status(503)
        }
    }
}

struct Form(HashMap<String, Option<String>>);
impl Form {
    fn field(&self, key: &str) -> &str {
        self.0
            .get(key)
            .and_then(Option::as_deref)
            .unwrap_or_default()
            .trim()
    }
    fn number(&self, key: &str) -> Option<i64> {
        self.field(key).parse().ok()
    }
    fn valid(&self, keys: &[&str]) -> bool {
        keys.iter()
            .all(|key| (1..=250).contains(&self.field(key).len()))
    }
}

async fn login(r: Request) -> laravel::Result<Response> {
    let session = r.session()?.clone();
    let key = Sha256::digest(Form(r.parse()?).field("password"));
    Ok(database(false, move |db| {
        let id = db
            .query_row(
                "SELECT id FROM staff WHERE credential=?",
                [key.as_slice()],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(id) = id {
            if session.regenerate().is_err() {
                return Ok(Response::new("Session unavailable").with_status(503));
            }
            session.put("staff", id);
            Ok(redirect("/staff"))
        } else {
            Ok(views::login(&session.token(), true))
        }
    })
    .await)
}

struct Revision {
    id: i64,
    version: i64,
    state: String,
    title: String,
    venue: String,
    zone: String,
    starts: String,
    ends: String,
    seats: i64,
    automatic: bool,
    question: String,
    note: String,
}

fn latest(db: &Connection, team: &str, approved_only: bool) -> Result<Option<Revision>> {
    db.query_row(
        "SELECT id,version,state,title,venue,zone,starts,ends,seats,question,note,automatic
        FROM revisions WHERE team=? AND (NOT ? OR state='Approved') ORDER BY id DESC LIMIT 1",
        params![team, approved_only],
        |r| {
            Ok(Revision {
                id: r.get(0)?,
                version: r.get(1)?,
                state: r.get(2)?,
                title: r.get(3)?,
                venue: r.get(4)?,
                zone: r.get(5)?,
                starts: r.get(6)?,
                ends: r.get(7)?,
                seats: r.get(8)?,
                question: r.get(9)?,
                note: r.get(10)?,
                automatic: r.get(11)?,
            })
        },
    )
    .optional()
}

fn filled_seats(db: &Connection, team: &str) -> Result<i64> {
    db.query_row(
        "SELECT count(*) FROM guests WHERE team=? AND accepted",
        [team],
        |r| r.get(0),
    )
}

async fn public(r: Request) -> laravel::Result<Response> {
    let team = r.route_as::<String>("team")?;
    let token = r.session()?.token();
    let post = r.method() == "POST";
    let form = Form(r.parse()?);
    Ok(database(post, move |db| {
        let Some(live) = latest(db, &team, true)? else {
            return Ok(Response::new("Event not found").with_status(404));
        };
        if !post {
            return Ok(views::signup(&token, &live, None));
        }
        if form.number("revision") != Some(live.id) {
            let message = "The event changed. Check the details and apply again.";
            return Ok(views::signup(&token, &live, Some(message)));
        }
        let email = form.field("email").to_lowercase();
        if !form.valid(&["name", "email", "answer"])
            || !email_address::EmailAddress::is_valid(&email)
            || email.contains(['<', '>'])
        {
            let message =
                "Enter your name, a valid email and the required answer (up to 250 bytes each).";
            return Ok(views::signup(&token, &live, Some(message)));
        }
        let accepted = live.automatic && filled_seats(db, &team)? < live.seats;
        let inserted = db.execute(
            "INSERT INTO guests(team,revision,name,email,answer,accepted) VALUES(?,?,?,?,?,?)
             ON CONFLICT(team,email) DO NOTHING",
            params![
                team,
                live.id,
                form.field("name"),
                email,
                form.field("answer"),
                accepted
            ],
        )?;
        Ok(views::receipt(&live, (inserted == 1).then_some(accepted)))
    })
    .await)
}

async fn staff(r: Request) -> laravel::Result<Response> {
    let session = r.session()?;
    let Some(id) = session.get::<i64>("staff") else {
        return Ok(redirect("/"));
    };
    let token = session.token();
    let post = r.method() == "POST";
    let form = Form(r.parse()?);
    Ok(database(post, move |db| {
        let Some((team, role)) = db
            .query_row("SELECT team,role FROM staff WHERE id=?", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
        else {
            return Ok(redirect("/"));
        };
        let live = latest(db, &team, true)?;
        let current = latest(db, &team, false)?;
        let filled = filled_seats(db, &team)?;
        let desk = Desk {
            team: &team,
            role: &role,
            live: live.as_ref(),
            current: current.as_ref(),
            filled,
        };
        if post {
            match desk.change(db, &form)? {
                None => return Ok(redirect("/staff")),
                Some((status, message)) => {
                    return Ok(desk
                        .render(db, &token, Some((&form, message)))?
                        .with_status(status));
                }
            }
        }
        desk.render(db, &token, None)
    })
    .await)
}

struct Desk<'a> {
    team: &'a str,
    role: &'a str,
    live: Option<&'a Revision>,
    current: Option<&'a Revision>,
    filled: i64,
}

impl Desk<'_> {
    fn change(&self, db: &Connection, f: &Form) -> Result<Option<(u16, &'static str)>> {
        let stale = Some((409, "This page is out of date. Reload before continuing."));
        let action = f.field("action");
        if action == "accept" {
            let Some(live) = self.live else {
                return Ok(stale);
            };
            if f.number("revision") != Some(live.id) {
                return Ok(stale);
            }
            if self.filled >= live.seats {
                return Ok(Some((409, "No seats left. The guest stays pending.")));
            }
            if db.execute(
                "UPDATE guests SET accepted=1 WHERE team=? AND id=? AND NOT accepted",
                params![self.team, f.number("guest")],
            )? == 0
            {
                return Ok(stale);
            }
            return Ok(None);
        }
        let id = self.current.map_or(0, |r| r.id);
        if f.number("revision") != Some(id) {
            return Ok(stale);
        }
        let state = self.current.map_or("", |r| r.state.as_str());
        match (self.role, action, state) {
            ("Manager", "save", "" | "Draft" | "Rejected" | "Approved") => {
                let Some(seats) = f.number("seats").filter(|n| *n > 0) else {
                    return Ok(Some((422, "Enter at least one seat.")));
                };
                if !f.valid(&["title", "venue", "zone", "starts", "ends", "question"]) {
                    return Ok(Some((422, "Complete all fields (up to 250 bytes each).")));
                }
                let Ok(zone) = TimeZone::get(f.field("zone")) else {
                    return Ok(Some((422, "Use a time zone such as Europe/Copenhagen.")));
                };
                let time = |key| {
                    DateTime::strptime("%Y-%m-%dT%H:%M", f.field(key))
                        .and_then(|dt| zone.to_ambiguous_timestamp(dt).unambiguous())
                };
                let (Ok(start), Ok(end)) = (time("starts"), time("ends")) else {
                    return Ok(Some((422, "Choose valid, unambiguous local times.")));
                };
                if end <= start {
                    return Ok(Some((422, "End must be after start.")));
                }
                db.execute(
                    "INSERT INTO revisions(team,version,state,title,venue,zone,starts,ends,seats,question,automatic)
                     VALUES(?,?,'Draft',?,?,?,?,?,?,?,?)",
                    params![self.team, self.live.map_or(1, |r| r.version + 1),
                        f.field("title"), f.field("venue"), f.field("zone"), f.field("starts"),
                        f.field("ends"), seats, f.field("question"), f.field("automatic") == "1"],
                )?;
            }
            ("Manager", "submit", "Draft") => {
                db.execute(
                    "UPDATE revisions SET state='Submitted' WHERE team=? AND id=?",
                    params![self.team, id],
                )?;
            }
            ("Administrator", "approve" | "reject", "Submitted") => {
                let reject = action == "reject";
                if reject && !f.valid(&["note"]) {
                    return Ok(Some((
                        422,
                        "Give the manager a reason for rejection (up to 250 bytes).",
                    )));
                }
                if !reject && self.current.unwrap().seats < self.filled {
                    return Ok(Some((
                        409,
                        "Capacity cannot be lower than the number of accepted guests.",
                    )));
                }
                let (decision, note) = if reject {
                    ("Rejected", f.field("note"))
                } else {
                    ("Approved", "")
                };
                db.execute(
                    "UPDATE revisions SET state=?,note=?,decided=CURRENT_TIMESTAMP WHERE team=? AND id=?",
                    params![decision, note, self.team, id],
                )?;
            }
            _ => {
                return Ok(Some((
                    403,
                    "Your role cannot perform this action in the current state.",
                )));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use laravel::testing::prelude::*;
    #[laravel::test]
    async fn eventide_answers_requests_and_health_probes() {
        let app = super::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .create();
        app.get("/").await.assert_ok().assert_see("Eventide");
        app.get("/up").await.assert_ok();
    }
}
