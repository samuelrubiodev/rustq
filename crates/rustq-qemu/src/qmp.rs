use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use rustq_core::{CoreError, CoreResult, VmRunState};

/// Lightweight pure-Rust client for QEMU Machine Protocol (QMP) over local TCP.
pub struct QmpClient;

impl QmpClient {
    const IO_TIMEOUT: Duration = Duration::from_secs(2);

    /// Allocates an ephemeral loopback TCP port on `127.0.0.1` for an isolated QEMU QMP endpoint.
    pub fn allocate_ephemeral_port() -> Option<u16> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
        listener.local_addr().ok().map(|addr| addr.port())
    }

    /// Sends a single QMP command after completing capability negotiation and returns the
    /// raw JSON response line (`{"return": ...}`).
    pub fn execute(port: u16, command: &str) -> CoreResult<String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect_timeout(&addr, Self::IO_TIMEOUT).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to connect to QMP endpoint 127.0.0.1:{port}: {err}"
            ))
        })?;
        let _ = stream.set_read_timeout(Some(Self::IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(Self::IO_TIMEOUT));

        let read_clone = stream
            .try_clone()
            .map_err(|err| CoreError::Qemu(format!("failed to clone QMP TCP stream: {err}")))?;
        let mut reader = BufReader::new(read_clone);

        // 1. Read QMP greeting: {"QMP": {"version": ..., "capabilities": [...]}}
        let greeting = Self::read_json_line(&mut reader)?;
        if !greeting.contains("\"QMP\"") {
            return Err(CoreError::Qemu(format!(
                "unexpected QMP greeting: {greeting}"
            )));
        }

        // 2. Negotiate capabilities
        Self::send_line(&mut stream, "{\"execute\":\"qmp_capabilities\"}")?;
        let cap_resp = Self::read_response_skipping_events(&mut reader)?;
        if cap_resp.contains("\"error\"") {
            return Err(CoreError::Qemu(format!(
                "QMP capability negotiation failed: {cap_resp}"
            )));
        }

        // 3. Execute requested command
        let payload = format!("{{\"execute\":\"{command}\"}}");
        Self::send_line(&mut stream, &payload)?;
        let resp = Self::read_response_skipping_events(&mut reader)?;
        if resp.contains("\"error\"") {
            let desc = extract_error_desc(&resp).unwrap_or(resp);
            return Err(CoreError::Qemu(format!(
                "QMP command '{command}' failed: {desc}"
            )));
        }

        Ok(resp)
    }

    /// Requests a graceful ACPI powerdown (`system_powerdown`).
    pub fn system_powerdown(port: u16) -> CoreResult<()> {
        Self::execute(port, "system_powerdown").map(|_| ())
    }

    /// Requests QEMU to flush virtual devices and exit cleanly (`quit`).
    pub fn quit(port: u16) -> CoreResult<()> {
        Self::execute(port, "quit").map(|_| ())
    }

    /// Requests a guest system reset (`system_reset`).
    pub fn system_reset(port: u16) -> CoreResult<()> {
        Self::execute(port, "system_reset").map(|_| ())
    }

    /// Pauses guest CPU execution (`stop`).
    pub fn pause(port: u16) -> CoreResult<()> {
        Self::execute(port, "stop").map(|_| ())
    }

    /// Resumes paused guest CPU execution (`cont`).
    pub fn resume(port: u16) -> CoreResult<()> {
        Self::execute(port, "cont").map(|_| ())
    }

    /// Queries the live guest execution state (`query-status`).
    pub fn query_status(port: u16) -> CoreResult<VmRunState> {
        let resp = Self::execute(port, "query-status")?;
        Ok(parse_query_status_response(&resp))
    }

    fn send_line(stream: &mut TcpStream, line: &str) -> CoreResult<()> {
        stream
            .write_all(format!("{line}\r\n").as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|err| CoreError::Qemu(format!("failed to write to QMP socket: {err}")))
    }

    fn read_json_line(reader: &mut BufReader<TcpStream>) -> CoreResult<String> {
        let mut line = String::new();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|err| CoreError::Qemu(format!("failed to read from QMP socket: {err}")))?;
        if bytes == 0 {
            return Err(CoreError::Qemu("QMP connection closed unexpectedly".into()));
        }
        Ok(line.trim().to_string())
    }

    fn read_response_skipping_events(reader: &mut BufReader<TcpStream>) -> CoreResult<String> {
        // Skip up to 16 asynchronous {"event": ...} notifications before failing.
        for _ in 0..16 {
            let line = Self::read_json_line(reader)?;
            if line.is_empty() {
                continue;
            }
            if line.contains("\"event\"")
                && !line.contains("\"return\"")
                && !line.contains("\"error\"")
            {
                continue;
            }
            return Ok(line);
        }
        Err(CoreError::Qemu(
            "timed out waiting for QMP command response after async events".into(),
        ))
    }
}

