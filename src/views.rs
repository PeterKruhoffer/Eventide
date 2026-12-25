use super::{Connection, Desk, Form, Response, Result, Revision};
use maud::{DOCTYPE, Html as Markup, html};

fn page(title: &str, nav: Markup, body: Markup) -> Response {
    let doc = html! {(DOCTYPE) html lang="en" {
        head {meta charset="utf-8";meta name="viewport" content="width=device-width,initial-scale=1";
            title {(title) " · Eventide"} style {(Markup::from_already_escaped_const(include_str!("style.css")))} }
        body {header {a class="brand" href="/" {i {} "Eventide"} (nav)} main {(body)}}
    }};
    Response::new(doc.into_string()).with_header("content-type","text/html; charset=utf-8")
        .with_header("cache-control","private, no-store")
        .with_header("content-security-policy","default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'self'")
}

fn hidden(token: &str, id: i64) -> Markup {
    html! {input type="hidden" name="_token" value=(token); input type="hidden" name="revision" value=(id);}
}

fn print() -> Markup {
    html! {svg viewBox="0 0 480 160" aria-hidden="true" {
        circle cx="305" cy="88" r="70" fill="#ff9564" {}
        path fill="#77b9a7" d="M0 63 Q100 16 240 87 T480 46 V160 H0Z" {}
        path fill="#287b72" d="M0 76 C145 135 310 31 480 100 V160 H0Z" {}
        path fill="#124f4d" d="M0 95 C176 63 216 159 480 93 V160 H0Z" {}
        @for y in (0..60).step_by(7) {path transform=(format!("translate(0 {y})")) fill="none" stroke="#88c8ae" d="M0 104 C176 72 216 168 480 102" {}}
    }}
}

pub fn login(token: &str, failed: bool) -> Response {
    page("Staff sign-in",html!{},html!{
        article class="login" {(print()) section {
            small {"Staff access"} h1 {"Sign in"}
            @if failed {p role="alert" {"That access key didn’t match. Try again."}}
            form method="post" action="/login" {(hidden(token,0))
                label {"Team access key" input type="password" name="password" required autocomplete="current-password";}
                button {"Open workspace →"}
            }
            p {"Attending an event? Use the public link from your host."}
        }}
    }).with_status(if failed{401}else{200})
}

impl Revision {
    fn policy(&self) -> &'static str {
        if self.automatic {
            "Automatic acceptance"
        } else {
            "Manual review"
        }
    }
}

fn details(r: &Revision) -> Markup {
    let when = |s: &str| s.replace('T', " · ");
    html! {small {"Version " (r.version)} h2 {(r.title)}
        p {strong {(r.venue)}}
        p {(when(&r.starts)) " to " @if r.starts.get(..10)==r.ends.get(..10) {(r.ends.get(11..).unwrap_or_default())} @else {(when(&r.ends))} br; (r.zone)}
        b {(r.seats) @if r.seats==1 {" seat"} @else {" seats"} " · " (r.policy())}
    }
}

pub fn signup(token: &str, r: &Revision, error: Option<&str>) -> Response {
    page(&r.title,html!{},html!{
        div class="grid public" {
            article {(print()) section {(details(r))}}
            section {small {"Guest registration"} h1 {"Request a seat"}
                @if r.automatic {
                    p {"If a seat is available, we’ll confirm it immediately. If the event is full, your request stays pending for the host to review."}
                } @else {p {"Your host reviews each request. A seat isn’t guaranteed."}}
                @if let Some(e)=error {p role="alert" {(e)}}
                form method="post" {(hidden(token,r.id))
                    label {"Full name" input name="name" autocomplete="name" required maxlength="250";}
                    label {"Email address" input type="email" name="email" autocomplete="email" required maxlength="250";}
                    label {(r.question) input name="answer" required maxlength="250";}
                    button {"Send request →"}
                }
            }
        }
    }).with_status(if error.is_some(){422}else{200})
}

pub fn receipt(r: &Revision, accepted: Option<bool>) -> Response {
    let (title, message) = match accepted {
        None => (
            "Already applied",
            "We kept the original request for this email. No new seat was booked. Contact the host to check your status.",
        ),
        Some(true) => (
            "Seat confirmed",
            "You have a seat. No further approval is needed.",
        ),
        Some(false) if r.automatic => (
            "Pending review",
            "The event is full. Your request is with the host. You don’t have a confirmed seat.",
        ),
        Some(false) => (
            "Pending review",
            "Your request is with the host. This is not a seat confirmation.",
        ),
    };
    page(
        title,
        html! {},
        html! {article class="login" {(print()) section {
            small {(r.title)} h1 {(title)} p {(message)}
        }}},
    )
}

