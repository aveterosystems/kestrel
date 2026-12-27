//! A server for our tools, for an agent that asks for them over HTTP and in no other way. Only this computer reaches it,
//! and only whoever has its key gets an answer. It ends when this is dropped.
//!
//! - `request`: reading a request and writing the answer to it; `slow`: tools that take longer than the agent waits

mod request;
mod slow;
#[cfg(test)]
mod tests;

use std::{
    io::{self, BufReader},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::Value;

use crate::{Tools, new_id};
use request::{Reply, Request};
use slow::Uses;

/// How long somebody without the key is listened to.
const PATIENCE: Duration = Duration::from_secs(10);
/// Antigravity gives a tool up after 180 seconds, and has no setting for a server that it was handed.
const LONGEST: Duration = Duration::from_secs(150);

pub(super) struct Server {
    address: SocketAddr,
    key: String,
    is_over: Arc<AtomicBool>,
}

impl Server {
    pub fn start(tools: Arc<dyn Tools>) -> io::Result<Self> {
        Self::with(Uses::new(tools, LONGEST))
    }

    fn with(uses: Uses) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let server = Self {
            address: listener.local_addr()?,
            key: format!("{}{}", new_id(), new_id()),
            is_over: Arc::default(),
        };
        let (is_over, allowed) = (server.is_over.clone(), format!("Bearer {}", server.key));
        let uses = Arc::new(uses);
        thread::spawn(move || {
            for caller in listener.incoming() {
                if is_over.load(Ordering::Relaxed) {
                    return;
                }
                let (uses, allowed) = (uses.clone(), allowed.clone());
                // One that can't be heard has nothing to be told either.
                let Ok(caller) = caller else { continue };
                thread::spawn(move || serve(caller, &allowed, &uses));
            }
        });
        Ok(server)
    }

    pub fn link(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// What the agent says with each request, as its `Authorization`.
    pub fn allowed(&self) -> String {
        format!("Bearer {}", self.key)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        // It waits for a caller, so it gets one. If there is none any more, it has ended already.
        let _ = TcpStream::connect(self.address);
    }
}

/// Answers one request after the other until the caller goes.
fn serve(caller: TcpStream, allowed: &str, uses: &Uses) -> io::Result<()> {
    caller.set_read_timeout(Some(PATIENCE))?;
    let mut output = caller.try_clone()?;
    let mut input = BufReader::new(caller);
    while let Some(request) = Request::read_head(&mut input)? {
        if request.allowed.as_deref() != Some(allowed) {
            return Reply::Refused.write(&mut output);
        }
        // Between two questions the agent can be quiet for as long as it likes.
        input.get_ref().set_read_timeout(None)?;
        let body = request.read_body(&mut input)?;
        answer(&request, &body, uses).write(&mut output)?;
    }
    Ok(())
}

fn answer(request: &Request, body: &[u8], uses: &Uses) -> Reply {
    if request.method != "POST" {
        return Reply::NoSuchMethod;
    }
    match serde_json::from_slice::<Value>(body) {
        // Something it only tells has no answer.
        Ok(message) if message.get("id").is_none() => Reply::Taken,
        Ok(message) => Reply::Answer(uses.answer(message)),
        Err(_) => Reply::Unread,
    }
}
