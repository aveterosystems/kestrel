//! As much of HTTP as an agent needs to ask for our tools: a head, a body of a known length, and one answer in one piece.

use std::io::{self, BufRead, Read, Write};

use serde_json::Value;

/// More than any head has.
const HEAD: u64 = 64 * 1024;
/// More than anything a tool is given.
const BODY: usize = 16 * 1024 * 1024;

pub(super) struct Request {
    pub method: String,
    /// What it says to be let in.
    pub allowed: Option<String>,
    length: usize,
}

impl Request {
    /// `None` if the caller has gone.
    pub fn read_head(input: &mut impl BufRead) -> io::Result<Option<Self>> {
        let mut lines = input.take(HEAD).lines();
        let Some(first) = lines.next().transpose()? else {
            return Ok(None);
        };
        let mut request = Self {
            method: first.split(' ').next().unwrap_or_default().to_owned(),
            allowed: None,
            length: 0,
        };
        for line in lines {
            let line = line?;
            if line.is_empty() {
                return Ok(Some(request));
            }
            request.take(&line)?;
        }
        Err(unreadable())
    }

    fn take(&mut self, line: &str) -> io::Result<()> {
        let (name, value) = line.split_once(':').ok_or_else(unreadable)?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => self.allowed = Some(value.to_owned()),
            "content-length" => self.length = value.parse().map_err(|_| unreadable())?,
            // Its end couldn't be told, and the rest would be taken for the next request.
            "transfer-encoding" => return Err(unreadable()),
            _ => {}
        }
        Ok(())
    }

    pub fn read_body(&self, input: &mut impl BufRead) -> io::Result<Vec<u8>> {
        if self.length > BODY {
            return Err(unreadable());
        }
        let mut body = vec![0; self.length];
        input.read_exact(&mut body)?;
        Ok(body)
    }
}

pub(super) enum Reply {
    Answer(Value),
    /// It was only told something.
    Taken,
    Unread,
    Refused,
    /// It asks for a stream, which there is none of.
    NoSuchMethod,
}

impl Reply {
    pub fn write(&self, output: &mut impl Write) -> io::Result<()> {
        let (status, body) = match self {
            Self::Answer(answer) => ("200 OK", answer.to_string()),
            Self::Taken => ("202 Accepted", String::new()),
            Self::Unread => ("400 Bad Request", String::new()),
            Self::Refused => ("401 Unauthorized", String::new()),
            Self::NoSuchMethod => ("405 Method Not Allowed", String::new()),
        };
        let length = body.len();
        write!(
            output,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
        )?;
        output.flush()
    }
}

fn unreadable() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
