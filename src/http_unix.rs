// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

//! Minimal HTTPS client for Linux and macOS.
//!
//! Windows uses WinHTTP so the executable can stay self-contained. Unix builds
//! use a small Rust TLS stack instead, which keeps the same `request` API and
//! the same redirect/response handling without linking a system HTTP library.

use std::io::Read;
use std::time::Duration;

const MAX_BODY: usize = 24 * 1024 * 1024;

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_write(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(25))
        .user_agent("NexulonSwitcher/1.0")
        .build()
}

fn read_response(response: ureq::Response) -> Result<Response, String> {
    let status = response.status();
    let mut body = Vec::new();
    response
        .into_reader()
        .take((MAX_BODY + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|error| format!("The download stopped early: {error}"))?;
    if body.len() > MAX_BODY {
        return Err("That file is too large to download.".into());
    }
    Ok(Response { status, body })
}

/// Perform one HTTP(S) request. Redirects are followed by the agent.
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<Response, String> {
    let mut request = agent().request(method, url);
    for (name, value) in headers {
        request = request.set(name, value);
    }
    let outcome = match body {
        Some(bytes) => request.send_bytes(bytes),
        None => request.call(),
    };
    match outcome {
        Ok(response) => read_response(response),
        // The app checks status codes itself, so a 4xx/5xx is still a normal
        // response rather than a transport failure.
        Err(ureq::Error::Status(_, response)) => read_response(response),
        Err(ureq::Error::Transport(error)) => Err(format!("The request failed: {error}")),
    }
}

/// The Riot Client's local API uses a self-signed certificate. That client does
/// not exist on Linux or macOS, and the bundled TLS stack intentionally
/// validates every certificate, so local token reads are unavailable here.
pub fn request_local(
    _method: &str,
    _url: &str,
    _headers: &[(&str, &str)],
    _body: Option<&[u8]>,
) -> Result<Response, String> {
    Err("The Riot Client's local sign-in service is only available on Windows.".into())
}