/// Parses a `query-status` QMP JSON response into a `VmRunState`.
pub fn parse_query_status_response(resp: &str) -> VmRunState {
    if resp.contains("\"status\":\"paused\"")
        || resp.contains("\"status\": \"paused\"")
        || resp.contains("\"running\":false")
        || resp.contains("\"running\": false")
    {
        VmRunState::Paused
    } else {
        VmRunState::Running
    }
}

fn extract_error_desc(resp: &str) -> Option<String> {
    let key = "\"desc\"";
    let idx = resp.find(key)?;
    let rest = &resp[idx + key.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    let stripped = after_colon.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in stripped.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Allocates an ephemeral loopback TCP port (`>= 5900`) on `127.0.0.1` for QEMU's local VNC server.
///
/// QEMU's `-vnc 127.0.0.1:<N>` listens on TCP port `5900 + N`, so ports below `5900` are rejected.
pub fn allocate_vnc_port() -> Option<u16> {
    for _ in 0..8 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        if port >= 5900 {
            return Some(port);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn qmp_client_negotiates_skips_events_and_parses_status() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock qmp");
        let port = listener.local_addr().expect("addr").port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));

            // Send greeting
            writeln!(
                stream,
                "{{\"QMP\": {{\"version\": {{\"qemu\": {{\"major\": 9}}}}, \"capabilities\": []}}}}"
            )
            .expect("write greeting");

            // Read qmp_capabilities
            let mut line = String::new();
            reader.read_line(&mut line).expect("read cap");
            assert!(line.contains("qmp_capabilities"));
            writeln!(stream, "{{\"return\": {{}}}}").expect("write cap ok");

            // Read query-status, emit an async event first, then return paused status
            line.clear();
            reader.read_line(&mut line).expect("read cmd");
            assert!(line.contains("query-status"));
            writeln!(stream, "{{\"event\": \"STOP\", \"timestamp\": {{}}}}").expect("write event");
            writeln!(
                stream,
                "{{\"return\": {{\"running\": false, \"singlestep\": false, \"status\": \"paused\"}}}}"
            )
            .expect("write status");
        });

        let state = QmpClient::query_status(port).expect("query status");
        assert_eq!(state, VmRunState::Paused);
        server.join().expect("server thread");
    }

    #[test]
    fn qmp_client_surfaces_protocol_errors() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock qmp");
        let port = listener.local_addr().expect("addr").port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));

            writeln!(stream, "{{\"QMP\": {{}}}}").expect("greeting");
            let mut line = String::new();
            reader.read_line(&mut line).expect("cap");
            writeln!(stream, "{{\"return\": {{}}}}").expect("cap ok");

            line.clear();
            reader.read_line(&mut line).expect("cmd");
            writeln!(
                stream,
                "{{\"error\": {{\"class\": \"GenericError\", \"desc\": \"ACPI not supported\"}}}}"
            )
            .expect("err");
        });

        let err = QmpClient::system_powerdown(port).expect_err("should fail");
        assert!(err.to_string().contains("ACPI not supported"));
        server.join().expect("server thread");
    }

    #[test]
    fn qmp_client_quit_sends_quit_command() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind mock qmp");
        let port = listener.local_addr().expect("addr").port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            writeln!(stream, "{{\"QMP\": {{}}}}").expect("greeting");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("cap");
            writeln!(stream, "{{\"return\": {{}}}}").expect("cap resp");
            line.clear();
            reader.read_line(&mut line).expect("quit cmd");
            assert!(line.contains("\"quit\""));
            writeln!(stream, "{{\"return\": {{}}}}").expect("quit resp");
        });

        QmpClient::quit(port).expect("quit should succeed");
        server.join().expect("server thread");
    }
}
