//! The server: one thread per connection, from the home network only. Every request leaves its
//! line in the audit trail before it gets its reply; without that line there is no reply.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::format::{self, Reply};
use crate::home::is_home;
use crate::http::{Bad, Conn};
use crate::trail::{Entry, Trail};
use crate::{Answer, Asked, Peeso, Who};

/// Connections at a time; one more is told to come back.
const MOST: usize = 64;
/// How long a stream stays open for what is still being found out.
const STREAM_WAIT: Duration = Duration::from_secs(10);
/// How long a reply that isn't streamed waits for it.
const WHOLE_WAIT: Duration = Duration::from_secs(3);

const BROKEN: Bad = Bad(500, "something went wrong in peesoML; its own log says more");

struct Server<P> {
    peeso: P,
    trail: Trail,
    started: u64,
    count: AtomicU64,
}

/// What a request came to: the reply still to be sent.
enum Out {
    Json(u16, String),
    Events(Who, Reply, Answer, bool),
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The route as the trail names it; an unknown path could hold anything.
fn route(path: &str) -> &'static str {
    match path.trim_end_matches('/') {
        "/v1/models" => "/v1/models",
        "/v1/models/peeso" => "/v1/models/peeso",
        "/v1/chat/completions" => "/v1/chat/completions",
        _ => "other",
    }
}

/// Serves until the process ends.
pub fn run<P: Peeso + 'static>(listener: TcpListener, peeso: P, trail: Trail) -> io::Result<()> {
    let server = Arc::new(Server { peeso, trail, started: seconds(), count: AtomicU64::new(0) });
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            // Out of file handles, say: a pause instead of a busy loop.
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        let taken = open.fetch_add(1, Ordering::SeqCst) + 1;
        let (server, open) = (Arc::clone(&server), Arc::clone(&open));
        let done = Arc::clone(&open);
        let spawned = thread::Builder::new().spawn(move || {
            if let Err(e) = catch_unwind(AssertUnwindSafe(|| server.connection(stream, taken > MOST))).unwrap_or(Ok(())) {
                eprintln!("(a reply could not be sent: {})", e.kind());
            }
            open.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            done.fetch_sub(1, Ordering::SeqCst);
        }
    }
    Ok(())
}

impl<P: Peeso> Server<P> {
    fn connection(&self, stream: TcpStream, full: bool) -> io::Result<()> {
        let start = Instant::now();
        let note = |who: Option<&Who>, route: &str, status: u16| {
            let (account, key) = who.map_or(("-", "-"), |w| (w.account.as_str(), w.key.as_str()));
            self.trail.note(&Entry { account, key, route, status, ms: start.elapsed().as_millis() })
        };
        // Its address is not a home one: closed before a byte is read.
        if !stream.peer_addr().is_ok_and(|a| is_home(a.ip())) {
            return note(None, "refused: not from the home network", 0);
        }
        let mut conn = Conn::new(stream)?;
        let (mut who, mut path) = (None, "other");
        let out = if full { Err(Bad(503, "too many requests at once, try again")) } else { self.request(&mut conn, &mut who, &mut path) };
        let out = out.unwrap_or_else(|b| Out::Json(b.0, format::error(&b)));
        let status = if let Out::Json(s, _) = &out { *s } else { 200 };
        if let Err(e) = note(who.as_ref(), path, status) {
            eprintln!("(the audit trail can't be written, so nothing is answered: {e})");
            conn.json(500, &format::error(&BROKEN))?;
            conn.close();
            return Ok(());
        }
        match out {
            Out::Json(status, body) => conn.json(status, &body)?,
            Out::Events(who, reply, answer, usage) => self.stream(&mut conn, &who, &reply, answer, usage)?,
        }
        conn.close();
        Ok(())
    }

    fn request(&self, conn: &mut Conn, who: &mut Option<Who>, path: &mut &'static str) -> Result<Out, Bad> {
        let broken = |e: io::Error| {
            eprintln!("(a request failed: {e})");
            BROKEN
        };
        let mut head = conn.head()?;
        *path = route(&head.path);
        *who = match &head.bearer {
            Some(key) => self.peeso.who(key).map_err(broken)?,
            None => None,
        };
        let Some(who) = who.as_ref() else { return Err(Bad(401, "a valid API key is needed; `peeso-cli account apikey create <account>` makes one")) };
        match (head.method.as_str(), *path) {
            ("GET", "/v1/models") => return Ok(Out::Json(200, format::models(self.started))),
            ("GET", "/v1/models/peeso") => return Ok(Out::Json(200, format::one_model(self.started))),
            ("POST", "/v1/chat/completions") => {}
            (_, "other") => return Err(Bad(404, "peeso has /v1/models and /v1/chat/completions")),
            _ => return Err(Bad(405, "that is not how this address is used")),
        }
        let r = format::read(&conn.body(&mut head)?)?;
        if format::is_chore(&r.asked.line) {
            *path = "/v1/chat/completions (title or summary, not a message)";
            let answer = Answer { text: format::TITLE.into(), ..Answer::default() };
            let reply = self.reply(&r.asked);
            return Ok(if r.stream { Out::Events(who.clone(), reply, answer, r.usage) } else { Out::Json(200, reply.whole(&answer)) });
        }
        let answered = catch_unwind(AssertUnwindSafe(|| self.peeso.answer(who, &r.asked)));
        let mut answer = answered.map_err(|_| BROKEN)?.map_err(broken)?;
        let reply = self.reply(&r.asked);
        if r.stream {
            return Ok(Out::Events(who.clone(), reply, answer, r.usage));
        }
        if let Some(rest) = answer.more.then(|| self.peeso.rest(who, WHOLE_WAIT)).flatten() {
            answer.text = format!("{}\n\n{rest}", answer.text);
        }
        Ok(Out::Json(200, reply.whole(&answer)))
    }

    fn reply(&self, asked: &Asked) -> Reply {
        Reply::new(format!("chatcmpl-{:x}-{:x}", self.started, self.count.fetch_add(1, Ordering::Relaxed)), seconds(), asked)
    }

    /// The answer is ready before the stream starts, so it goes out in one part.
    fn stream(&self, conn: &mut Conn, who: &Who, reply: &Reply, mut answer: Answer, usage: bool) -> io::Result<()> {
        conn.events()?;
        conn.event(&reply.first())?;
        conn.event(&reply.part(&answer.text))?;
        if let Some(rest) = answer.more.then(|| self.peeso.rest(who, STREAM_WAIT)).flatten() {
            let rest = format!("\n\n{rest}");
            conn.event(&reply.part(&rest))?;
            answer.text += &rest;
        }
        conn.event(&reply.last(&answer))?;
        if usage {
            conn.event(&reply.count(&answer.text))?;
        }
        conn.event("[DONE]")
    }
}
