use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use super::port::BrowserMeetingPort;
use super::protocol::{
    EndpointRecord, ExtensionEvent, ExtensionMessage, Hello, HelloReply, MAX_FRAME_BYTES,
    PROTOCOL_VERSION, encode_frame,
};
use super::relay::Relay;
use super::route::{BrowserMeetingRoute, Peer};

pub const ENDPOINT_DIR_NAME: &str = "anarlog-browser-meeting";
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);
const FAREWELL_TIMEOUT: Duration = Duration::from_secs(1);

pub type Closing = watch::Receiver<bool>;

async fn closed(closing: &mut Closing) {
    let _ = closing.wait_for(|closed| *closed).await;
}

fn is_closed(closing: &Closing) -> bool {
    *closing.borrow() || closing.has_changed().is_err()
}

#[derive(Clone)]
pub struct Admission {
    pub secret: String,
    pub allowed_origins: Vec<String>,
}

impl Admission {
    fn admit(&self, hello: &Hello) -> Result<Peer, &'static str> {
        if hello.protocol != PROTOCOL_VERSION {
            return Err("Update Anarlog and the extension together.");
        }
        if !constant_time_eq(hello.secret.as_bytes(), self.secret.as_bytes())
            || !self.allowed_origins.contains(&hello.origin)
        {
            return Err("Open Anarlog, then click the extension again.");
        }
        Ok(Peer {
            origin: hello.origin.clone(),
            browser_pid: hello.browser_pid,
        })
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match reader.read_exact(&mut len).await {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    Ok(Some(body))
}

async fn write_json(
    writer: &mut (impl AsyncWrite + Unpin),
    value: &impl serde::Serialize,
) -> io::Result<()> {
    writer.write_all(&encode_frame(value)?).await?;
    writer.flush().await
}

async fn send(
    writer: &mut (impl AsyncWrite + Unpin),
    closing: &mut Closing,
    value: &impl serde::Serialize,
) -> io::Result<bool> {
    tokio::select! {
        biased;
        () = closed(closing) => Ok(false),
        written = write_json(writer, value) => written.map(|()| true),
    }
}

pub async fn serve_connection<S, P>(
    stream: S,
    route: Arc<BrowserMeetingRoute<P>>,
    admission: &Admission,
    mut closing: Closing,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    P: BrowserMeetingPort,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let hello = tokio::select! {
        hello = tokio::time::timeout(HELLO_TIMEOUT, read_frame(&mut reader)) => hello,
        () = closed(&mut closing) => return Ok(()),
    };
    let hello = hello.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no hello"))??;
    let hello = hello.and_then(|body| serde_json::from_slice::<Hello>(&body).ok());
    let peer = match hello.as_ref().map(|hello| admission.admit(hello)) {
        Some(Ok(peer)) => peer,
        refused => {
            let message = match refused {
                Some(Err(message)) => message,
                _ => "Update Anarlog and the extension together.",
            };
            let reply = HelloReply::Refused {
                message: message.into(),
            };
            return send(&mut writer, &mut closing, &reply).await.map(drop);
        }
    };
    let welcome = HelloReply::Welcome {
        protocol: PROTOCOL_VERSION,
    };
    if !send(&mut writer, &mut closing, &welcome).await? {
        return Ok(());
    }

    let (frames, mut incoming) = mpsc::channel::<Vec<u8>>(64);
    let reading = tokio::spawn(async move {
        while let Ok(Some(frame)) = read_frame(&mut reader).await {
            if frames.send(frame).await.is_err() {
                break;
            }
        }
    });

    let mut relay = Relay::new(peer);
    let mut poll = tokio::time::interval(POLL_INTERVAL);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut torn = false;
    let result = 'serving: loop {
        let events: Vec<ExtensionEvent> = tokio::select! {
            biased;
            () = closed(&mut closing) => break Ok(()),
            frame = incoming.recv() => match frame {
                Some(frame) => match serde_json::from_slice::<ExtensionMessage>(&frame) {
                    Ok(message @ ExtensionMessage::MeetingStart { .. }) => tokio::select! {
                        biased;
                        () = closed(&mut closing) => break Ok(()),
                        events = relay.handle(&route, message) => events,
                    },
                    Ok(message) => relay.handle(&route, message).await,
                    Err(_) => vec![],
                },
                None => break Ok(()),
            },
            _ = poll.tick() => relay.poll(&route),
        };
        if is_closed(&closing) {
            break Ok(());
        }
        for event in &events {
            match send(&mut writer, &mut closing, event).await {
                Ok(true) => {}
                Ok(false) => {
                    torn = true;
                    break 'serving Ok(());
                }
                Err(error) => break 'serving Err(error),
            }
        }
    };
    reading.abort();
    let farewell = relay.close(&route).await;
    if !torn {
        let _ = tokio::time::timeout(FAREWELL_TIMEOUT, async {
            for event in &farewell {
                write_json(&mut writer, event).await?;
            }
            writer.shutdown().await
        })
        .await;
    }
    result
}