fn editor(token: &str, r: Option<&Revision>, retry: Option<&Form>) -> Markup {
    let value = |key, original: String| retry.map_or(original, |f| f.field(key).to_owned());
    let automatic = retry.map_or_else(
        || r.is_some_and(|x| x.automatic),
        |f| f.field("automatic") == "1",
    );
    html! {form method="post" {(hidden(token,r.map_or(0,|x|x.id)))
        @for (key,label,kind,original) in [
            ("title","Event title","text",r.map(|x|x.title.clone())),("venue","Venue","text",r.map(|x|x.venue.clone())),
            ("zone","Time zone","text",Some(r.map_or("Europe/Copenhagen",|x|&x.zone).into())),
            ("starts","Start","datetime-local",r.map(|x|x.starts.clone())),("ends","End","datetime-local",r.map(|x|x.ends.clone())),
            ("seats","Seats","number",Some(r.map_or(1,|x|x.seats).to_string())),
            ("question","Required question","text",Some(r.map_or("Job title",|x|&x.question).into()))] {
            label {(label) input name=(key) type=(kind) value=(value(key,original.unwrap_or_default())) required maxlength="250";}
        }
        label {"New requests" select name="automatic" {
            option value="0" selected[!automatic] {"Manual review"}
            option value="1" selected[automatic] {"Automatic acceptance"}
        }}
        p {"Automatic acceptance confirms new requests while seats remain. Existing requests keep their status."}
        button name="action" value="save" {"Save draft"}
    }}
}

impl Desk<'_> {
    pub fn render(
        &self,
        db: &Connection,
        token: &str,
        error: Option<(&Form, &str)>,
    ) -> Result<Response> {
        let mut history=db.prepare("SELECT version,state,note,decided,title FROM revisions WHERE team=? AND decided IS NOT NULL ORDER BY id DESC")?;
        let decisions = history
            .query_map([self.team], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut roster=db.prepare("SELECT g.id,g.name,g.email,g.answer,g.accepted,r.question FROM guests g JOIN revisions r ON g.revision=r.id WHERE g.team=? ORDER BY g.id")?;
        let guests = roster
            .query_map([self.team], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let retry = error
            .map(|(f, _)| f)
            .filter(|f| f.field("action") == "save");
        let manager = self.role == "Manager";
        Ok(page(
            "Workspace",
            html! {form method="post" action="/logout" {(hidden(token,0)) (self.role) button class="link" {"Sign out"}}},
            html! {
                small {(self.team) " / Private workspace"} h1 {"Event desk"}
                @if let Some((_,message))=error {p role="alert" {(message)}}
                div class="grid" {
                    div {
                        article {
                            @if let Some(r)=self.current {
                                section {
                                    div class="row" {b {(r.state)} @if r.state!="Approved" {"Private"}}
                                    (details(r)) p {"Required question: " strong {(r.question)}}
                                    @if r.state=="Rejected" {p role="alert" {"Administrator: " (r.note)}}
                                    @if manager && r.state=="Draft" {
                                        form method="post" {(hidden(token,r.id)) button name="action" value="submit" {"Submit saved draft →"}}
                                    }
                                    @if r.state=="Submitted" {
                                        @if manager {p {"Awaiting administrator review."}} @else {
                                            form method="post" {(hidden(token,r.id)) button name="action" value="approve" {"Approve and publish"}}
                                            form method="post" {(hidden(token,r.id)) label {"Reason for rejection" input name="note" required maxlength="250";}
                                                button class="secondary" name="action" value="reject" {"Reject with note"}}
                                        }
                                    }
                                    @if manager && r.state!="Submitted" {
                                        details open[retry.is_some() || r.state=="Rejected"] {summary {@if r.state=="Approved" {"Draft a revision"} @else {"Edit draft"}} (editor(token,Some(r),retry))}
                                    }
                                }
                            } @else {section {h2 {"New event"} @if manager {(editor(token,None,retry))} @else {p {"Waiting for a manager to create a draft."}}}}
                        }
                        @if !decisions.is_empty() {section {h3 {"Approval history"}
                            @for (v,state,note,at,title) in decisions {div class="entry" {strong {"V" (v) " · " (state) " · " (title)} p {(at) " UTC"} (note)}}
                        }}
                    }
                    div {
                        @if let Some(r)=self.live {
                            section class="live" {small {"Live · Version " (r.version) " · " (r.policy())} h2 {(r.title)} a href=(format!("/event/{}",self.team)) {"Open public registration ↗"}}
                            section {small {"Private"} h2 {"Guest roster"} b {(self.filled) " of " (r.seats) " seats filled"}
                                @if self.filled>=r.seats {p {"No seats left. Further requests stay pending."}}
                                @if guests.is_empty() {p {"No requests yet. Share the public link to invite guests."}}
                                @for (id,name,email,answer,accepted,question) in guests {
                                    div class="entry" {div class="row" {strong {(name)} b class=[(!accepted).then_some("pending")] {@if accepted {"Accepted"} @else {"Pending"}}}
                                        (email) p {(question) ": " strong {(answer)}}
                                        @if !accepted && self.filled<r.seats {form method="post" {(hidden(token,r.id)) input type="hidden" name="guest" value=(id);button name="action" value="accept" {"Accept guest"}}}
                                    }
                                }
                            }
                        } @else {article {(print()) section {small {"Not published"} h2 {"Registration is closed"} p {"An administrator must approve the submitted draft before guests can apply."}}}}
                    }
                }
            },
        ))
    }
}
